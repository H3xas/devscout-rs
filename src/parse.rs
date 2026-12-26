// tree-sitter runtime + C#, TS/JS and Rust grammars behind one Language seam.
// Full extraction is extract.rs; this module owns parser access, the seed `parse`
// text dump, and the `spans` diagnostic subcommand.

use std::fs;
use std::process;

use tree_sitter::{Node, Parser};

use crate::exit::EXIT_FAILURE;
use crate::extract::depth;

const TYPE_KINDS: &[&str] = &[
    "class_declaration",
    "interface_declaration",
    "struct_declaration",
    "enum_declaration",
    "record_declaration",
];

fn new_parser() -> Parser {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_c_sharp::LANGUAGE.into())
        .expect("failed to load C# grammar");
    parser
}

// ---------------------------------------------------------------------------
// Encoding seam -- every parse in this crate feeds the grammar UTF-16.
//
// This is not cosmetic. tree-sitter's bounded error-recovery search scores
// candidate repairs partly by SKIPPED BYTES of the input buffer
// (ERROR_COST_PER_SKIPPED_CHAR), so the same grammar on the same source picks
// DIFFERENT repairs depending on whether that source arrived as UTF-8 (one
// byte per ASCII char) or UTF-16 (two). Fixing the buffer encoding at UTF-16
// makes error recovery deterministic across inputs -- for example a vendored
// file whose `#if/#else` convention duplicates a member header across both arms
// and shares one body could otherwise be repaired two ways, one of which nests
// the second declaration as a local function inside the first arm's still-open
// block, collapsing two member scopes into one and cancelling every receiver
// fact in them.
//
// Feeding a UTF-16 view removes that whole divergence class at its root instead
// of compensating for individual damaged shapes. It also makes node spans
// natively UTF-16 -- the convention every artifact this crate emits already
// uses -- so span translation is a halving, not a table lookup: tree-sitter
// reports BYTE offsets into the buffer it parsed, and a UTF-16 buffer has
// exactly two bytes per code unit, astral pairs included.
/// Encodes source text as UTF-16 code units.
pub fn utf16_units(source: &str) -> Vec<u16> {
    source.encode_utf16().collect()
}

/// The same units as a little-endian byte buffer, which is what node byte
/// offsets index into and therefore what every `text()` helper slices.
pub fn utf16_bytes(units: &[u16]) -> Vec<u8> {
    units.iter().flat_map(|u| u.to_le_bytes()).collect()
}

