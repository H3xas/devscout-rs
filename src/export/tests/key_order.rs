//! The edge key-order guard: the `### Edge keys by kind` table of
//! `docs/reference/fact-export.md` states, for each kind, the keys a line
//! writes after `kind`, in the order it writes them.
//!
//! The page is read as text and compared with a line the export serialized
//! itself, so a row that drifts from the writer fails here. `serde_json` sorts
//! the keys of a parsed `Value`, so the order is read off the serialized text
//! instead.

use std::fs;
use std::path::PathBuf;

use serde::de::{IgnoredAny, MapAccess, Visitor};
use serde::Deserializer;

use crate::graph::{Candidate, Edge, HeuristicTier, SemanticProvenance};

use super::super::facts::edge_line;

const PAGE: &str = "docs/reference/fact-export.md";
const HEADING: &str = "### Edge keys by kind";
const SOURCE: &str = "a.ts";
const TARGET: &str = "b.B";
const TARGET_FILE: &str = "b.ts";

/// One row of the table: the kinds it names and the keys it states, in cell
/// order.
struct Row {
    line: usize,
    kinds: Vec<String>,
    keys: Vec<String>,
}

/// The guard. Every kind the writer emits has exactly one row, every row names
/// a kind the writer emits, and the row's keys are the keys of a line of that
/// kind, in the order the line writes them.
fn check(page: &str) -> Result<(), String> {
    let rows = read_rows(page)?;
    let mut written: Vec<(String, Vec<String>)> = Vec::new();
    for edge in &samples() {
        let fact = edge_line(edge);
        let kind = kind_of(&fact.json);
        let keys = keys_after_kind(&fact.json);
        written.push((kind, keys));
    }
    for row in &rows {
        for kind in &row.kinds {
            if !written.iter().any(|(written_kind, _)| written_kind == kind) {
                return Err(format!(
                    "{PAGE}:{}: the row names `{kind}`, which the writer never emits",
                    row.line
                ));
            }
        }
    }
    for (kind, keys) in &written {
        let mut matching = rows
            .iter()
            .filter(|row| row.kinds.iter().any(|row_kind| row_kind == kind));
        let Some(row) = matching.next() else {
            return Err(format!(
                "{PAGE}: the writer emits `{kind}` and no row states its keys"
            ));
        };
        if let Some(second) = matching.next() {
            return Err(format!(
                "{PAGE}:{}: `{kind}` is in a second row, after the one at page line {}",
                second.line, row.line
            ));
        }
        compare(kind, row, keys)?;
    }
    Ok(())
}

/// The first key where the row and the line disagree, named with both sides.
fn compare(kind: &str, row: &Row, written: &[String]) -> Result<(), String> {
    if row.keys == written {
        return Ok(());
    }
    let differing = row
        .keys
        .iter()
        .zip(written)
        .position(|(page_key, line_key)| page_key != line_key);
    let detail = match differing {
        Some(index) => format!(
            "the page says `{}` at key {} and the line writes `{}`",
            row.keys[index],
            index + 1,
            written[index]
        ),
        None if row.keys.len() < written.len() => format!(
            "the line writes `{}` at key {} and the page stops there",
            written[row.keys.len()],
            row.keys.len() + 1
        ),
        None => format!(
            "the page says `{}` at key {} and the line stops there",
            row.keys[written.len()],
            written.len() + 1
        ),
    };
    Err(format!("{PAGE}:{}: kind `{kind}`: {detail}", row.line))
}

