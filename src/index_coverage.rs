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
    /// Extension with its dot -> files that were seen and not read.
    pub(crate) unread: BTreeMap<String, u64>,
    /// Files that were left out because of their nesting, in walk order.
    pub(crate) skipped: Vec<String>,
}

impl IndexCoverage {
    /// Reads the facts back. An absent or malformed key says nothing.
    pub(crate) fn from_manifest(manifest: &Value) -> IndexCoverage {
        let coverage = manifest.get("coverage");
        let unread = coverage
            .and_then(|c| c.get("unread"))
            .and_then(Value::as_object)
            .unwrap_or_default()
            .iter()
            .filter_map(|(ext, count)| match count {
                Value::Number(n) => Some((ext.clone(), n.as_u64().filter(|n| *n > 0)?)),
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
                .map(|(ext, count)| (ext.as_str(), Value::number(*count)))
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
            .map(|file| one_line(file))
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

/// A path for a one-line note. Its control characters are escaped, so a line
/// break in a name cannot start a line of its own.
pub(crate) fn one_line(path: &str) -> String {
    human_path(path)
        .chars()
        .fold(String::new(), |mut text, char| {
            if char.is_control() {
                text.extend(char.escape_default());
            } else {
                text.push(char);
            }
            text
        })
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

/// What the answer found. It selects the parts of the note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Subject {
    /// At least one row, or a list of candidates.
    Rows,
    /// The symbol resolved and nothing reaches it.
    NoRows(Language),
    /// Nothing matched the name.
    Unresolved,
}

impl Subject {
    /// The subject of a resolved answer with `rows` rows about `file`.
    pub(crate) fn of(rows: usize, file: Option<&str>) -> Subject {
        if rows > 0 {
            Subject::Rows
        } else {
            Subject::NoRows(file.map_or(Language::Other, Language::of_file))
        }
    }
}

/// Call shapes of a language that the index does not read.
pub(crate) fn unindexed_call_shapes(_language: Language) -> &'static [&'static str] {
    &[]
}

fn call_shapes(subject: Subject) -> &'static [&'static str] {
    match subject {
        Subject::NoRows(language) => unindexed_call_shapes(language),
        Subject::Rows | Subject::Unresolved => &[],
    }
}

/// The text note, or `None` when there is nothing to say.
pub(crate) fn text_line(coverage: &IndexCoverage, subject: Subject) -> Option<String> {
    let mut parts = Vec::new();
    if !coverage.scope.is_empty() {
        let folders: Vec<String> = coverage.scope.iter().map(|dir| one_line(dir)).collect();
        parts.push(format!("only {}", folders.join(", ")));
    }
    if matches!(
        subject,
        Subject::NoRows(Language::CSharp) | Subject::Unresolved
    ) {
        parts.extend(coverage.unread_text());
    }
    if subject != Subject::Rows {
        parts.extend(coverage.skipped_text());
    }
    let shapes = call_shapes(subject);
    if !shapes.is_empty() {
        parts.push(format!("not indexed: {}", shapes.join(", ")));
    }
    (!parts.is_empty()).then(|| format!("index coverage: {}", parts.join("; ")))
}

/// The value of the `indexCoverage` key, or `None` when there is nothing to say.
pub(crate) fn json_value(coverage: &IndexCoverage, subject: Subject) -> Option<J> {
    let mut fields = Vec::new();
    if !coverage.scope.is_empty() {
        let folders = coverage.scope.iter().map(|dir| path_json(dir)).collect();
        fields.push(("scope", J::Arr(folders)));
    }
    let unread: Vec<(&'static str, J)> = UNREAD_EXT
        .iter()
        .filter_map(|ext| Some((*ext, J::UInt(*coverage.unread.get(*ext)?))))
        .collect();
    if !unread.is_empty() {
        fields.push(("unreadFiles", J::Obj(unread)));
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
        let shapes = shapes.iter().map(|s| J::Str((*s).to_string())).collect();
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
            unread: [(".cshtml".to_string(), 12), (".vb".to_string(), 3)].into(),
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
        for subject in [Subject::NoRows(Language::CSharp), Subject::Unresolved] {
            assert_eq!(text_line(&coverage, subject).as_deref(), Some(full));
        }
        assert_eq!(
            text_line(&coverage, Subject::NoRows(Language::Rust)).as_deref(),
            Some("index coverage: skipped: 1 file nested too deeply (src/G0.cs)")
        );
        assert_eq!(text_line(&coverage, Subject::Rows), None);
        assert_eq!(
            text_line(&IndexCoverage::default(), Subject::Unresolved),
            None
        );
        assert!(json_value(&IndexCoverage::default(), Subject::Unresolved).is_none());
    }

    #[test]
    fn index_coverage_ac_5_long_lists_are_cut_and_counted() {
        let line = text_line(&gaps(25), Subject::Unresolved).unwrap();
        assert!(line.ends_with(
            "skipped: 25 files nested too deeply (src/G0.cs, src/G1.cs, src/G2.cs, +22 more)"
        ));
        let json = json_value(&gaps(25), Subject::Rows)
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
                Subject::of(0, Some(file)),
                Subject::NoRows(Language::CSharp)
            );
        }
        assert_eq!(
            Subject::of(0, Some("src/page.html")),
            Subject::NoRows(Language::Other)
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
            text_line(&coverage, Subject::Unresolved).as_deref(),
            Some("index coverage: only a\\nb; skipped: 1 file nested too deeply (src/x\\r\\n\\u{1b}[2Jé.cs)")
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
