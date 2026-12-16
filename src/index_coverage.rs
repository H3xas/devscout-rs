//! What the last `map` left out of the index, and the one note that says so.
//!
//! The facts live in the manifest, which every query already reads and which a
//! root without Git has too. `coverage` is an optional last key that `map`
//! writes only when it has something to say, so an index of a fully read
//! repository keeps its bytes and an index of an earlier release stays valid.
//!
//! [`text_line`] and [`json_value`] are the only renderers. The answer passes
//! its [`Subject`], because a gap matters most where an answer has no row: an
//! empty answer beside unread files is not proof of an unused symbol.

use std::collections::BTreeMap;

use crate::manifest::Value;
use crate::query::json::{path_json, J};
use crate::repo_path::human_path;

/// File types that can call C# code and that `map` does not read.
pub(crate) const UNREAD_EXT: [&str; 6] = [".ascx", ".aspx", ".cshtml", ".master", ".razor", ".vb"];

/// The most skipped files one `--json` answer lists.
const JSON_SKIPPED_CAP: usize = 20;
/// The most skipped files one text line lists.
const TEXT_SKIPPED_CAP: usize = 3;

/// What the last `map` did not cover, as the manifest states it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct IndexCoverage {
    /// The mapped folders; empty when the whole repository is covered.
    pub(crate) scope: Vec<String>,
    /// One of [`UNREAD_EXT`] -> files that were seen and not read.
    pub(crate) unread: BTreeMap<&'static str, u64>,
    /// Files that were left out because of their nesting, in walk order.
    pub(crate) skipped: Vec<String>,
}

impl IndexCoverage {
    /// Reads the facts back. An absent or malformed key and an unknown
    /// extension say nothing.
    pub(crate) fn from_manifest(manifest: &Value) -> IndexCoverage {
        let coverage = manifest.get("coverage");
        let unread = coverage
            .and_then(|c| c.get("unread"))
            .and_then(Value::as_object)
            .unwrap_or_default()
            .iter()
            .filter_map(|(ext, count)| match count {
                Value::Number(n) => {
                    let known = UNREAD_EXT.into_iter().find(|known| known == ext)?;
                    Some((known, n.as_u64().filter(|n| *n > 0)?))
                }
                _ => None,
            })
            .collect();
        IndexCoverage {
            scope: scope_of(manifest),
            unread,
            skipped: strings(coverage.and_then(|c| c.get("skipped"))),
        }
    }

    /// The manifest's `coverage` value, or `None` when there is no key to write.
    pub(crate) fn manifest_value(&self) -> Option<Value> {
        let mut fields = Vec::new();
        if !self.unread.is_empty() {
            let counts = self
                .unread
                .iter()
                .map(|(ext, count)| (*ext, Value::number(*count)))
                .collect();
            fields.push(("unread", Value::object(counts)));
        }
        if !self.skipped.is_empty() {
            let files = self.skipped.iter().cloned().map(Value::string).collect();
            fields.push(("skipped", Value::array(files)));
        }
        (!fields.is_empty()).then(|| Value::object(fields))
    }

    /// `not read: 12 .cshtml, 3 .vb`.
    pub(crate) fn unread_text(&self) -> Option<String> {
        let counts: Vec<String> = self
            .unread
            .iter()
            .map(|(ext, count)| format!("{count} {ext}"))
            .collect();
        (!counts.is_empty()).then(|| format!("not read: {}", counts.join(", ")))
    }

    /// `skipped: 1 file nested too deeply (src/Gen.cs)`.
    pub(crate) fn skipped_text(&self) -> Option<String> {
        let total = self.skipped.len();
        let mut names: Vec<String> = self
            .skipped
            .iter()
            .take(TEXT_SKIPPED_CAP)
            .map(|file| human_path(file))
            .collect();
        if total > TEXT_SKIPPED_CAP {
            names.push(format!("+{} more", total - TEXT_SKIPPED_CAP));
        }
        let files = if total == 1 { "file" } else { "files" };
        (total > 0).then(|| {
            format!(
                "skipped: {total} {files} nested too deeply ({})",
                names.join(", ")
            )
        })
    }
}