/// Reads the table that follows the heading. The page is text that a person
/// edits, so every form the guard cannot read is a failure with its page line.
fn read_rows(page: &str) -> Result<Vec<Row>, String> {
    let lines: Vec<&str> = page.lines().collect();
    let Some(heading) = lines.iter().position(|line| line.trim() == HEADING) else {
        return Err(format!("{PAGE}:1: no `{HEADING}` heading"));
    };
    let mut start = None;
    for (index, line) in lines.iter().enumerate().skip(heading + 1) {
        if line.trim().starts_with('|') {
            start = Some(index);
            break;
        }
        if line.trim().starts_with('#') {
            break;
        }
    }
    let Some(start) = start else {
        return Err(format!(
            "{PAGE}:{}: the heading is followed by no table",
            heading + 1
        ));
    };
    let header = lines.get(start + 1);
    if !header.is_some_and(|line| line.trim().starts_with('|')) {
        return Err(format!("{PAGE}:{}: the table has no header row", start + 1));
    }
    let mut rows = Vec::new();
    for (index, line) in lines.iter().enumerate().skip(start + 2) {
        if !line.trim().starts_with('|') {
            break;
        }
        rows.push(parse_row(index + 1, line)?);
    }
    if rows.is_empty() {
        return Err(format!("{PAGE}:{}: the table has no row", start + 1));
    }
    Ok(rows)
}

fn parse_row(line: usize, text: &str) -> Result<Row, String> {
    let cells: Vec<&str> = text
        .trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect();
    if cells.len() < 2 {
        return Err(format!("{PAGE}:{line}: the row has no key cell"));
    }
    let kinds = names(cells[0]).map_err(|reason| format!("{PAGE}:{line}: {reason}"))?;
    if kinds.is_empty() {
        return Err(format!(
            "{PAGE}:{line}: the row has no backticked kind in its first cell"
        ));
    }
    let keys = names(cells[1]).map_err(|reason| format!("{PAGE}:{line}: {reason}"))?;
    if keys.is_empty() {
        return Err(format!(
            "{PAGE}:{line}: the row has no readable key in its key cell"
        ));
    }
    Ok(Row { line, kinds, keys })
}

/// The backticked names of one cell, in cell order. Parenthesized text is a
/// value note and carries no name, and an item-shape suffix such as
/// `[{id,file}]` is not part of the key it follows.
fn names(cell: &str) -> Result<Vec<String>, &'static str> {
    let mut found = Vec::new();
    let mut depth = 0usize;
    let mut chars = cell.char_indices().peekable();
    while let Some((_, character)) = chars.next() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '`' if depth == 0 => {
                let mut span = String::new();
                let mut closed = false;
                for (_, inner) in chars.by_ref() {
                    if inner == '`' {
                        closed = true;
                        break;
                    }
                    span.push(inner);
                }
                if !closed {
                    return Err("a backtick opens a cell name and never closes it");
                }
                let name = span.split('[').next().unwrap_or("").trim();
                if !name.is_empty() {
                    found.push(name.to_string());
                }
            }
            _ => {}
        }
    }
    Ok(found)
}

/// The kind one serialized fact line names.
fn kind_of(line: &str) -> String {
    serde_json::from_str::<serde_json::Value>(line)
        .expect("a fact line parses")
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .expect("every edge line names its kind")
        .to_string()
}

/// The keys of one serialized fact line, in the order the line writes them.
fn keys_after_kind(line: &str) -> Vec<String> {
    let keys = top_level_keys(line);
    let Some(kind) = keys.iter().position(|key| key == "kind") else {
        panic!("every edge line carries `kind`");
    };
    keys.into_iter().skip(kind + 1).collect()
}

struct TopLevelKeys;

impl<'de> Visitor<'de> for TopLevelKeys {
    type Value = Vec<String>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("one JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Vec<String>, A::Error> {
        let mut keys = Vec::new();
        while let Some((key, _value)) = map.next_entry::<String, IgnoredAny>()? {
            keys.push(key);
        }
        Ok(keys)
    }
}

fn top_level_keys(line: &str) -> Vec<String> {
    serde_json::Deserializer::from_str(line)
        .deserialize_map(TopLevelKeys)
        .expect("a fact line is one JSON object")
}

/// One edge of every kind, with every field its kind records set. An `Option`
/// is `Some`, a list holds one item and a flag is `true`, so the serialized
/// line carries every key the kind can write.
fn samples() -> Vec<Edge> {
    let mut bare = bare_type_edges();
    bare.extend(bare_flow_edges());
    bare.iter().map(sample).collect()
}