/// Text of `node` out of a `utf16_bytes` buffer -- the UTF-16 counterpart of
/// `Node::utf8_text`, and the only way to read source text in this crate.
pub fn node_text(node: Node, src: &[u8]) -> String {
    let range = node.byte_range();
    if range.start > range.end || range.end > src.len() {
        return String::new();
    }
    let units: Vec<u16> = src[range]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

/// UTF-16 code-unit index for a byte offset (or column) reported by a tree
/// parsed out of a `utf16_bytes` buffer.
pub fn utf16_index(byte: usize) -> usize {
    byte / 2
}

// ---------------------------------------------------------------------------
// C# grammar seam. `new_parser` above already builds the C# parser; this pair
// only names that grammar the way `parse_ts_js` and `parse_rust` name theirs,
// so a caller choosing a grammar by extension reads one uniform set of seams.
// ---------------------------------------------------------------------------

/// Whether `rel` is a C# file, by its last `.` extension like `ts_grammar_for`.
pub fn is_csharp(rel: &str) -> bool {
    crate::repo_path::has_suffix(rel, ".cs")
}

#[cfg(test)]
thread_local! {
    static CSHARP_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_csharp_parses() -> usize {
    CSHARP_PARSES.with(|count| count.replace(0))
}

/// One parse of C# source given as UTF-16 units. `None` only on the same
/// cancellation edge cases as `parse_ts_js`; a syntax error is an ERROR node
/// inside a still-present tree.
pub fn parse_csharp(units: &[u16]) -> Option<tree_sitter::Tree> {
    #[cfg(test)]
    CSHARP_PARSES.with(|count| count.set(count.get() + 1));
    new_parser().parse_utf16_le(units, None)
}

// ---------------------------------------------------------------------------
// `parse` subcommand -- seed text dump.
// ---------------------------------------------------------------------------

/// Parses the C# file at `path` and prints its syntax tree.
pub fn run_parse(path: &str) {
    with_csharp_source(path, |source| {
        let units = utf16_units(source);
        let tree = parse_csharp(&units).expect("parse returned no tree");
        walk(tree.root_node(), &utf16_bytes(&units), 0);
    });
}

// Reads the C# file at `path` and runs `print` on a stack that holds its
// nesting. A file that cannot be read, or that is nested too deeply, ends the
// process with a message.
fn with_csharp_source(path: &str, print: impl FnOnce(&str) + Send) {
    let refuse = |message: String| -> ! {
        eprintln!("{message}");
        process::exit(EXIT_FAILURE);
    };
    let shown = crate::printable::inline(path);
    let source = fs::read_to_string(path)
        .unwrap_or_else(|err| refuse(format!("failed to read {shown}: {err}")));
    if let Err(too_deep) = depth::check_source(&source) {
        refuse(format!("{shown}: {too_deep}"));
    }
    if let Err(err) = depth::on_large_stack(|| print(&source)) {
        refuse(format!("{shown}: {err}"));
    }
}

fn walk(node: Node, src: &[u8], depth: usize) {
    if TYPE_KINDS.contains(&node.kind()) {
        print_type_decl(node, src, depth);
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, src, depth + 1);
    }
}

fn print_type_decl(node: Node, src: &[u8], depth: usize) {
    let indent = "  ".repeat(depth.saturating_sub(1));
    let kind = node.kind();
    let name = node
        .child_by_field_name("name")
        .map(|n| text(n, src))
        .unwrap_or_else(|| "<anonymous>".to_string());
    let bases = base_list_text(node, src);

    println!("{indent}{kind} {name} : [{bases}]");

    if kind == "enum_declaration" {
        if let Some(body) = node.child_by_field_name("body") {
            let mut cursor = body.walk();
            for member in body.named_children(&mut cursor) {
                if member.kind() == "enum_member_declaration" {
                    if let Some(mname) = member.child_by_field_name("name") {
                        println!("{indent}  enum member: {}", text(mname, src));
                    }
                }
            }
        }
    }
}

fn base_list_text(node: Node, src: &[u8]) -> String {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "base_list" {
            let mut names = Vec::new();
            let mut bl_cursor = child.walk();
            for base_child in child.named_children(&mut bl_cursor) {
                if base_child.kind() != "argument_list" {
                    names.push(text(base_child, src));
                }
            }
            return names.join(", ");
        }
    }
    String::new()
}

fn text(node: Node, src: &[u8]) -> String {
    node_text(node, src)
}

// ---------------------------------------------------------------------------
// `spans` subcommand -- span diagnostics.
// ---------------------------------------------------------------------------

// Same node kinds as `TYPE_KINDS` plus enum members -- the `spans` scope of
// "every type declaration + enum-member node".
const SPAN_KINDS: &[&str] = &[
    "class_declaration",
    "interface_declaration",
    "struct_declaration",
    "record_declaration",
    "enum_declaration",
    "enum_member_declaration",
];

/// Represents `SpanRecord`.
pub struct SpanRecord {
    /// The kind value.
    pub kind: String,
    /// The name value.
    pub name: String,
    /// The start byte value.
    pub start_byte: usize,
    /// The end byte value.
    pub end_byte: usize,
    /// The start row value.
    pub start_row: usize,
    /// The start col value.
    pub start_col: usize,
    /// The end row value.
    pub end_row: usize,
    /// The end col value.
    pub end_col: usize,
}

/// Collects declaration spans from the C# file at `path` and prints them as JSON.
pub fn run_spans(path: &str) {
    with_csharp_source(path, |source| {
        println!("{}", spans_json(&collect_spans(source)));
    });
}

/// Parses C# source and returns its namespace, type, and member declaration spans.
pub fn collect_spans(source: &str) -> Vec<SpanRecord> {
    let mut parser = new_parser();
    let units = utf16_units(source);
    let tree = parser
        .parse_utf16_le(&units, None)
        .expect("parse returned no tree");
    let mut out = Vec::new();
    walk_spans(tree.root_node(), &utf16_bytes(&units), &mut out);
    out.sort_by(|a, b| {
        a.start_byte
            .cmp(&b.start_byte)
            .then(a.end_byte.cmp(&b.end_byte))
            .then(a.kind.cmp(&b.kind))
            .then(a.name.cmp(&b.name))
    });
    out
}

fn walk_spans(node: Node, src: &[u8], out: &mut Vec<SpanRecord>) {
    if SPAN_KINDS.contains(&node.kind()) {
        if let Some(name_node) = node.child_by_field_name("name") {
            let start_point = node.start_position();
            let end_point = node.end_position();
            let (start_byte, start_col) = (
                utf16_index(node.start_byte()),
                utf16_index(start_point.column),
            );
            let (end_byte, end_col) = (utf16_index(node.end_byte()), utf16_index(end_point.column));
            out.push(SpanRecord {
                kind: node.kind().to_string(),
                name: text(name_node, src),
                start_byte,
                end_byte,
                start_row: start_point.row,
                start_col,
                end_row: end_point.row,
                end_col,
            });
        }
    }

    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        walk_spans(child, src, out);
    }
}