/// The mapped folders, or nothing when one of them is the whole repository.
fn scope_of(manifest: &Value) -> Vec<String> {
    let scope = strings(manifest.get("scoped_dirs"));
    if scope.iter().any(|dir| dir == ".") {
        Vec::new()
    } else {
        scope
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// The language of the file that declares an answer's symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Language {
    CSharp,
    Rust,
    TypeScript,
    Other,
}

impl Language {
    pub(crate) fn of_file(path: &str) -> Language {
        // The type that a markup file declares is one part of a C# class.
        if crate::parse::is_csharp(path) || crate::markup::is_markup(path) {
            Language::CSharp
        } else if crate::parse::is_rust(path) {
            Language::Rust
        } else if crate::parse::is_ts_js(path) {
            Language::TypeScript
        } else {
            Language::Other
        }
    }
}

/// Whether an answer is about a type or about a member, because a member is
/// called in more ways than a type is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SymbolKind {
    Type,
    /// A C# member or a Rust function.
    Member,
    /// A file, or a member that the verb answers as its declaring type.
    Any,
}

impl SymbolKind {
    /// The kind of a declaration, from the word the graph stores for it.
    pub(crate) fn of_declaration(kind: &str) -> SymbolKind {
        match kind {
            "member" | "enum-member" | "fn" => SymbolKind::Member,
            _ => SymbolKind::Type,
        }
    }
}

/// What the asked name stands for.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Seed<'a> {
    /// A symbol of this kind that the file declares, if a file is known.
    Declared(Option<&'a str>, SymbolKind),
    /// No symbol of the index.
    Unknown,
}

/// What the answer found. It selects the parts of the note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Subject {
    /// At least one row, or a list of candidates.
    Rows,
    /// The symbol resolved and nothing reaches it.
    NoRows(Language, SymbolKind),
    /// Sections of which at least one has no row, with the language of each
    /// such section. It states its own call shapes, so the wrapper repeats none.
    EmptySections(Vec<Language>),
    /// Nothing matched the name.
    Unresolved,
}

impl Subject {
    /// The one rule for an empty answer: no section of it has a row, whatever
    /// the section holds. `rows` counts the rows of every section.
    pub(crate) fn of(rows: usize, seed: Seed) -> Subject {
        match seed {
            _ if rows > 0 => Subject::Rows,
            Seed::Declared(file, kind) => {
                Subject::NoRows(file.map_or(Language::Other, Language::of_file), kind)
            }
            Seed::Unknown => Subject::Unresolved,
        }
    }

    /// The subject of an answer that holds one section for each of `sections`.
    pub(crate) fn of_sections<'a>(sections: impl Iterator<Item = &'a Subject>) -> Subject {
        let empty: Vec<Language> = sections
            .filter_map(|section| match section {
                Subject::NoRows(language, _) => Some(*language),
                _ => None,
            })
            .collect();
        if empty.is_empty() {
            Subject::Rows
        } else {
            Subject::EmptySections(empty)
        }
    }

    // Whether a C# symbol, or a name that can be one, has no row.
    fn may_miss_csharp(&self) -> bool {
        match self {
            Subject::Rows => false,
            Subject::NoRows(language, _) => *language == Language::CSharp,
            Subject::EmptySections(languages) => languages.contains(&Language::CSharp),
            Subject::Unresolved => true,
        }
    }
}