/// The one sample per `Edge` variant. The match has no wildcard arm, so a new
/// variant fails to compile until this file gives it a sample.
fn sample(edge: &Edge) -> Edge {
    match edge {
        Edge::Inherits { .. } => inherits_sample(),
        Edge::UsesType { .. } => uses_type_sample(),
        Edge::UsesMember { .. } => uses_member_sample(),
        Edge::Imports { .. } => imports_sample(),
        Edge::Ambiguous { .. } => ambiguous_sample(),
        Edge::CtorDi { .. } => ctor_di_sample(),
        Edge::Import { .. } => import_sample(),
        Edge::Call { .. } => call_sample(),
        Edge::JsxUse { .. } => jsx_use_sample(),
        Edge::ValueUse { .. } => Edge::ts_reference(
            "value-use",
            "a.ts".into(),
            1,
            "b.ts#target".into(),
            "b.ts".into(),
        )
        .unwrap(),
        Edge::Dispatch { .. } => dispatch_sample(),
        Edge::Implements { .. } => implements_sample(),
        Edge::Overrides { .. } => overrides_sample(),
        Edge::BusHop { .. } => bus_hop_sample(),
    }
}

fn bare_type_edges() -> Vec<Edge> {
    vec![
        Edge::Inherits {
            from_file: String::new(),
            from_line: 1,
            to: String::new(),
            to_file: String::new(),
            heuristic: false,
            inside: Default::default(),
        },
        Edge::UsesType {
            from_file: String::new(),
            from_line: 1,
            to: String::new(),
            to_file: String::new(),
            heuristic: false,
            inside: Default::default(),
        },
        Edge::UsesMember {
            from_file: String::new(),
            from_line: 1,
            to: String::new(),
            to_file: String::new(),
            heuristic: false,
            tier: None,
            member: None,
            source: None,
            overload_signature: None,
            inside: Default::default(),
        },
        Edge::Imports {
            from_file: String::new(),
            from_line: 1,
            target: String::new(),
        },
        Edge::Ambiguous {
            origin: String::new(),
            from_file: String::new(),
            from_line: 1,
            raw: String::new(),
            candidates: Vec::new(),
            candidate_count: 0,
        },
        Edge::CtorDi {
            from_file: String::new(),
            from_line: 1,
            iface: String::new(),
            resolution: String::new(),
            args: None,
            to: None,
            candidates: Vec::new(),
        },
    ]
}

fn bare_flow_edges() -> Vec<Edge> {
    vec![
        Edge::Import {
            from_file: String::new(),
            from_line: 1,
            target: String::new(),
            to_file: String::new(),
            via: None,
            bound_defs: Vec::new(),
            inside: Default::default(),
        },
        Edge::Call {
            from_file: String::new(),
            from_line: 1,
            to: String::new(),
            to_file: String::new(),
            inside: Default::default(),
        },
        Edge::JsxUse {
            from_file: String::new(),
            from_line: 1,
            to: String::new(),
            to_file: String::new(),
            inside: Default::default(),
        },
        Edge::Dispatch {
            from_file: String::new(),
            from_line: 1,
            to: String::new(),
            to_file: String::new(),
            inside: Default::default(),
        },
        Edge::Implements {
            from_file: String::new(),
            from_line: 1,
            to: String::new(),
            to_file: String::new(),
            member: None,
            inside: Default::default(),
        },
        Edge::Overrides {
            from_file: String::new(),
            from_line: 1,
            to: String::new(),
            to_file: String::new(),
            member: None,
            inside: Default::default(),
        },
        Edge::BusHop {
            from_file: String::new(),
            from_line: 1,
            message: String::new(),
            to: String::new(),
            to_file: String::new(),
            evidence: String::new(),
        },
        Edge::ts_reference(
            "value-use",
            "a.ts".into(),
            1,
            "b.ts#target".into(),
            "b.ts".into(),
        )
        .unwrap(),
    ]
}

fn inherits_sample() -> Edge {
    Edge::Inherits {
        from_file: SOURCE.to_string(),
        from_line: 1,
        to: TARGET.to_string(),
        to_file: TARGET_FILE.to_string(),
        heuristic: true,
        inside: Default::default(),
    }
}

