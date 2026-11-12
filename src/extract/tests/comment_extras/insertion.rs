use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use tree_sitter::{Node, Tree};

use super::super::super::{extract, extract_rs_file, extract_ts_file};
use super::coordinates::{difference, Coordinates};
use super::snapshot::C;
use crate::parse;

pub(super) fn parsed(source: &str, suffix: &str) -> Tree {
    let units = parse::utf16_units(source);
    match suffix {
        "cs" => parse::parse_csharp(&units),
        "rs" => parse::parse_rust(&units),
        _ => parse::parse_ts_js(
            &units,
            parse::ts_grammar_for(&format!("x.{suffix}")).unwrap(),
        ),
    }
    .unwrap()
}

pub(super) fn facts(source: &str, suffix: &str) -> Value {
    match suffix {
        "cs" => extract(source).c(),
        "rs" => {
            let facts = extract_rs_file(source);
            json!({"purpose":facts.purpose,"fragment":facts.fragment})
        }
        _ => {
            let facts = extract_ts_file(
                source,
                parse::ts_grammar_for(&format!("x.{suffix}")).unwrap(),
            )
            .unwrap();
            json!({"purpose":facts.purpose,"fragment":facts.fragment})
        }
    }
}

fn comment(node: Node) -> bool {
    super::super::super::text::comment_extra(node)
}

fn atom(node: Node) -> bool {
    super::super::super::semantic_text::protected(node) || node.kind() == "jsx_text"
}

#[derive(Debug, PartialEq)]
struct Shape {
    kind: String,
    named: bool,
    field: Option<String>,
    start: usize,
    end: usize,
    token: Option<String>,
}

fn signature(root: Node, src: &[u8], map: Option<&Coordinates>) -> Vec<Shape> {
    let mut pending = vec![(root, None)];
    let mut shapes = Vec::new();
    while let Some((node, field)) = pending.pop() {
        if comment(node) {
            continue;
        }
        let token = atom(node) || node.child_count() == 0;
        let offset = |n| map.map_or(n, |m| m.offset(n));
        shapes.push(Shape {
            kind: node.kind().into(),
            named: node.is_named(),
            field,
            start: offset(node.start_byte()),
            end: offset(node.end_byte()),
            token: token.then(|| parse::node_text(node, src)),
        });
        if !token {
            let mut cursor = node.walk();
            let children: Vec<_> = node
                .children(&mut cursor)
                .enumerate()
                .map(|(i, n)| (n, node.field_name_for_child(i as u32).map(str::to_string)))
                .collect();
            pending.extend(children.into_iter().rev());
        }
    }
    shapes
}

fn boundaries(root: Node) -> Vec<(usize, usize)> {
    let mut pending = vec![root];
    let mut leaves = Vec::new();
    while let Some(node) = pending.pop() {
        if comment(node) {
            continue;
        }
        if atom(node) || node.child_count() == 0 {
            leaves.push((node.start_byte() / 2, node.end_byte() / 2));
        } else {
            let mut cursor = node.walk();
            let children: Vec<_> = node.children(&mut cursor).collect();
            pending.extend(children.into_iter().rev());
        }
    }
    leaves
        .windows(2)
        .map(|pair| (pair[0].1, pair[1].0))
        .collect()
}

fn utf8_at(source: &str, unit: usize) -> usize {
    let mut units = 0;
    for (at, ch) in source.char_indices() {
        if units == unit {
            return at;
        }
        units += ch.len_utf16();
    }
    assert_eq!(units, unit);
    source.len()
}

struct Comparison<'a> {
    source: &'a str,
    suffix: &'a str,
    file: &'a str,
    shape: Vec<Shape>,
    facts: Value,
}