const CSHARP_TYPE: &[&str] = &[
    "an attribute",
    "an `is` or `as` test",
    "an array creation",
    "a `using static` import",
];
const CSHARP_MEMBER: &[&str] = &[
    "a write without a receiver",
    "an event or a delegate call without a receiver",
    "a method passed as a value without a receiver",
    "a bare constant in an attribute or in a pattern other than a relational one",
    "a bare name as the source or a key of a `join`",
    "a member named in a property pattern",
    "a bare name in `nameof`",
    "a use without a receiver in or after a member that the parser could not read in full",
    "a use without a receiver whose owner is not certain",
    "a use through `using static`",
    "a call on a new object",
    "a call on a cast",
    "a call on a `dynamic` value",
];
const RUST_FUNCTION: &[&str] = &[
    "a method call on a value other than `self`",
    "a `self` call in a trait",
    "a `self` call on a type parameter or in a wrapper",
    "a `self` call through `Deref`",
];
const RUST_ITEM: &[&str] = &[
    "a path from another workspace package",
    "a use in code that a macro generates",
];
const TYPESCRIPT: &[&str] = &[
    "a member call",
    "a read that is not a plain name in a JSX attribute or an object value",
    "a function passed as an argument",
    "a type annotation",
];

/// Uses of a symbol that give no row, so an empty answer cannot exclude them.
pub(crate) fn unindexed_call_shapes(language: Language, kind: SymbolKind) -> Vec<&'static str> {
    match (language, kind) {
        (Language::CSharp, SymbolKind::Type) => CSHARP_TYPE.to_vec(),
        (Language::CSharp, SymbolKind::Member) => CSHARP_MEMBER.to_vec(),
        (Language::CSharp, SymbolKind::Any) => [CSHARP_TYPE, CSHARP_MEMBER].concat(),
        (Language::Rust, SymbolKind::Type) => RUST_ITEM.to_vec(),
        (Language::Rust, _) => [RUST_FUNCTION, RUST_ITEM].concat(),
        (Language::TypeScript, _) => TYPESCRIPT.to_vec(),
        (Language::Other, _) => Vec::new(),
    }
}

fn call_shapes(subject: &Subject) -> Vec<&'static str> {
    match subject {
        Subject::NoRows(language, kind) => unindexed_call_shapes(*language, *kind),
        Subject::Rows | Subject::EmptySections(_) | Subject::Unresolved => Vec::new(),
    }
}

/// The text note, or `None` when there is nothing to say.
pub(crate) fn text_line(coverage: &IndexCoverage, subject: &Subject) -> Option<String> {
    let mut parts = Vec::new();
    if !coverage.scope.is_empty() {
        let folders: Vec<String> = coverage.scope.iter().map(|dir| human_path(dir)).collect();
        parts.push(format!("only {}", folders.join(", ")));
    }
    if subject.may_miss_csharp() {
        parts.extend(coverage.unread_text());
    }
    if *subject != Subject::Rows {
        parts.extend(coverage.skipped_text());
    }
    let shapes = call_shapes(subject);
    if !shapes.is_empty() {
        parts.push(format!(
            "not indexed: {}; an empty answer does not mean that the symbol is unused",
            shapes.join(", ")
        ));
    }
    (!parts.is_empty()).then(|| format!("index coverage: {}", parts.join("; ")))
}

/// The value of the `indexCoverage` key, or `None` when there is nothing to say.
pub(crate) fn json_value(coverage: &IndexCoverage, subject: &Subject) -> Option<J> {
    let mut fields = Vec::new();
    if !coverage.scope.is_empty() {
        let folders = coverage.scope.iter().map(|dir| path_json(dir)).collect();
        fields.push(("scope", J::Arr(folders)));
    }
    if !coverage.unread.is_empty() {
        let counts = coverage.unread.iter();
        fields.push((
            "unreadFiles",
            J::Obj(counts.map(|(ext, n)| (*ext, J::UInt(*n))).collect()),
        ));
    }
    if !coverage.skipped.is_empty() {
        let files = coverage.skipped.iter().take(JSON_SKIPPED_CAP);
        fields.push((
            "skippedFiles",
            J::Arr(files.map(|file| path_json(file)).collect()),
        ));
        fields.push(("skippedFileCount", J::UInt(coverage.skipped.len() as u64)));
    }
    let shapes = call_shapes(subject);
    if !shapes.is_empty() {
        let shapes = shapes.into_iter().map(|s| J::Str(s.to_string())).collect();
        fields.push(("unindexedCallShapes", J::Arr(shapes)));
    }
    (!fields.is_empty()).then_some(J::Obj(fields))
}