fn uses_type_sample() -> Edge {
    Edge::UsesType {
        from_file: SOURCE.to_string(),
        from_line: 1,
        to: TARGET.to_string(),
        to_file: TARGET_FILE.to_string(),
        heuristic: true,
        inside: Default::default(),
    }
}

fn uses_member_sample() -> Edge {
    Edge::UsesMember {
        from_file: SOURCE.to_string(),
        from_line: 1,
        to: TARGET.to_string(),
        to_file: TARGET_FILE.to_string(),
        heuristic: true,
        tier: Some(HeuristicTier::Ext),
        member: Some("run".to_string()),
        source: Some(SemanticProvenance::Semantic),
        overload_signature: Some("()->void".to_string()),
        inside: Default::default(),
    }
}

fn imports_sample() -> Edge {
    Edge::Imports {
        from_file: SOURCE.to_string(),
        from_line: 1,
        target: "System.Text".to_string(),
    }
}

fn ambiguous_sample() -> Edge {
    Edge::Ambiguous {
        origin: SOURCE.to_string(),
        from_file: SOURCE.to_string(),
        from_line: 1,
        raw: "Load".to_string(),
        candidates: vec![candidate()],
        candidate_count: 1,
    }
}

fn ctor_di_sample() -> Edge {
    Edge::CtorDi {
        from_file: SOURCE.to_string(),
        from_line: 1,
        iface: "IFoo".to_string(),
        resolution: "plain".to_string(),
        args: Some(vec!["Text".to_string()]),
        to: Some(TARGET.to_string()),
        candidates: vec![candidate()],
    }
}

fn import_sample() -> Edge {
    Edge::Import {
        from_file: SOURCE.to_string(),
        from_line: 1,
        target: "./b".to_string(),
        to_file: TARGET_FILE.to_string(),
        via: Some("./index".to_string()),
        bound_defs: vec!["b.B".to_string()],
        inside: Default::default(),
    }
}

fn call_sample() -> Edge {
    Edge::Call {
        from_file: SOURCE.to_string(),
        from_line: 1,
        to: TARGET.to_string(),
        to_file: TARGET_FILE.to_string(),
        inside: Default::default(),
    }
}

fn jsx_use_sample() -> Edge {
    Edge::JsxUse {
        from_file: SOURCE.to_string(),
        from_line: 1,
        to: TARGET.to_string(),
        to_file: TARGET_FILE.to_string(),
        inside: Default::default(),
    }
}

fn dispatch_sample() -> Edge {
    Edge::Dispatch {
        from_file: SOURCE.to_string(),
        from_line: 1,
        to: TARGET.to_string(),
        to_file: TARGET_FILE.to_string(),
        inside: Default::default(),
    }
}

fn implements_sample() -> Edge {
    Edge::Implements {
        from_file: SOURCE.to_string(),
        from_line: 1,
        to: TARGET.to_string(),
        to_file: TARGET_FILE.to_string(),
        member: Some("run".to_string()),
        inside: Default::default(),
    }
}

fn overrides_sample() -> Edge {
    Edge::Overrides {
        from_file: SOURCE.to_string(),
        from_line: 1,
        to: TARGET.to_string(),
        to_file: TARGET_FILE.to_string(),
        member: Some("run".to_string()),
        inside: Default::default(),
    }
}

fn bus_hop_sample() -> Edge {
    Edge::BusHop {
        from_file: SOURCE.to_string(),
        from_line: 1,
        message: "M".to_string(),
        to: TARGET.to_string(),
        to_file: TARGET_FILE.to_string(),
        evidence: "handler".to_string(),
    }
}

fn candidate() -> Candidate {
    Candidate {
        id: TARGET.to_string(),
        file: TARGET_FILE.to_string(),
    }
}

fn page_text() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(PAGE);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The page line of the given text, 1-based.
fn page_line(page: &str, text: &str) -> usize {
    page.lines()
        .position(|line| line == text)
        .map(|index| index + 1)
        .unwrap_or_else(|| panic!("the page carries `{text}`"))
}

