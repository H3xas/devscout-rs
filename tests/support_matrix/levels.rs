//! The level computation: each language's highest level is the one its entry
//! bar holds, read from the cells and the evidence the tree holds.

use std::fs;
use std::path::Path;

use devscout_rs::support_matrix::{Cell, Language, SupportMatrix};

/// One bar's result: whether it holds, and why it does not.
pub struct Bar {
    pub level: String,
    pub holds: bool,
    pub reasons: Vec<String>,
}

/// The three bars for one language, in data order.
pub fn report(matrix: &SupportMatrix, language_id: &str, root: &Path) -> Result<Vec<Bar>, String> {
    let language = matrix
        .language(language_id)
        .ok_or_else(|| format!("no language {language_id:?}"))?;
    Ok(matrix
        .levels()
        .iter()
        .map(|level| {
            let reasons = match level.id.as_str() {
                "stable" => stable_reasons(matrix, language, root),
                "preview" => preview_reasons(matrix, language),
                "experimental" => experimental_reasons(language, root),
                other => vec![format!("unknown level {other:?}")],
            };
            Bar {
                level: level.id.clone(),
                holds: reasons.is_empty(),
                reasons,
            }
        })
        .collect())
}

/// The highest bar that holds. The levels are ordered from the strongest
/// promise to the weakest, so the first holding bar decides the level.
pub fn highest(report: &[Bar]) -> Option<&Bar> {
    report.iter().find(|bar| bar.holds)
}

/// Every language whose declared level is not its highest holding level.
pub fn failures(matrix: &SupportMatrix, root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for language in matrix.languages() {
        let report = match report(matrix, &language.id, root) {
            Ok(report) => report,
            Err(reason) => {
                out.push(reason);
                continue;
            }
        };
        match highest(&report) {
            None => out.push(format!(
                "language {:?} meets no level bar: {}",
                language.id,
                summarize(&report)
            )),
            Some(top) if top.level != language.level => out.push(format!(
                "language {:?} declares level {:?}, and its highest level is {:?}: {}",
                language.id,
                language.level,
                top.level,
                summarize(&report)
            )),
            Some(_) => {}
        }
    }
    out
}

fn summarize(report: &[Bar]) -> String {
    let reasons: Vec<&str> = report
        .iter()
        .filter(|bar| !bar.holds)
        .flat_map(|bar| bar.reasons.iter().map(String::as_str))
        .collect();
    if reasons.is_empty() {
        "no bar reports a reason".to_string()
    } else {
        reasons.join("; ")
    }
}

fn stable_reasons(matrix: &SupportMatrix, language: &Language, root: &Path) -> Vec<String> {
    let mut reasons = Vec::new();
    for id in ["find", "refs", "read", "impact", "tests"] {
        let status = matrix
            .row(id)
            .and_then(|row| row.cells.get(&language.id))
            .map(|cell| cell.status.as_str())
            .unwrap_or("missing");
        if status != "supported" {
            reasons.push(format!("the `{id}` row is {status}"));
        }
    }
    catalogue_reasons(language, root, &mut reasons);
    precision_reasons(language, root, &mut reasons);
    reasons
}

fn catalogue_reasons(language: &Language, root: &Path, reasons: &mut Vec<String>) {
    match &language.catalogue {
        None => reasons.push("no construct catalogue page is named".to_string()),
        Some(path) if !is_catalogue(path) => {
            reasons.push(format!("`{path}` is not a construct catalogue page"));
        }
        Some(path) if !root.join(path).is_file() => {
            reasons.push(format!("`{path}` does not exist"));
        }
        Some(_) => {}
    }
}

fn is_catalogue(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("docs/reference/") else {
        return false;
    };
    let Some(stem) = rest.strip_suffix("-constructs.md") else {
        return false;
    };
    !stem.is_empty() && !stem.contains('/')
}

fn precision_reasons(language: &Language, root: &Path, reasons: &mut Vec<String>) {
    let Some(precision) = &language.precision else {
        reasons.push("no precision result is cited".to_string());
        return;
    };
    let text = match fs::read_to_string(root.join(&precision.result)) {
        Ok(text) => text,
        Err(_) => {
            reasons.push(format!("`{}` does not exist", precision.result));
            return;
        }
    };
    if !text.lines().any(|line| line.contains(&precision.quote)) {
        reasons.push(format!(
            "the quoted figure is not in `{}`",
            precision.result
        ));
    }
    if !precision.quote.contains(&precision.value) {
        reasons.push(format!(
            "the quoted figure does not contain `{}`",
            precision.value
        ));
    }
    match corpus_sha(root, &precision.corpus) {
        None => reasons.push(format!(
            "corpus `{}` is not registered with a SHA in bench/corpus.lock",
            precision.corpus
        )),
        Some(sha) if !text.contains(&sha) => reasons.push(format!(
            "`{}` does not name the corpus SHA `{sha}`",
            precision.result
        )),
        Some(_) => {}
    }
    match precision.value.parse::<f64>() {
        Ok(value) if value >= 0.98 => {}
        Ok(value) => reasons.push(format!("precision `{value}` is below 0.98")),
        Err(_) => reasons.push(format!("precision `{}` is not a number", precision.value)),
    }
}

/// The 40-hex SHA of a registered corpus, or `None` when the entry is missing,
/// unregistered or carries no usable SHA.
fn corpus_sha(root: &Path, id: &str) -> Option<String> {
    let text = fs::read_to_string(root.join("bench/corpus.lock")).ok()?;
    let mut inside = false;
    let mut status: Option<String> = None;
    let mut sha: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            if inside {
                break;
            }
            inside = line == format!("[{id}]");
            continue;
        }
        if !inside {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').to_string();
        match key.trim() {
            "status" => status = Some(value),
            "sha" => sha = Some(value),
            _ => {}
        }
    }
    if status.as_deref() != Some("registered") {
        return None;
    }
    let sha = sha?;
    if sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(sha)
    } else {
        None
    }
}

fn preview_reasons(matrix: &SupportMatrix, language: &Language) -> Vec<String> {
    let mut reasons = Vec::new();
    let find = matrix
        .row("find")
        .and_then(|row| row.cells.get(&language.id))
        .map(|cell| cell.status.as_str())
        .unwrap_or("missing");
    if find != "supported" {
        reasons.push(format!("`find` is {find}"));
    }
    let mut claimed = 0;
    if let Some(group) = matrix.group("relationships") {
        for row in &group.rows {
            let Some(cell) = row.cells.get(&language.id) else {
                continue;
            };
            if cell.status != "supported" && cell.status != "partial" {
                continue;
            }
            claimed += 1;
            if !names_a_test(cell) {
                reasons.push(format!("the `{}` relationship cell names no test", row.id));
            }
        }
    }
    if claimed == 0 {
        reasons.push("no relationships cell is Supported or Partial".to_string());
    }
    reasons
}

fn names_a_test(cell: &Cell) -> bool {
    cell.evidence
        .as_deref()
        .is_some_and(|items| items.iter().any(|item| item.test.is_some()))
}

fn experimental_reasons(language: &Language, root: &Path) -> Vec<String> {
    let Some(flag) = &language.flag else {
        return vec!["no flag is named".to_string()];
    };
    match fs::read_to_string(root.join("docs/reference/cli.md")) {
        Ok(text) if text.contains(flag) => Vec::new(),
        _ => vec![format!("the CLI reference does not document `{flag}`")],
    }
}