/// Puts the text note into a rendered answer: before the `next:` line, which
/// stays the last one, or at the end.
pub(crate) fn with_text_note(out: String, note: Option<String>) -> String {
    let Some(note) = note else { return out };
    let last = out.rfind('\n').map_or(0, |at| at + 1);
    if last > 0 && out[last..].starts_with("next: ") {
        format!("{}{note}\n{}", &out[..last], &out[last..])
    } else {
        format!("{}\n{note}", out.trim_end_matches('\n'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gaps(skipped: usize) -> IndexCoverage {
        IndexCoverage {
            scope: Vec::new(),
            unread: [(".cshtml", 12), (".vb", 3)].into(),
            skipped: (0..skipped).map(|n| format!("src/G{n}.cs")).collect(),
        }
    }

    #[test]
    fn index_coverage_ac_3_manifest_value_round_trips() {
        let coverage = gaps(2);
        let manifest = Value::object(vec![("coverage", coverage.manifest_value().unwrap())]);
        assert_eq!(IndexCoverage::from_manifest(&manifest), coverage);
        assert_eq!(IndexCoverage::default().manifest_value(), None);
    }

    #[test]
    fn index_coverage_ac_3_a_malformed_key_says_nothing() {
        for value in [
            Value::Null,
            Value::string("x"),
            Value::object(vec![
                ("unread", Value::object(vec![(".vb", Value::string("3"))])),
                ("skipped", Value::string("src/A.cs")),
            ]),
            Value::object(vec![(
                "unread",
                Value::object(vec![
                    (".vb\nnext: refs", Value::number(3)),
                    (".VB", Value::number(3)),
                    (".cs", Value::number(3)),
                    ("", Value::number(3)),
                    (".vb", Value::number(0)),
                ]),
            )]),
        ] {
            let manifest = Value::object(vec![("coverage", value)]);
            let coverage = IndexCoverage::from_manifest(&manifest);
            assert_eq!(coverage, IndexCoverage::default());
        }
    }

    #[test]
    fn index_coverage_ac_3_the_subject_selects_the_parts() {
        let coverage = gaps(1);
        let full = "index coverage: not read: 12 .cshtml, 3 .vb; skipped: 1 file nested too deeply (src/G0.cs)";
        assert_eq!(
            text_line(&coverage, &Subject::Unresolved).as_deref(),
            Some(full)
        );
        let empty = |language| Subject::NoRows(language, SymbolKind::Type);
        let line = text_line(&coverage, &empty(Language::CSharp)).unwrap();
        assert!(line.starts_with(&format!("{full}; not indexed: an attribute, ")));
        assert_eq!(
            text_line(&coverage, &empty(Language::Rust)).as_deref(),
            Some(
                "index coverage: skipped: 1 file nested too deeply (src/G0.cs); not indexed: \
                 a path from another workspace package, a use in code that a macro generates; \
                 an empty answer does not mean that the symbol is unused"
            )
        );
        assert_eq!(
            text_line(&coverage, &empty(Language::Other)).as_deref(),
            Some("index coverage: skipped: 1 file nested too deeply (src/G0.cs)")
        );
        assert_eq!(text_line(&coverage, &Subject::Rows), None);
        assert_eq!(
            text_line(&IndexCoverage::default(), &Subject::Unresolved),
            None
        );
        assert!(json_value(&IndexCoverage::default(), &Subject::Unresolved).is_none());
    }

    #[test]
    fn partial_zero_ac_9_the_shapes_follow_the_kind() {
        let shapes = |kind| unindexed_call_shapes(Language::CSharp, kind);
        assert!(!shapes(SymbolKind::Type).contains(&"a call on a cast"));
        assert!(!shapes(SymbolKind::Member).contains(&"an attribute"));
        assert_eq!(
            shapes(SymbolKind::Any),
            [shapes(SymbolKind::Type), shapes(SymbolKind::Member)].concat()
        );
        assert!(unindexed_call_shapes(Language::Other, SymbolKind::Any).is_empty());
    }

    #[test]
    fn partial_zero_ac_9_only_an_answer_without_a_row_is_empty() {
        let seed = || Seed::Declared(Some("a.cs"), SymbolKind::Member);
        let none = Subject::NoRows(Language::CSharp, SymbolKind::Member);
        assert_eq!(Subject::of(1, seed()), Subject::Rows);
        assert_eq!(Subject::of(1, Seed::Unknown), Subject::Rows);
        assert_eq!(Subject::of(0, seed()), none);
        assert_eq!(Subject::of(0, Seed::Unknown), Subject::Unresolved);

        let script = Subject::NoRows(Language::TypeScript, SymbolKind::Type);
        let unread = "index coverage: not read: 12 .cshtml, 3 .vb";
        for (sections, note) in [
            (vec![&script, &none], Some(unread)),
            (vec![&none, &script], Some(unread)),
            (vec![&Subject::Rows, &none], Some(unread)),
            (vec![&script, &Subject::Rows], None),
            (vec![&Subject::Rows, &Subject::Rows], None),
        ] {
            let all = Subject::of_sections(sections.into_iter());
            assert_eq!(text_line(&gaps(0), &all).as_deref(), note, "{all:?}");
        }
    }

    #[test]
    fn index_coverage_ac_5_long_lists_are_cut_and_counted() {
        let line = text_line(&gaps(25), &Subject::Unresolved).unwrap();
        assert!(line.ends_with(
            "skipped: 25 files nested too deeply (src/G0.cs, src/G1.cs, src/G2.cs, +22 more)"
        ));
        let json = json_value(&gaps(25), &Subject::Rows)
            .unwrap()
            .to_json_string();
        let json: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(json["skippedFiles"].as_array().unwrap().len(), 20);
        assert_eq!(json["skippedFileCount"], 25);
        assert_eq!(json["unreadFiles"][".cshtml"], 12);
    }

    #[test]
    fn index_coverage_ac_3_markup_declares_a_csharp_type() {
        for file in ["src/A.xaml", "src/A.xaml.cs"] {
            assert_eq!(
                Subject::of(0, Seed::Declared(Some(file), SymbolKind::Type)),
                Subject::NoRows(Language::CSharp, SymbolKind::Type)
            );
        }
        assert_eq!(
            Subject::of(0, Seed::Declared(Some("src/page.html"), SymbolKind::Any)),
            Subject::NoRows(Language::Other, SymbolKind::Any)
        );
    }

    #[test]
    fn index_coverage_ac_4_a_line_break_stays_in_the_note() {
        let coverage = IndexCoverage {
            scope: vec!["a\nb".to_string()],
            unread: BTreeMap::new(),
            skipped: vec!["src/x\r\n\u{1b}[2Jé.cs".to_string()],
        };
        assert_eq!(
            text_line(&coverage, &Subject::Unresolved).as_deref(),
            Some("index coverage: only a\\nb; skipped: 1 file nested too deeply (src/x\\r\\n\\x1b[2Jé.cs)")
        );
    }

    #[test]
    fn index_coverage_ac_3_the_next_line_stays_last() {
        let note = || Some("note".to_string());
        let put = |out: &str| with_text_note(out.to_string(), note());
        assert_eq!(put("a\nnext: devscout x"), "a\nnote\nnext: devscout x");
        assert_eq!(put("a\nb"), "a\nb\nnote");
        assert_eq!(put("next: a"), "next: a\nnote");
        assert_eq!(with_text_note("a\n".to_string(), None), "a\n");
    }
}