const BUS_HOP_ROW: &str = "| `bus-hop` | `to`, `toFile`, `message`, `hopEvidence` |";

#[test]
fn fact_export_key_order_ac_1_the_edge_table_states_the_written_order() {
    crate::test_process::run_test(None, || {
        let page = page_text();

        check(&page).unwrap_or_else(|failure| panic!("{failure}"));
    })
}

#[test]
fn fact_export_key_order_ac_2_a_drifted_row_fails_the_guard() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let line = page_line(&page, BUS_HOP_ROW);
        let drifted = page.replacen(
            BUS_HOP_ROW,
            "| `bus-hop` | `message`, `to`, `toFile`, `hopEvidence` |",
            1,
        );

        let failure = check(&drifted).expect_err("a drifted row fails the guard");

        assert!(failure.contains("bus-hop"), "{failure}");
        assert!(failure.contains(&format!(":{line}:")), "{failure}");
        assert!(failure.contains("`message`"), "{failure}");
    })
}

#[test]
fn fact_export_key_order_ac_3_each_kind_has_one_row() {
    crate::test_process::run_test(None, || {
        let page = page_text();

        let missing = page
            .lines()
            .filter(|line| !line.starts_with("| `bus-hop` |"))
            .collect::<Vec<_>>()
            .join("\n");
        let failure = check(&missing).expect_err("a kind with no row fails the guard");
        assert!(failure.contains("bus-hop"), "{failure}");
        assert!(failure.contains("no row"), "{failure}");

        let twice = page.replacen(BUS_HOP_ROW, &format!("{BUS_HOP_ROW}\n{BUS_HOP_ROW}"), 1);
        let failure = check(&twice).expect_err("a kind in two rows fails the guard");
        assert!(failure.contains("bus-hop"), "{failure}");
        assert!(failure.contains("second row"), "{failure}");

        let planted = page.replacen(
            BUS_HOP_ROW,
            &format!("{BUS_HOP_ROW}\n| `teleports` | `to` |"),
            1,
        );
        let failure = check(&planted).expect_err("a row for a kind the writer never emits fails");
        assert!(failure.contains("teleports"), "{failure}");
    })
}

#[test]
fn fact_export_key_order_ac_4_an_unreadable_table_fails() {
    crate::test_process::run_test(None, || {
        let page = page_text();

        let no_heading = page
            .lines()
            .filter(|line| *line != HEADING)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!no_heading.contains(HEADING));
        let failure = check(&no_heading).expect_err("a page with no heading fails the guard");
        assert!(failure.contains(HEADING), "{failure}");

        let no_table = without_table(&page);
        let failure = check(&no_table).expect_err("a heading with no table fails the guard");
        assert!(failure.contains("no table"), "{failure}");

        let line = page_line(&page, BUS_HOP_ROW);
        let no_kind = page.replacen(
            BUS_HOP_ROW,
            "| bus-hop | `to`, `toFile`, `message`, `hopEvidence` |",
            1,
        );
        let failure = check(&no_kind).expect_err("a row with no backticked kind fails the guard");
        assert!(failure.contains(&format!(":{line}:")), "{failure}");

        let no_key = page.replacen(
            BUS_HOP_ROW,
            "| `bus-hop` | the keys in the order the line writes them |",
            1,
        );
        let failure = check(&no_key).expect_err("a row with no readable key fails the guard");
        assert!(failure.contains(&format!(":{line}:")), "{failure}");
    })
}

/// The page with the first table after the heading removed.
fn without_table(page: &str) -> String {
    let mut kept = Vec::new();
    let mut after_heading = false;
    let mut in_table = false;
    for line in page.lines() {
        if line.trim() == HEADING {
            after_heading = true;
            kept.push(line);
            continue;
        }
        if after_heading && !in_table && line.trim().starts_with('|') {
            in_table = true;
        }
        if in_table {
            if line.trim().starts_with('|') {
                continue;
            }
            in_table = false;
            after_heading = false;
        }
        kept.push(line);
    }
    kept.join("\n")
}
