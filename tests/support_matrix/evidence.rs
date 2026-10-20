//! The evidence check: every Supported or Partial cell names a test or a
//! fixture that exists in the tree, and every level claim names a result file
//! that holds its quoted figure.

use std::fs;
use std::path::Path;

use devscout_rs::support_matrix::{Cell, SupportMatrix};

/// Every evidence failure in the tree at `root`.
pub fn failures(matrix: &SupportMatrix, root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for group in &matrix.groups {
        for row in &group.rows {
            for (language, cell) in &row.cells {
                if cell.status == "supported" || cell.status == "partial" {
                    check_cell(root, &row.id, language, cell, &mut out);
                }
                check_placeholder(&row.id, language, cell, &mut out);
            }
        }
    }
    out.extend(precision_failures(matrix, root));
    out
}

fn check_cell(root: &Path, row: &str, language: &str, cell: &Cell, out: &mut Vec<String>) {
    let owner = format!("{row}/{language}");
    let items = cell.evidence.as_deref().unwrap_or(&[]);
    if items.is_empty() {
        out.push(format!("{owner}: a {} cell names no evidence", cell.status));
        return;
    }
    for item in items {
        match (&item.test, &item.fixture) {
            (Some(test), None) => check_test(root, &owner, test, out),
            (None, Some(fixture)) => check_fixture(root, &owner, fixture, out),
            _ => out.push(format!(
                "{owner}: an evidence item names neither one test nor one fixture"
            )),
        }
    }
}

fn check_test(root: &Path, owner: &str, spec: &str, out: &mut Vec<String>) {
    let Some((path, function)) = spec.split_once("::") else {
        out.push(format!("{owner}: `{spec}` is not <path>::<function>"));
        return;
    };
    if !(path.starts_with("src/") || path.starts_with("tests/")) || !path.ends_with(".rs") {
        out.push(format!(
            "{owner}: `{path}` is not a Rust file under src/ or tests/"
        ));
        return;
    }
    let text = match fs::read_to_string(root.join(path)) {
        Ok(text) => text,
        Err(_) => {
            out.push(format!("{owner}: `{path}` does not exist"));
            return;
        }
    };
    match test_function_state(&text, function) {
        TestState::Present => {}
        TestState::Ignored => out.push(format!("{owner}: `{path}::{function}` is ignored")),
        TestState::Missing => out.push(format!(
            "{owner}: `{path}` has no test function `{function}`"
        )),
    }
}

fn check_fixture(root: &Path, owner: &str, fixture: &str, out: &mut Vec<String>) {
    if !fixture.starts_with("fixtures/") {
        out.push(format!("{owner}: `{fixture}` is not under fixtures/"));
        return;
    }
    let path = root.join(fixture);
    if !path.is_dir() {
        out.push(format!("{owner}: `{fixture}` is not a directory"));
        return;
    }
    if !holds_a_file(&path) {
        out.push(format!("{owner}: `{fixture}` holds no file"));
    }
}

fn holds_a_file(path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        path.is_file() || (path.is_dir() && holds_a_file(&path))
    })
}

fn check_placeholder(row: &str, language: &str, cell: &Cell, out: &mut Vec<String>) {
    let mut values: Vec<&str> = Vec::new();
    if let Some(note) = &cell.note {
        values.push(note);
    }
    for item in cell.evidence.as_deref().unwrap_or(&[]) {
        if let Some(test) = &item.test {
            values.push(test);
        }
        if let Some(fixture) = &item.fixture {
            values.push(fixture);
        }
    }
    if values
        .iter()
        .any(|value| value.trim().eq_ignore_ascii_case("verify"))
    {
        out.push(format!("{row}/{language}: a `verify` placeholder remains"));
    }
}

fn precision_failures(matrix: &SupportMatrix, root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for language in matrix.languages() {
        let Some(precision) = &language.precision else {
            continue;
        };
        let text = match fs::read_to_string(root.join(&precision.result)) {
            Ok(text) => text,
            Err(_) => {
                out.push(format!(
                    "{} precision: `{}` does not exist",
                    language.id, precision.result
                ));
                continue;
            }
        };
        if !text.lines().any(|line| line.contains(&precision.quote)) {
            out.push(format!(
                "{} precision: the quoted figure is not in `{}`",
                language.id, precision.result
            ));
        }
        if !precision.quote.contains(&precision.value) {
            out.push(format!(
                "{} precision: the quoted figure does not contain `{}`",
                language.id, precision.value
            ));
        }
    }
    out
}

enum TestState {
    Present,
    Ignored,
    Missing,
}

/// A `#[test]` function named `function`: present unless `#[ignore]` sits
/// beside it, and missing when no test attribute does.
fn test_function_state(text: &str, function: &str) -> TestState {
    let lines: Vec<&str> = text.lines().collect();
    let mut state = TestState::Missing;
    for (index, line) in lines.iter().enumerate() {
        if !starts_function(line, function) {
            continue;
        }
        let mut has_test = false;
        let mut has_ignore = false;
        let mut cursor = index;
        while cursor > 0 {
            cursor -= 1;
            let attribute = lines[cursor].trim();
            if attribute.starts_with("//") || attribute.is_empty() {
                continue;
            }
            if attribute.starts_with("#[") {
                if attribute == "#[test]" {
                    has_test = true;
                }
                if attribute.starts_with("#[ignore") {
                    has_ignore = true;
                }
                continue;
            }
            break;
        }
        if has_test && !has_ignore {
            return TestState::Present;
        }
        if has_test {
            state = TestState::Ignored;
        }
    }
    state
}

fn starts_function(line: &str, function: &str) -> bool {
    let Some(position) = line.find("fn ") else {
        return false;
    };
    let rest = &line[position + 3..];
    let Some(after) = rest.strip_prefix(function) else {
        return false;
    };
    after.starts_with('(')
        || after.starts_with('<')
        || after.chars().next().is_some_and(char::is_whitespace)
}
