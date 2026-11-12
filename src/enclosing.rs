//! Enclosing-declaration answers: the declarations whose span holds one line
//! of a source file, innermost first.
//!
//! The answer is read from a parse of the bytes at hand, never from an index
//! artifact, so an edited file answers from its current bytes and a repository
//! needs no `map` first. Each language module owns its own node table and name
//! rules; `tree` holds what every grammar shares.

mod csharp;
mod rust;
mod tree;
mod ts_js;

/// One declaration whose span holds the asked-for line.
pub struct Row {
    /// The kind word the answer reports, such as `method` or `class`.
    pub kind: &'static str,
    /// The qualified name, joined by the language's own separator.
    pub name: String,
    /// The declaration's first line, 1-based.
    pub start_line: usize,
    /// The declaration's last line, 1-based and inclusive.
    pub end_line: usize,
    /// How many listed rows hold this row. The outermost row is 0.
    pub depth: usize,
}

/// The answer for one file and one line.
pub struct Answer {
    /// The declarations that hold the line, innermost first.
    pub rows: Vec<Row>,
    /// Whether the parse tree holds an error or missing node.
    pub parse_errors: bool,
}

/// Whether a grammar covers `rel`, by its extension.
pub fn is_supported(rel: &str) -> bool {
    crate::parse::ts_grammar_for(rel).is_some()
        || crate::parse::is_csharp(rel)
        || crate::parse::is_rust(rel)
}

/// The declarations that hold `line` of `text`, or `None` when no grammar
/// covers `rel`'s extension.
///
/// The parse tree of a file with a syntax error still answers, from the tree
/// the parser recovered, and `parse_errors` records that the spans came from
/// there.
pub fn enclosing(rel: &str, text: &str, line: u32) -> Option<Answer> {
    // A byte order mark is an encoding artifact, not source: the parse drops
    // it, the way `read` drops it, so no span moves by one column.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let units = crate::parse::utf16_units(text);
    let src = crate::parse::utf16_bytes(&units);
    let grammar = crate::parse::ts_grammar_for(rel);
    let tree = if let Some(grammar) = grammar {
        crate::parse::parse_ts_js(&units, grammar)?
    } else if crate::parse::is_csharp(rel) {
        crate::parse::parse_csharp(&units)?
    } else if crate::parse::is_rust(rel) {
        crate::parse::parse_rust(&units)?
    } else {
        return None;
    };
    let root = tree.root_node();
    let builder = if grammar.is_some() {
        ts_js::collect(root, &src)
    } else if crate::parse::is_csharp(rel) {
        csharp::collect(root, &src)
    } else {
        rust::collect(root, &src)
    };
    Some(builder.finish(line as usize, root.has_error()))
}