impl Comparison<'_> {
    fn group(&self, sites: &[(usize, &str)], counts: &mut BTreeMap<String, usize>) {
        if sites.is_empty() {
            return;
        }
        let (written, map) = Coordinates::insert(self.source, sites);
        let tree = parsed(&written, self.suffix);
        let src = parse::utf16_bytes(&parse::utf16_units(&written));
        if tree.root_node().has_error()
            || signature(tree.root_node(), &src, Some(&map)) != self.shape
        {
            if sites.len() > 1 {
                let middle = sites.len() / 2;
                self.group(&sites[..middle], counts);
                self.group(&sites[middle..], counts);
            } else {
                *counts
                    .entry("rejected-parse-or-token-change".into())
                    .or_default() += 1;
                eprintln!("comment insertion rejected {}:{} {:?}: non-comment structure/tokenization changed",self.file,sites[0].0,sites[0].1);
            }
            return;
        }
        let mut actual = facts(&written, self.suffix);
        map.facts(&mut actual);
        if let Some(change) = difference(&self.facts, &actual, "$") {
            if sites.len() > 1 {
                let middle = sites.len() / 2;
                self.group(&sites[..middle], counts);
                self.group(&sites[middle..], counts);
            }
            panic!("{}: locations {sites:?}: {change}", self.file);
        }
        *counts
            .entry(format!("accepted-{}", self.suffix))
            .or_default() += sites.len();
    }
}

pub(super) fn compare(
    source: &str,
    suffix: &str,
    file: &str,
    counts: &mut BTreeMap<String, usize>,
) {
    let tree = parsed(source, suffix);
    if tree.root_node().has_error() {
        *counts
            .entry("excluded-malformed-source".into())
            .or_default() += 1;
        eprintln!(
            "comment insertion excluded {file}: malformed source; fallback tested separately"
        );
        return;
    }
    if source
        .lines()
        .any(|line| line.trim_start().starts_with('#'))
        && suffix == "cs"
    {
        *counts
            .entry("excluded-preprocessor-source".into())
            .or_default() += 1;
        eprintln!("comment insertion excluded {file}: preprocessor directives");
        return;
    }
    let src = parse::utf16_bytes(&parse::utf16_units(source));
    let comparison = Comparison {
        source,
        suffix,
        file,
        shape: signature(tree.root_node(), &src, None),
        facts: facts(source, suffix),
    };
    let gaps: Vec<_> = boundaries(tree.root_node())
        .into_iter()
        .map(|(a, b)| (utf8_at(source, a), utf8_at(source, b)))
        .collect();
    for insertion in ["/* , *//* , */", "// ,\n", " "] {
        let sites: Vec<_> = gaps.iter().map(|&(_, at)| (at, insertion)).collect();
        comparison.group(&sites, counts);
    }
    let existing: Vec<_> = gaps
        .iter()
        .filter_map(|&(a, b)| {
            let gap = &source[a..b];
            (gap.chars().all(char::is_whitespace))
                .then(|| gap.find('\n').map(|at| (a + at, "// ,")))
                .flatten()
        })
        .collect();
    comparison.group(&existing, counts);
}

fn discover(root: &Path, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(Result::unwrap)
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if entry.file_type().unwrap().is_dir() {
            discover(&entry.path(), files);
        } else if entry.file_type().unwrap().is_file() {
            let p = entry.path();
            let name = p.file_name().unwrap().to_str().unwrap();
            if parse::is_csharp(name) || parse::is_rust(name) || parse::is_ts_js(name) {
                files.push(p);
            }
        }
    }
}

#[test]
fn extractor_comment_extras_ac_7_fixture_insertion_invariance() {
    let mut files = Vec::new();
    discover(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures"),
        &mut files,
    );
    let mut counts = BTreeMap::new();
    for file in files {
        compare(
            &std::fs::read_to_string(&file).unwrap(),
            file.extension().unwrap().to_str().unwrap(),
            file.to_str().unwrap(),
            &mut counts,
        );
    }
    for suffix in [
        "cs", "rs", "ts", "tsx", "js", "jsx", "mts", "cts", "mjs", "cjs",
    ] {
        assert!(
            counts
                .get(&format!("accepted-{suffix}"))
                .copied()
                .unwrap_or_default()
                > 0,
            "{suffix}: {counts:?}"
        );
    }
    eprintln!("comment insertion coverage {counts:?}");
}