// Hand-rolled 2-space-indented JSON so the output format is fixed and does not
// depend on a serializer's formatting choices.
/// Serializes span records as a JSON array.
pub fn spans_json(records: &[SpanRecord]) -> String {
    if records.is_empty() {
        return "[]".to_string();
    }
    let mut out = String::from("[\n");
    let last = records.len() - 1;
    for (i, r) in records.iter().enumerate() {
        out.push_str("  {\n");
        out.push_str(&format!("    \"kind\": {},\n", json_string(&r.kind)));
        out.push_str(&format!("    \"name\": {},\n", json_string(&r.name)));
        out.push_str(&format!("    \"start_byte\": {},\n", r.start_byte));
        out.push_str(&format!("    \"end_byte\": {},\n", r.end_byte));
        out.push_str(&format!("    \"start_row\": {},\n", r.start_row));
        out.push_str(&format!("    \"start_col\": {},\n", r.start_col));
        out.push_str(&format!("    \"end_row\": {},\n", r.end_row));
        out.push_str(&format!("    \"end_col\": {}\n", r.end_col));
        out.push_str(if i == last { "  }\n" } else { "  },\n" });
    }
    out.push(']');
    out
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// ---------------------------------------------------------------------------
// TS/JS grammar seam. Second grammar set alongside C#. `ts_grammar_for` is
// the one owner of the TS/JS suffix set and of the grammar for each suffix.
// One parse under that grammar gives a file both its purpose and its
// reference fragment; see `extract::extract_ts_file`. The per-language
// grammar pin is deliberate: TypeScript gets the dedicated typescript grammar
// (the tsx grammar misparses a legal TypeScript cast-syntax expression), TSX
// gets the dedicated tsx grammar (plain typescript can't parse real JSX), and
// JavaScript, JSX included, gets the dedicated javascript grammar (kept off
// tsx-as-superset so TS-only syntax landing in a JavaScript file still
// surfaces as an ERROR node).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Represents `TsGrammar`.
pub enum TsGrammar {
    /// Represents `Typescript`.
    Typescript,
    /// Represents `Tsx`.
    Tsx,
    /// Represents `Javascript`.
    Javascript,
}

/// Maps the validated native filename extension to its grammar.
pub fn ts_grammar_for(rel: &str) -> Option<TsGrammar> {
    match crate::repo_path::extension(rel).as_str() {
        // `.mts`/`.cts` are TypeScript modules, `.mjs`/`.cjs` their JavaScript
        // counterparts: the module suffix picks the module system, never the
        // grammar.
        "ts" | "mts" | "cts" => Some(TsGrammar::Typescript),
        "tsx" => Some(TsGrammar::Tsx),
        "js" | "jsx" | "mjs" | "cjs" => Some(TsGrammar::Javascript),
        _ => None,
    }
}

/// Whether `rel` is a TS/JS file -- `ts_grammar_for(rel).is_some()`.
pub fn is_ts_js(rel: &str) -> bool {
    ts_grammar_for(rel).is_some()
}

fn new_ts_parser(grammar: TsGrammar) -> Parser {
    let mut parser = Parser::new();
    let language = match grammar {
        TsGrammar::Typescript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        TsGrammar::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        TsGrammar::Javascript => tree_sitter_javascript::LANGUAGE.into(),
    };
    parser
        .set_language(&language)
        .expect("failed to load TS/JS grammar");
    parser
}

/// One parse of `source` under `grammar`. `Parser::parse` returns `None` only
/// on cancellation/malformed-input-size edge cases, never on ordinary syntax
/// errors (those surface as ERROR nodes inside a still-present tree).
pub fn parse_ts_js(units: &[u16], grammar: TsGrammar) -> Option<tree_sitter::Tree> {
    new_ts_parser(grammar).parse_utf16_le(units, None)
}

// ---------------------------------------------------------------------------
// Rust grammar seam. A third grammar set, parsed as UTF-16 like the other two
// so error recovery stays deterministic (see the encoding seam above). Only
// definitions come out of it; see `extract::extract_rs_file`.
// ---------------------------------------------------------------------------

/// Whether `rel` is a Rust file, by its last `.` extension like
/// `ts_grammar_for`.
pub fn is_rust(rel: &str) -> bool {
    crate::repo_path::has_suffix(rel, ".rs")
}

fn new_rust_parser() -> Parser {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .expect("failed to load Rust grammar");
    parser
}

/// One parse of Rust source given as UTF-16 units. `None` only on the same
/// cancellation edge cases as `parse_ts_js`; a syntax error is an ERROR node
/// inside a still-present tree.
pub fn parse_rust(units: &[u16]) -> Option<tree_sitter::Tree> {
    new_rust_parser().parse_utf16_le(units, None)
}

#[cfg(test)]
mod csharp_grammar_tests {
    use super::*;

    #[test]
    fn is_csharp_is_true_only_for_the_cs_extension() {
        assert!(is_csharp("a/b.cs"));
        assert!(is_csharp("Program.cs"));
        assert!(!is_csharp("a/b.csx"));
        assert!(!is_csharp("a/b.CS"));
        assert!(!is_csharp("a/b.ts"));
        assert!(!is_csharp("cs"));
    }

    #[test]
    fn the_csharp_seam_parses_a_namespace_and_reports_no_error() {
        let tree = parse_csharp(&utf16_units("namespace N;\nclass C { }\n"))
            .expect("the C# grammar returns a tree");
        let root = tree.root_node();
        assert_eq!(root.kind(), "compilation_unit");
        assert!(!root.has_error());
        assert_eq!(
            root.named_child(1).map(|n| n.kind()),
            Some("class_declaration")
        );
    }
}

#[cfg(test)]
mod ts_grammar_tests {
    use super::*;

    #[test]
    fn extension_maps_to_the_rt1_pinned_grammar() {
        assert_eq!(ts_grammar_for("a/b.ts"), Some(TsGrammar::Typescript));
        assert_eq!(ts_grammar_for("a/b.tsx"), Some(TsGrammar::Tsx));
        assert_eq!(ts_grammar_for("a/b.js"), Some(TsGrammar::Javascript));
        assert_eq!(ts_grammar_for("a/b.jsx"), Some(TsGrammar::Javascript));
        assert_eq!(ts_grammar_for("a/b.mts"), Some(TsGrammar::Typescript));
        assert_eq!(ts_grammar_for("a/b.cts"), Some(TsGrammar::Typescript));
        assert_eq!(ts_grammar_for("a/b.mjs"), Some(TsGrammar::Javascript));
        assert_eq!(ts_grammar_for("a/b.cjs"), Some(TsGrammar::Javascript));
        assert_eq!(ts_grammar_for("a/b.cs"), None);
        assert_eq!(ts_grammar_for("a/b"), None);
    }

    #[test]
    fn is_ts_js_holds_exactly_for_the_mapped_extensions() {
        for rel in [
            "x.ts", "x.tsx", "x.js", "x.jsx", "x.mts", "x.cts", "x.mjs", "x.cjs",
        ] {
            assert!(is_ts_js(rel), "{rel}");
        }
        for rel in ["x.cs", "x.json", "x.MJS", "x.mjsx", "x"] {
            assert!(!is_ts_js(rel), "{rel}");
        }
    }

    #[test]
    fn each_grammar_loads_and_parses_without_panicking() {
        assert!(parse_ts_js(
            &utf16_units("const x: number = 1;\n"),
            TsGrammar::Typescript
        )
        .is_some());
        assert!(parse_ts_js(&utf16_units("const x = <div>hi</div>;\n"), TsGrammar::Tsx).is_some());
        assert!(parse_ts_js(
            &utf16_units("function f() { return 1; }\n"),
            TsGrammar::Javascript
        )
        .is_some());
    }
}

#[cfg(test)]
mod rust_grammar_tests {
    use super::*;

    #[test]
    fn is_rust_is_true_only_for_the_rs_extension() {
        assert!(is_rust("a/b.rs"));
        assert!(is_rust("lib.rs"));
        assert!(!is_rust("a/b.rs.bak"));
        assert!(!is_rust("a/b.rsx"));
        assert!(!is_rust("a/b.cs"));
        assert!(!is_rust("a/b.ts"));
        assert!(!is_rust("rs"));
    }

    #[test]
    fn the_grammar_loads_and_parses_an_item_without_error() {
        let tree = parse_rust(&utf16_units("/// Doc.\npub fn f() -> u32 { 1 }\n"))
            .expect("the Rust grammar returns a tree");
        let root = tree.root_node();
        assert_eq!(root.kind(), "source_file");
        assert!(!root.has_error());
        assert_eq!(root.named_child(1).map(|n| n.kind()), Some("function_item"));
    }
}
