//! The stability policy is the one source for the tiers, the deprecation
//! ledger and the CHANGELOG shape. Readers and a later release check parse
//! the same pages, so a drift between the pages, the generated reference and
//! the changelog must fail the build here rather than reach a reader.
//!
//! Every reader reports what it could not read. None returns an empty value
//! for a missing section or table, because an empty value reads as "no
//! surfaces" and would hide the defect.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

#[path = "stability_policy/release_assets.rs"]
mod release_assets;

type Failures = Vec<String>;
type Version = (u64, u64, u64);
type ParsedHeading = Result<(String, Option<Version>), String>;

const TIERS: [&str; 4] = ["Stable", "Preview", "Experimental", "Internal"];
const KINDS: [&str; 10] = [
    "verb",
    "option",
    "flag",
    "variable",
    "exit code",
    "output",
    "format",
    "language",
    "edge",
    "artifact",
];
const TIER_TABLE_HEADER: [&str; 3] = ["Surface", "Kind", "Note"];
const LEDGER_HEADER: [&str; 6] = ["Surface", "Tier", "Since", "Due", "Status", "Note"];
const LEDGER_TIERS: [&str; 4] = ["Stable", "Preview", "Experimental", "Docs path"];
const CHANGELOG_CATEGORIES: [&str; 7] = [
    "Added",
    "Changed",
    "Deprecated",
    "Removed",
    "Fixed",
    "Security",
    "Upgrade",
];
const OLD_PAGES: [&str; 4] = [
    "docs/answer-contract.md",
    "docs/csharp-coverage.md",
    "docs/dotnet-target-coverage.md",
    "docs/call-site-evidence-matrix.md",
];
const NEW_PAGES: [&str; 4] = [
    "reference/json-output.md",
    "reference/csharp-constructs.md",
    "reference/dotnet-targets.md",
    "reference/call-site-evidence.md",
];
const DECIDED_TIERS: [(&str, &str, &str); 35] = [
    ("verb", "init", "Stable"),
    ("verb", "map", "Stable"),
    ("verb", "find", "Stable"),
    ("verb", "refs", "Stable"),
    ("verb", "read", "Stable"),
    ("verb", "impact", "Stable"),
    ("verb", "tests", "Stable"),
    ("verb", "clear", "Stable"),
    ("option", "-C", "Stable"),
    ("option", "-h, --help", "Stable"),
    ("option", "-V, --version", "Stable"),
    ("exit code", "0", "Stable"),
    ("exit code", "1", "Stable"),
    ("exit code", "2", "Stable"),
    ("exit code", "3", "Stable"),
    ("variable", "SCOUT_REGISTRY", "Stable"),
    ("variable", "SCOUT_CONTENT_DB", "Stable"),
    ("variable", "SCOUT_TELEMETRY", "Stable"),
    ("verb", "compiler-facts", "Preview"),
    ("verb", "import-edges", "Preview"),
    ("verb", "export", "Preview"),
    ("verb", "stats", "Preview"),
    ("variable", "SCOUT_COMPILER_ENGINE", "Preview"),
    ("variable", "SCOUT_EXPERIMENTAL", "Preview"),
    ("flag", "--compact", "Preview"),
    ("verb", "at", "Experimental"),
    ("verb", "batch", "Experimental"),
    ("verb", "parse", "Internal"),
    ("verb", "spans", "Internal"),
    ("verb", "extract-dump", "Internal"),
    ("verb", "audit", "Internal"),
    ("verb", "hook", "Internal"),
    ("verb", "noop", "Internal"),
    ("variable", "SCOUT_DEBUG", "Internal"),
    ("variable", "SCOUT_EDGE_PROVENANCE", "Internal"),
];

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_file(relative: &str) -> String {
    let path = manifest_dir().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// The body of a `##` section, from the line after its heading to the next
/// `##` heading.
fn section<'a>(text: &'a str, heading: &str) -> Option<&'a str> {
    let mut offset = 0;
    let mut start = None;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']).trim_end();
        match start {
            None => {
                if trimmed == heading {
                    start = Some(offset + line.len());
                }
            }
            Some(begin) => {
                if trimmed.starts_with("## ") {
                    return Some(&text[begin..offset]);
                }
            }
        }
        offset += line.len();
    }
    start.map(|begin| &text[begin..])
}

/// The body of a `###` subsection, from the line after its heading to the next
/// `##` or `###` heading.
fn subsection<'a>(text: &'a str, heading: &str) -> Option<&'a str> {
    let mut offset = 0;
    let mut start = None;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']).trim_end();
        match start {
            None => {
                if trimmed == heading {
                    start = Some(offset + line.len());
                }
            }
            Some(begin) => {
                if trimmed.starts_with("## ") || trimmed.starts_with("### ") {
                    return Some(&text[begin..offset]);
                }
            }
        }
        offset += line.len();
    }
    start.map(|begin| &text[begin..])
}

/// The table rows of a Markdown table, with unescaped `|` as the separator and
/// `\|` kept inside its cell.
fn cells(row: &str) -> Vec<String> {
    let trimmed = row.trim();
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut characters = inner.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' if characters.peek() == Some(&'|') => {
                cell.push('|');
                characters.next();
            }
            '|' => {
                out.push(cell.trim().to_string());
                cell.clear();
            }
            _ => cell.push(character),
        }
    }
    out.push(cell.trim().to_string());
    out
}

fn table_blocks(text: &str) -> Vec<Vec<&str>> {
    let mut blocks = Vec::new();
    let mut current = Vec::new();
    for line in text.lines() {
        if line.starts_with('|') {
            current.push(line);
        } else if !current.is_empty() {
            blocks.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    blocks
}

fn table_with_header<'a>(text: &'a str, header: &[&str]) -> Option<Vec<&'a str>> {
    table_blocks(text).into_iter().find(|block| {
        !block.is_empty()
            && cells(block[0])
                .iter()
                .map(String::as_str)
                .eq(header.iter().copied())
    })
}

fn strip_code(cell: &str) -> String {
    let trimmed = cell.trim();
    trimmed
        .strip_prefix('`')
        .and_then(|rest| rest.strip_suffix('`'))
        .unwrap_or(trimmed)
        .to_string()
}

/// The spellings of an option cell, each the first word of a backticked token.
fn option_spellings(cell: &str) -> BTreeSet<String> {
    let mut spellings = BTreeSet::new();
    let mut inside = false;
    for part in cell.split('`') {
        if inside {
            if let Some(word) = part.split_whitespace().next() {
                spellings.insert(word.trim_end_matches(',').to_string());
            }
        }
        inside = !inside;
    }
    spellings
}

fn spellings_label(spellings: &BTreeSet<String>) -> String {
    spellings.iter().cloned().collect::<Vec<_>>().join(", ")
}

fn minor_of(value: &str) -> Option<u64> {
    let mut parts = value.split('.');
    let major = parts.next()?;
    let minor = parts.next()?;
    let patch = parts.next()?;
    if parts.next().is_some() || major != "0" || patch != "0" {
        return None;
    }
    if minor.is_empty() || !minor.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    minor.parse().ok()
}

fn version_of(value: &str) -> Option<Version> {
    let mut parts = value.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn format_version(version: Version) -> String {
    format!("{}.{}.{}", version.0, version.1, version.2)
}

/// The next `0.N.0` release after a `0.N.P` package version. A release edit
/// moves `[Unreleased]` into that version, so the checks that name a future
/// release derive it here instead of writing a version that later ships.
fn next_minor(value: &str) -> Option<String> {
    let Some((0, minor, _)) = version_of(value) else {
        return None;
    };
    Some(format!("0.{}.0", minor + 1))
}

#[derive(Debug)]
struct TierRow {
    surface: String,
    kind: String,
    tier: String,
    note: String,
    location: String,
}

fn tier_rows(stability: &str) -> (Vec<TierRow>, Failures) {
    let mut rows = Vec::new();
    let mut failures = Failures::new();
    let visible = release_assets::visible_markdown(stability);
    let stability = visible.as_str();
    for tier in TIERS {
        if stability
            .lines()
            .filter(|line| line.trim_end() == format!("## {tier}"))
            .count()
            != 1
        {
            failures.push(format!("stability.md duplicate or missing {tier} heading"));
        }
        let Some(body) = section(stability, &format!("## {tier}")) else {
            failures.push(format!("stability.md has no `## {tier}` section"));
            continue;
        };
        let blocks = table_blocks(body);
        if blocks.len() > 1 {
            failures.push(format!(
                "the {tier} section holds {} tables; it must hold at most one",
                blocks.len()
            ));
            continue;
        }
        let Some(block) = blocks.first() else {
            failures.push(format!("stability.md {tier} missing tier table"));
            continue;
        };
        if !cells(block[0])
            .iter()
            .map(String::as_str)
            .eq(TIER_TABLE_HEADER)
        {
            failures.push(format!(
                "the {tier} table header is `{}`; expected `| Surface | Kind | Note |`",
                block[0]
            ));
            continue;
        }
        if block.len() < 2
            || cells(block[1]).len() != 3
            || !cells(block[1]).iter().all(|cell| {
                cell.trim_matches(':').len() >= 3
                    && cell.trim_matches(':').chars().all(|c| c == '-')
            })
        {
            failures.push(format!("stability.md {tier} malformed separator"));
            continue;
        }
        for (index, line) in block.iter().enumerate().skip(2) {
            let row = cells(line);
            let number = index - 1;
            if row.len() != 3 {
                failures.push(format!(
                    "the {tier} table row {number} has {} columns; expected 3",
                    row.len()
                ));
                continue;
            }
            if !KINDS.contains(&row[1].as_str()) {
                failures.push(format!(
                    "the {tier} row `{}` has kind `{}`; expected one of {}",
                    row[0],
                    row[1],
                    KINDS.join(", ")
                ));
                continue;
            }
            rows.push(TierRow {
                surface: row[0].clone(),
                kind: row[1].clone(),
                tier: tier.to_string(),
                note: row[2].clone(),
                location: format!("stability.md {tier} row {number}"),
            });
        }
    }
    (rows, failures)
}

#[derive(Default)]
struct PageSurfaces {
    verbs: Vec<String>,
    options: Vec<BTreeSet<String>>,
    variables: Vec<String>,
    retired: Vec<String>,
    exit_codes: Vec<i64>,
    help_text: String,
}

fn verb_of(cell: &str) -> Option<String> {
    let token = strip_code(cell);
    let rest = token.strip_prefix("devscout ").unwrap_or(&token);
    rest.split_whitespace().next().map(str::to_string)
}

fn read_pages(cli: &str, environment: &str, exit_codes: &str) -> (PageSurfaces, Failures) {
    let mut pages = PageSurfaces::default();
    let mut failures = Failures::new();
    for (heading, header) in [
        ("## Commands", ["Command", "What you get"]),
        ("## Plumbing verbs", ["Command", "What it does"]),
    ] {
        match section(cli, heading) {
            None => failures.push(format!("cli.md has no `{heading}` section")),
            Some(body) => match table_with_header(body, &header) {
                None => failures.push(format!("cli.md `{heading}` has no command table")),
                Some(block) => {
                    for row in block.into_iter().skip(2) {
                        let row = cells(row);
                        match verb_of(&row[0]) {
                            Some(verb) => pages.verbs.push(verb),
                            None => failures.push(format!(
                                "cli.md `{heading}` row `{}` names no verb after `devscout`",
                                row[0]
                            )),
                        }
                    }
                }
            },
        }
    }
    match section(cli, "## Global options") {
        None => failures.push("cli.md has no `## Global options` section".to_string()),
        Some(body) => match table_with_header(body, &["Option", "Effect"]) {
            None => failures.push("cli.md `## Global options` has no option table".to_string()),
            Some(block) => {
                for row in block.into_iter().skip(2) {
                    let row = cells(row);
                    let spellings = option_spellings(&row[0]);
                    if spellings.is_empty() {
                        failures.push(format!(
                            "cli.md option row `{}` names no backticked option",
                            row[0]
                        ));
                    } else {
                        pages.options.push(spellings);
                    }
                }
            }
        },
    }
    match table_with_header(environment, &["Variable", "Effect", "Default"]) {
        None => failures.push("environment.md has no variable table".to_string()),
        Some(block) => {
            for row in block.into_iter().skip(2) {
                let row = cells(row);
                let name = strip_code(&row[0]);
                if name.is_empty() {
                    failures.push(format!(
                        "environment.md variable row `{}` names no variable",
                        row[0]
                    ));
                } else {
                    pages.variables.push(name);
                }
            }
        }
    }
    match section(environment, "## Retired variables") {
        None => failures.push("environment.md has no `## Retired variables` section".to_string()),
        Some(body) => match table_with_header(body, &["Variable", "Status"]) {
            None => failures
                .push("environment.md `## Retired variables` has no variable table".to_string()),
            Some(block) => {
                for row in block.into_iter().skip(2) {
                    let row = cells(row);
                    pages.retired.push(strip_code(&row[0]));
                }
            }
        },
    }
    match table_with_header(exit_codes, &["Code", "Constant", "Meaning", "Produced by"]) {
        None => failures.push("exit-codes.md has no code table".to_string()),
        Some(block) => {
            for row in block.into_iter().skip(2) {
                let row = cells(row);
                match row[0].trim().parse::<i64>() {
                    Ok(code) => pages.exit_codes.push(code),
                    Err(_) => failures.push(format!(
                        "exit-codes.md row `{}` names no integer code",
                        row[0]
                    )),
                }
            }
        }
    }
    match section(cli, "## Help text") {
        None => failures.push("cli.md has no `## Help text` section".to_string()),
        Some(body) => pages.help_text = body.to_string(),
    }
    (pages, failures)
}

fn coverage_failures(pages: &PageSurfaces, tiers: &[TierRow]) -> Failures {
    let mut failures = covered_failures(pages, tiers);
    failures.extend(uncovered_row_failures(pages, tiers));
    failures
}

fn covered_failures(pages: &PageSurfaces, tiers: &[TierRow]) -> Failures {
    let mut failures = Failures::new();
    for verb in &pages.verbs {
        let matched: Vec<&TierRow> = tiers
            .iter()
            .filter(|row| row.kind == "verb" && strip_code(&row.surface) == *verb)
            .collect();
        match matched.len() {
            0 => failures.push(format!("the verb `{verb}` is in no tier")),
            1 => {}
            count => failures.push(format!(
                "the verb `{verb}` is in {count} tiers: {}",
                tier_names(&matched)
            )),
        }
    }
    for option in &pages.options {
        let matched: Vec<&TierRow> = tiers
            .iter()
            .filter(|row| row.kind == "option" && option_spellings(&row.surface) == *option)
            .collect();
        match matched.len() {
            0 => failures.push(format!(
                "the option `{}` is in no tier",
                spellings_label(option)
            )),
            1 => {}
            count => failures.push(format!(
                "the option `{}` is in {count} tiers: {}",
                spellings_label(option),
                tier_names(&matched)
            )),
        }
    }
    for variable in &pages.variables {
        if variable == "HOME" {
            continue;
        }
        let matched: Vec<&TierRow> = tiers
            .iter()
            .filter(|row| row.kind == "variable" && strip_code(&row.surface) == *variable)
            .collect();
        match matched.len() {
            0 => failures.push(format!("the variable `{variable}` is in no tier")),
            1 => {}
            count => failures.push(format!(
                "the variable `{variable}` is in {count} tiers: {}",
                tier_names(&matched)
            )),
        }
    }
    for code in &pages.exit_codes {
        let identity = code.to_string();
        let matched: Vec<&TierRow> = tiers
            .iter()
            .filter(|row| row.kind == "exit code" && strip_code(&row.surface) == identity)
            .collect();
        match matched.len() {
            0 => failures.push(format!("the exit code `{code}` is in no tier")),
            1 => {}
            count => failures.push(format!(
                "the exit code `{code}` is in {count} tiers: {}",
                tier_names(&matched)
            )),
        }
    }
    failures
}

fn uncovered_row_failures(pages: &PageSurfaces, tiers: &[TierRow]) -> Failures {
    let mut failures = Failures::new();
    for row in tiers {
        match row.kind.as_str() {
            "verb" => {
                let identity = strip_code(&row.surface);
                if !pages.verbs.contains(&identity) {
                    failures.push(format!(
                        "stability.md gives a tier to the verb `{identity}`, which cli.md does not name"
                    ));
                }
            }
            "option" => {
                let spellings = option_spellings(&row.surface);
                if !pages.options.contains(&spellings) {
                    failures.push(format!(
                        "stability.md gives a tier to the option `{}`, which cli.md does not name",
                        row.surface.trim()
                    ));
                }
            }
            "variable" => {
                let identity = strip_code(&row.surface);
                if identity == "HOME" {
                    failures.push("`HOME` has no tier".to_string());
                } else if pages.retired.contains(&identity) {
                    failures.push(format!(
                        "the retired variable `{identity}` is outside the tiers"
                    ));
                } else if !pages.variables.contains(&identity) {
                    failures.push(format!(
                        "stability.md gives a tier to the variable `{identity}`, which environment.md does not name"
                    ));
                }
            }
            "exit code" => {
                let identity = strip_code(&row.surface);
                let named = pages
                    .exit_codes
                    .iter()
                    .any(|code| code.to_string() == identity);
                if !named {
                    failures.push(format!(
                        "stability.md gives a tier to the exit code `{identity}`, which exit-codes.md does not name"
                    ));
                }
            }
            "flag" => {
                let flag = strip_code(&row.surface);
                if !pages.help_text.contains(&flag) {
                    failures.push(format!("the flag `{flag}` is not in the cli.md help text"));
                }
            }
            _ => {}
        }
    }
    failures
}

fn tier_names(rows: &[&TierRow]) -> String {
    rows.iter()
        .map(|row| row.tier.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn decided_tier_failures(tiers: &[TierRow]) -> Failures {
    let mut failures = Failures::new();
    for (kind, name, tier) in DECIDED_TIERS {
        let matched: Vec<&TierRow> = tiers
            .iter()
            .filter(|row| row.kind == kind && has_name(row, name))
            .collect();
        match matched.len() {
            1 if matched[0].tier == tier => {}
            1 => failures.push(format!(
                "the {kind} `{name}` is in the {} tier; the decision gives {tier}",
                matched[0].tier
            )),
            count => failures.push(format!(
                "the decided {kind} `{name}` is in {count} tier rows; expected one"
            )),
        }
    }
    failures
}

fn has_name(row: &TierRow, name: &str) -> bool {
    if row.kind == "option" {
        let wanted: BTreeSet<String> = name
            .split(',')
            .map(|part| part.trim().to_string())
            .collect();
        option_spellings(&row.surface) == wanted
    } else {
        strip_code(&row.surface) == name
    }
}

#[derive(Clone)]
struct LedgerRow {
    surface: String,
    tier: String,
    since: String,
    due: String,
    status: String,
    note: String,
    row: usize,
}

fn ledger_row(row: &[String], number: usize) -> Result<LedgerRow, String> {
    let surface = row.first().cloned().unwrap_or_default();
    let prefix = format!("the ledger row {number} (`{surface}`)");
    if row.len() != LEDGER_HEADER.len() {
        return Err(format!(
            "{prefix} has {} columns; expected {}",
            row.len(),
            LEDGER_HEADER.len()
        ));
    }
    let (tier, since, due, status) = (&row[1], &row[2], &row[3], &row[4]);
    if !LEDGER_TIERS.contains(&tier.as_str()) {
        return Err(format!(
            "{prefix} has tier `{tier}`; expected Stable, Preview, Experimental or Docs path"
        ));
    }
    let Some(since_minor) = minor_of(since) else {
        return Err(format!(
            "{prefix} has Since `{since}`; expected a `0.N.0` version"
        ));
    };
    let Some(due_minor) = minor_of(due) else {
        return Err(format!(
            "{prefix} has Due `{due}`; expected a `0.N.0` version"
        ));
    };
    if tier == "Experimental" {
        if !["trial", "promoted", "dropped"].contains(&status.as_str()) {
            return Err(format!(
                "{prefix} has status `{status}` on an Experimental row; expected trial, promoted or dropped"
            ));
        }
        if due_minor != since_minor + 2 {
            return Err(format!(
                "{prefix} has an Experimental window of Since {since} to Due {due}; it must span exactly two minor releases"
            ));
        }
    } else {
        if !["deprecated", "removed"].contains(&status.as_str()) {
            return Err(format!(
                "{prefix} has status `{status}` on a {tier} row; expected deprecated or removed"
            ));
        }
        let minimum = if tier == "Stable" { 2 } else { 1 };
        if due_minor < since_minor + minimum {
            let window = if minimum == 2 {
                "at least two minor releases"
            } else {
                "at least one minor release"
            };
            return Err(format!(
                "{prefix} has a {tier} window of Since {since} to Due {due}; it must span {window}"
            ));
        }
    }
    Ok(LedgerRow {
        surface,
        tier: tier.clone(),
        since: since.clone(),
        due: due.clone(),
        status: status.clone(),
        note: row[5].clone(),
        row: number,
    })
}

fn ledger_rows(stability: &str) -> (Vec<LedgerRow>, Failures) {
    let mut rows = Vec::new();
    let mut failures = Failures::new();
    let Some(body) = section(stability, "## Deprecation ledger") else {
        return (
            rows,
            vec!["stability.md has no `## Deprecation ledger` section".to_string()],
        );
    };
    let blocks = table_blocks(body);
    if blocks.len() != 1 {
        failures.push(format!(
            "the deprecation ledger holds {} tables; it must hold exactly one",
            blocks.len()
        ));
        return (rows, failures);
    }
    let block = &blocks[0];
    if !cells(block[0]).iter().map(String::as_str).eq(LEDGER_HEADER) {
        failures.push(format!(
            "the deprecation ledger header is `{}`; expected `| Surface | Tier | Since | Due | Status | Note |`",
            block[0]
        ));
        return (rows, failures);
    }
    for (index, line) in block.iter().enumerate().skip(2) {
        let number = index - 1;
        match ledger_row(&cells(line), number) {
            Ok(row) => rows.push(row),
            Err(failure) => failures.push(failure),
        }
    }
    (rows, failures)
}

fn trial_agreement(ledger: &[LedgerRow], tiers: &[TierRow]) -> Failures {
    let mut failures = Failures::new();
    for row in ledger.iter().filter(|row| row.status == "trial") {
        let surface = strip_code(&row.surface);
        let found = tiers
            .iter()
            .any(|tier| tier.tier == "Experimental" && strip_code(&tier.surface) == surface);
        if !found {
            failures.push(format!(
                "the trial ledger row `{surface}` has no Experimental tier row"
            ));
        }
    }
    for tier in tiers.iter().filter(|tier| tier.tier == "Experimental") {
        let surface = strip_code(&tier.surface);
        let found = ledger
            .iter()
            .any(|row| row.status == "trial" && strip_code(&row.surface) == surface);
        if !found {
            failures.push(format!(
                "the Experimental tier row `{surface}` has no trial ledger row"
            ));
        }
    }
    failures
}

fn due_failures(ledger: &[LedgerRow], package_version: &str) -> Failures {
    let mut failures = Failures::new();
    let Some(current) = version_of(package_version).filter(|version| version.0 == 0) else {
        failures.push(format!(
            "the package version `{package_version}` is not a `0.N.P` version"
        ));
        return failures;
    };
    for row in ledger {
        if row.status != "deprecated" && row.status != "trial" {
            continue;
        }
        let Some(due) = version_of(&row.due) else {
            failures.push(format!(
                "the ledger row {} (`{}`) has an unreadable Due `{}`",
                row.row, row.surface, row.due
            ));
            continue;
        };
        if due <= current {
            failures.push(format!(
                "the ledger row {} (`{}`) is due at {}; the package version is {package_version}",
                row.row, row.surface, row.due
            ));
        }
    }
    failures
}

/// The ledger as its release records it: `RELEASING.md` step 1 removes the
/// surface of each open row due at the version and marks the row, so a check of
/// that release reads the settled rows, while the live deadline stays tied to
/// the package version.
fn settled_ledger(ledger: &[LedgerRow], version: &str) -> Result<Vec<LedgerRow>, String> {
    let Some(release) = version_of(version) else {
        return Err(format!(
            "the release version `{version}` is not a `0.N.P` version"
        ));
    };
    let mut settled = Vec::with_capacity(ledger.len());
    for row in ledger {
        let mut row = row.clone();
        if row.status == "deprecated" || row.status == "trial" {
            let Some(due) = version_of(&row.due) else {
                return Err(format!(
                    "the ledger row {} (`{}`) has an unreadable Due `{}`",
                    row.row, row.surface, row.due
                ));
            };
            if due <= release {
                row.status = if row.status == "trial" {
                    "dropped"
                } else {
                    "removed"
                }
                .to_string();
            }
        }
        settled.push(row);
    }
    Ok(settled)
}

fn prose_before_table(body: &str) -> bool {
    let mut prose = Vec::new();
    for line in body.lines() {
        if line.starts_with('|') {
            break;
        }
        prose.push(line);
    }
    prose.iter().any(|line| !line.trim().is_empty())
}

fn folded(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn valid_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let digits =
        |range: std::ops::Range<usize>| bytes[range].iter().all(|byte| byte.is_ascii_digit());
    if !digits(0..4) || !digits(5..7) || !digits(8..10) {
        return false;
    }
    let month: u32 = value[5..7].parse().unwrap_or(0);
    let day: u32 = value[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

fn parse_heading(rest: &str) -> ParsedHeading {
    if rest == "[Unreleased]" {
        return Ok(("Unreleased".to_string(), None));
    }
    if rest == "[0.1.0]" {
        return Ok(("0.1.0".to_string(), Some((0, 1, 0))));
    }
    let invalid = || {
        format!(
            "the CHANGELOG heading `## {rest}` is not `[Unreleased]`, `[X.Y.Z] - YYYY-MM-DD` or `[0.1.0]`"
        )
    };
    if !rest.starts_with('[') {
        return Err(invalid());
    }
    let close = rest.find(']').ok_or_else(invalid)?;
    let label = &rest[1..close];
    let version = version_of(label).ok_or_else(invalid)?;
    if version == (0, 1, 0) {
        return Err(invalid());
    }
    let after = &rest[close + 1..];
    let date = after.strip_prefix(" - ").ok_or_else(invalid)?;
    if !valid_date(date) {
        return Err(invalid());
    }
    Ok((label.to_string(), Some(version)))
}

fn link_definition(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix('[')?;
    let close = rest.find("]: ")?;
    let label = &rest[..close];
    let url = rest[close + 3..].trim();
    if label.is_empty() || url.is_empty() {
        return None;
    }
    Some((label.to_string(), url.to_string()))
}

struct Section {
    label: String,
    heading: usize,
    version: Option<Version>,
    body: Vec<String>,
}

fn check_bullet(label: &str, bullet: &[(usize, String)], failures: &mut Failures) {
    let Some((_, first)) = bullet.first() else {
        return;
    };
    if bullet.len() > 3 {
        failures.push(format!(
            "the `{label}` bullet starting `{first}` has {} lines; a bullet has at most 3",
            bullet.len()
        ));
    }
    for (_, line) in bullet {
        let width = line.chars().count();
        if width > 100 {
            failures.push(format!(
                "the `{label}` bullet line `{line}` has {width} characters; a line has at most 100"
            ));
        }
    }
}

fn parse_changelog(text: &str) -> (Vec<Section>, Vec<(String, String, usize)>, Failures) {
    let mut failures = Failures::new();
    let mut sections: Vec<Section> = Vec::new();
    let mut pending: Option<Section> = None;
    let mut definitions: Vec<(String, String, usize)> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if let Some((label, url)) = link_definition(line) {
            definitions.push((label, url, index));
            continue;
        }
        if let Some(rest) = line.strip_prefix("## ") {
            if let Some(section) = pending.take() {
                sections.push(section);
            }
            let rest = rest.trim_end();
            match parse_heading(rest) {
                Ok((label, version)) => {
                    pending = Some(Section {
                        label,
                        heading: index,
                        version,
                        body: Vec::new(),
                    });
                }
                Err(message) => {
                    failures.push(message);
                    pending = Some(Section {
                        label: rest.to_string(),
                        heading: index,
                        version: None,
                        body: Vec::new(),
                    });
                }
            }
        } else if let Some(section) = pending.as_mut() {
            section.body.push(line.to_string());
        }
    }
    if let Some(section) = pending.take() {
        sections.push(section);
    }
    (sections, definitions, failures)
}

/// The ruled CHANGELOG section labels whose `### Removed` text names every
/// old page. A release moves the note from `[Unreleased]` into its dated
/// section, so the note is looked up by content and not by heading.
fn removal_holders(sections: &[Section], pages: &[&str]) -> Vec<String> {
    let mut holders = Vec::new();
    for section in sections {
        let ruled = section.label == "Unreleased"
            || section.version.is_some_and(|version| version >= (0, 11, 0));
        if !ruled {
            continue;
        }
        let body = section.body.join("\n");
        let Some(removed) = subsection(&body, "### Removed") else {
            continue;
        };
        if pages.iter().all(|page| removed.contains(page)) {
            holders.push(section.label.clone());
        }
    }
    holders
}

fn heading_failures(sections: &[Section]) -> Failures {
    let mut failures = Failures::new();
    let Some(first) = sections.first() else {
        failures.push("the CHANGELOG has no version headings".to_string());
        return failures;
    };
    if first.label != "Unreleased" {
        failures.push(format!(
            "the CHANGELOG opens with `{}`; `[Unreleased]` comes first",
            first.label
        ));
    }
    let mut labels = BTreeSet::new();
    for section in sections {
        if !labels.insert(section.label.clone()) {
            failures.push(format!(
                "the CHANGELOG has more than one `[{}]` heading",
                section.label
            ));
        }
    }
    let versions: Vec<Version> = sections
        .iter()
        .skip(1)
        .filter_map(|section| section.version)
        .collect();
    for pair in versions.windows(2) {
        if pair[0] <= pair[1] {
            failures.push(format!(
                "the CHANGELOG version headings are out of order: {} then {}",
                format_version(pair[0]),
                format_version(pair[1])
            ));
        }
    }
    failures
}

fn ruled_failures(sections: &[Section]) -> Failures {
    let mut failures = Failures::new();
    for section in sections {
        let ruled = section.label == "Unreleased"
            || section.version.is_some_and(|version| version >= (0, 11, 0));
        if !ruled {
            continue;
        }
        let mut bullet: Vec<(usize, String)> = Vec::new();
        let mut open = false;
        for (offset, line) in section.body.iter().enumerate() {
            if line.trim().is_empty() {
                if open {
                    check_bullet(&section.label, &bullet, &mut failures);
                    bullet.clear();
                    open = false;
                }
                continue;
            }
            if let Some(category) = line.strip_prefix("### ") {
                if open {
                    check_bullet(&section.label, &bullet, &mut failures);
                    bullet.clear();
                    open = false;
                }
                let category = category.trim();
                if !CHANGELOG_CATEGORIES.contains(&category) {
                    failures.push(format!(
                        "the `{}` section uses the `{category}` heading; allowed are Added, Changed, Deprecated, Removed, Fixed, Security and Upgrade",
                        section.label
                    ));
                }
                continue;
            }
            if line.starts_with("- ") {
                if open {
                    check_bullet(&section.label, &bullet, &mut failures);
                }
                bullet.clear();
                bullet.push((offset, line.clone()));
                open = true;
                continue;
            }
            if open && (line.starts_with("  ") || line.starts_with('\t')) {
                bullet.push((offset, line.clone()));
                continue;
            }
            if open {
                check_bullet(&section.label, &bullet, &mut failures);
                bullet.clear();
                open = false;
            }
            failures.push(format!(
                "the `{}` section has text outside a bullet: `{line}`",
                section.label
            ));
        }
        if open {
            check_bullet(&section.label, &bullet, &mut failures);
        }
    }
    failures
}

fn expected_links(sections: &[Section], repository: &str) -> Vec<(String, String)> {
    let version_labels: Vec<(Version, String)> = sections
        .iter()
        .skip(1)
        .filter_map(|section| match section.version {
            Some(version) if version != (0, 1, 0) => Some((version, section.label.clone())),
            _ => None,
        })
        .collect();
    let mut expected: Vec<(String, String)> = Vec::new();
    if let Some((newest, _)) = version_labels.first() {
        expected.push((
            "Unreleased".to_string(),
            format!("{repository}/compare/v{}...HEAD", format_version(*newest)),
        ));
    }
    for (index, (_, label)) in version_labels.iter().enumerate() {
        let target = match version_labels.get(index + 1) {
            Some((older, _)) => format!(
                "{repository}/compare/v{}...v{label}",
                format_version(*older)
            ),
            None => format!("{repository}/tree/v{label}"),
        };
        expected.push((label.clone(), target));
    }
    expected
}

fn link_failures(
    sections: &[Section],
    definitions: &[(String, String, usize)],
    repository: &str,
) -> Failures {
    let mut failures = Failures::new();
    let expected = expected_links(sections, repository);
    let last_heading = sections.last().map(|section| section.heading).unwrap_or(0);
    let mut seen = BTreeSet::new();
    for (label, url, index) in definitions {
        if *index < last_heading {
            failures.push(format!(
                "the CHANGELOG defines `[{label}]` before the last version section"
            ));
        }
        if label == "0.1.0" {
            failures.push(
                "the CHANGELOG gives `[0.1.0]` a link definition, and 0.1.0 has no tag".to_string(),
            );
            continue;
        }
        if label != "Unreleased" && version_of(label).is_none() {
            continue;
        }
        if !seen.insert(label.clone()) {
            failures.push(format!("the CHANGELOG defines `[{label}]` more than once"));
        }
        match expected.iter().find(|(name, _)| name == label) {
            None => failures.push(format!(
                "the CHANGELOG defines `[{label}]`, which has no heading"
            )),
            Some((_, wanted)) if wanted != url => failures.push(format!(
                "the CHANGELOG link `[{label}]` is `{url}`; expected `{wanted}`"
            )),
            Some(_) => {}
        }
    }
    for (label, _) in &expected {
        if !seen.contains(label) {
            failures.push(format!(
                "the CHANGELOG has no link definition for `[{label}]`"
            ));
        }
    }
    let positions: Vec<usize> = definitions
        .iter()
        .filter_map(|(label, _, _)| expected.iter().position(|(name, _)| name == label))
        .collect();
    if !positions.windows(2).all(|pair| pair[0] < pair[1]) {
        failures.push("the CHANGELOG link definitions are out of order".to_string());
    }
    failures
}

fn changelog_failures(text: &str, repository: &str) -> Failures {
    let (sections, definitions, mut failures) = parse_changelog(text);
    failures.extend(heading_failures(&sections));
    failures.extend(ruled_failures(&sections));
    failures.extend(link_failures(&sections, &definitions, repository));
    failures
}

/// The CHANGELOG after the release step of `RELEASING.md`: the `[Unreleased]`
/// body becomes the dated section for `version`, and both compare links move.
fn released_changelog(text: &str, version: &str, date: &str, repository: &str) -> String {
    let heading = "## [Unreleased]";
    let start = text
        .find(heading)
        .expect("the CHANGELOG has no Unreleased heading");
    let Some(body) = section(text, heading) else {
        panic!("the CHANGELOG has no Unreleased section");
    };
    let body_end = start + heading.len() + body.len();
    let (sections, _, _) = parse_changelog(text);
    let newest = sections
        .iter()
        .skip(1)
        .find_map(|section| section.version)
        .map(format_version)
        .expect("the CHANGELOG has no dated section");
    let old = format!("[Unreleased]: {repository}/compare/v{newest}...HEAD");
    let fresh = format!(
        "[Unreleased]: {repository}/compare/v{version}...HEAD\n\
         [{version}]: {repository}/compare/v{newest}...v{version}"
    );
    let tail = text[body_end..].replacen(&old, &fresh, 1);
    assert_ne!(
        tail,
        text[body_end..],
        "the CHANGELOG has no `[Unreleased]` link for v{newest}"
    );
    format!(
        "{}{heading}\n\n## [{version}] - {date}\n{body}{tail}",
        &text[..start]
    )
}

fn single_row_ledger(row: &str) -> String {
    format!(
        "## Deprecation ledger\n\n| Surface | Tier | Since | Due | Status | Note |\n| --- | --- | --- | --- | --- | --- |\n{row}\n"
    )
}

fn good_ledger() -> String {
    let rows = [
        "| widget | Stable | 0.9.0 | 0.11.0 | deprecated | Use gadget instead |",
        "| gadget | Preview | 0.9.0 | 0.10.0 | deprecated | Use sprocket instead |",
        "| sprocket | Docs path | 0.9.0 | 0.10.0 | removed | Moved to `docs/reference/sprocket.md` |",
        "| trial-edge | Experimental | 0.9.0 | 0.11.0 | trial | Switch `--trial-edge` |",
    ];
    format!(
        "## Deprecation ledger\n\n| Surface | Tier | Since | Due | Status | Note |\n| --- | --- | --- | --- | --- | --- |\n{}\n",
        rows.join("\n")
    )
}

fn good_changelog() -> String {
    let mut text = String::new();
    text.push_str("# Changelog\n\n");
    text.push_str(
        "## [Unreleased]\n\n### Changed\n\n- one change ([guide](docs/guides/upgrading.md)).\n\n",
    );
    text.push_str("## [0.11.0] - 2026-10-20\n\n### Added\n\n- one thing.\n\n");
    text.push_str("## [0.10.0] - 2026-10-19\n\n### Fixed\n\n- one fix.\n\n");
    text.push_str("## [0.2.0] - 2026-08-25\n\n### Fixed\n\n- old fix.\n\n");
    text.push_str("## [0.1.0]\n\nInitial release.\n\n");
    text.push_str("[Unreleased]: https://example.test/compare/v0.11.0...HEAD\n");
    text.push_str("[0.11.0]: https://example.test/compare/v0.10.0...v0.11.0\n");
    text.push_str("[0.10.0]: https://example.test/compare/v0.2.0...v0.10.0\n");
    text.push_str("[0.2.0]: https://example.test/tree/v0.2.0\n");
    text
}

fn in_memory_row(surface: &str, tier: &str, since: &str, due: &str, status: &str) -> LedgerRow {
    LedgerRow {
        surface: surface.to_string(),
        tier: tier.to_string(),
        since: since.to_string(),
        due: due.to_string(),
        status: status.to_string(),
        note: String::new(),
        row: 1,
    }
}

#[test]
fn stability_policy_ac_1_page_has_the_tier_and_ledger_sections() {
    crate::test_process::run_test(None, || {
        let stability = read_file("docs/reference/stability.md");
        for heading in [
            "## Stable",
            "## Preview",
            "## Experimental",
            "## Internal",
            "## Deprecation ledger",
        ] {
            let count = stability
                .lines()
                .filter(|line| line.trim_end() == heading)
                .count();
            assert_eq!(count, 1, "`{heading}` must appear exactly once");
        }
        for tier in ["Stable", "Preview", "Internal"] {
            let body = section(&stability, &format!("## {tier}"))
                .unwrap_or_else(|| panic!("the {tier} section is missing"));
            assert!(
                prose_before_table(body),
                "the {tier} section states no rule before its table"
            );
        }
        let stable = section(&stability, "## Stable").expect("the Stable section is missing");
        let preview = section(&stability, "## Preview").expect("the Preview section is missing");
        let experimental =
            section(&stability, "## Experimental").expect("the Experimental section is missing");
        let internal = section(&stability, "## Internal").expect("the Internal section is missing");
        assert!(
            stable.to_lowercase().contains("two minor releases"),
            "the Stable rule does not name its two-minor-release window"
        );
        assert!(
            preview.to_lowercase().contains("one minor release"),
            "the Preview rule does not name its one-minor-release window"
        );
        let experimental_folded = folded(experimental);
        assert!(
            experimental_folded.contains("Go"),
            "the Experimental rule omits Go"
        );
        assert!(
            experimental_folded.contains("Drop"),
            "the Experimental rule omits Drop"
        );
        assert!(
            internal.to_lowercase().contains("no promise"),
            "the Internal rule does not state that it makes no promise"
        );
        let (tiers, tier_failures) = tier_rows(&stability);
        assert!(
            tier_failures.is_empty(),
            "the tier tables could not be read:\n  {}",
            tier_failures.join("\n  ")
        );
        let (ledger, ledger_failures) = ledger_rows(&stability);
        assert!(
            ledger_failures.is_empty(),
            "the ledger could not be read:\n  {}",
            ledger_failures.join("\n  ")
        );
        let trial = trial_agreement(&ledger, &tiers);
        assert!(
            trial.is_empty(),
            "an Experimental surface and the ledger disagree:\n  {}",
            trial.join("\n  ")
        );
        assert!(
        experimental_folded.contains(
            "A new edge kind or capability ships as Experimental first. Surfaces on by default in 0.11.0 or earlier keep the tier this page gives them."
        ),
        "the Experimental section does not hold the public sentence"
    );
    })
}

#[test]
fn stability_policy_ac_1_docs_link_the_page() {
    crate::test_process::run_test(None, || {
        let docs_readme = read_file("docs/README.md");
        let mut task_row = false;
        let mut reference_item = false;
        for line in docs_readme.lines() {
            if line.contains("reference/stability.md") {
                if line.trim_start().starts_with('|') {
                    task_row = true;
                }
                if line.trim_start().starts_with("- [") {
                    reference_item = true;
                }
            }
        }
        assert!(
            task_row,
            "docs/README.md has no task-table row for the page"
        );
        assert!(
            reference_item,
            "docs/README.md has no Reference item for the page"
        );

        let readme = read_file("README.md");
        let status =
            section(&readme, "## Project status").expect("README has no Project status section");
        assert!(
            status.contains("docs/reference/stability.md"),
            "Project status does not link the page"
        );
        assert!(
            !status.contains("minor release may change the artifact layout"),
            "Project status still holds the old artifact-layout clause"
        );

        let upgrading = read_file("docs/guides/upgrading.md");
        let layout = section(&upgrading, "## Artifact layout before 1.0")
            .expect("Upgrading has no artifact-layout section");
        assert!(
            layout.contains("../reference/stability.md"),
            "the 0.x artifact rule does not link the page"
        );

        let troubleshooting = read_file("docs/guides/troubleshooting.md");
        let wrong = section(
            &troubleshooting,
            "## After an upgrade, answers or artifacts look wrong",
        )
        .expect("Troubleshooting has no upgrade section");
        assert!(
            wrong.contains("../reference/stability.md"),
            "the 0.x artifact rule does not link the page"
        );
    })
}

#[test]
fn stability_policy_ac_2_every_named_surface_has_one_tier() {
    crate::test_process::run_test(None, || {
        let cli = read_file("docs/reference/cli.md");
        let environment = read_file("docs/reference/environment.md");
        let exit_codes = read_file("docs/reference/exit-codes.md");
        let stability = read_file("docs/reference/stability.md");
        let (pages, page_failures) = read_pages(&cli, &environment, &exit_codes);
        assert!(
            page_failures.is_empty(),
            "the reference pages could not be read:\n  {}",
            page_failures.join("\n  ")
        );
        let (tiers, tier_failures) = tier_rows(&stability);
        assert!(
            tier_failures.is_empty(),
            "the tier tables could not be read:\n  {}",
            tier_failures.join("\n  ")
        );
        let failures = coverage_failures(&pages, &tiers);
        assert!(
            failures.is_empty(),
            "a named surface has no single tier:\n  {}",
            failures.join("\n  ")
        );
    })
}

fn tier(surface: &str, kind: &str, tier: &str) -> TierRow {
    TierRow {
        surface: surface.to_string(),
        kind: kind.to_string(),
        tier: tier.to_string(),
        note: String::new(),
        location: "in-memory row".to_string(),
    }
}

fn assert_named(failures: &[String], surface: &str, phrase: &str) {
    assert!(
        failures
            .iter()
            .any(|failure| failure.contains(surface) && failure.contains(phrase)),
        "the refusal does not name `{surface}` and `{phrase}`: {failures:?}"
    );
}

#[test]
fn stability_policy_ac_2_surface_failures_name_the_surface() {
    crate::test_process::run_test(None, || {
        let pages = PageSurfaces {
            verbs: vec!["find".to_string()],
            help_text: "usage: devscout find <query>\n".to_string(),
            ..PageSurfaces::default()
        };
        assert_named(&coverage_failures(&pages, &[]), "find", "no tier");

        let pages = PageSurfaces {
            variables: vec!["SCOUT_DEBUG".to_string()],
            ..PageSurfaces::default()
        };
        let tiers = vec![
            tier("`SCOUT_DEBUG`", "variable", "Preview"),
            tier("`SCOUT_DEBUG`", "variable", "Internal"),
        ];
        assert_named(&coverage_failures(&pages, &tiers), "SCOUT_DEBUG", "2 tiers");

        let pages = PageSurfaces {
            verbs: vec!["find".to_string()],
            ..PageSurfaces::default()
        };
        let tiers = vec![
            tier("find", "verb", "Stable"),
            tier("ghost", "verb", "Preview"),
        ];
        assert_named(&coverage_failures(&pages, &tiers), "ghost", "does not name");

        let pages = PageSurfaces {
            variables: vec!["HOME".to_string()],
            ..PageSurfaces::default()
        };
        assert_named(
            &coverage_failures(&pages, &[tier("`HOME`", "variable", "Stable")]),
            "HOME",
            "no tier",
        );

        let pages = PageSurfaces {
            help_text: "usage: devscout find <query>\n".to_string(),
            ..PageSurfaces::default()
        };
        assert_named(
            &coverage_failures(&pages, &[tier("`--compact`", "flag", "Preview")]),
            "--compact",
            "help text",
        );

        let bad_kind =
        "## Stable\n\nA rule.\n\n| Surface | Kind | Note |\n| --- | --- | --- |\n| `find` | mystery | none |\n";
        assert_named(&tier_rows(bad_kind).1, "find", "mystery");

        let bad_header =
        "## Stable\n\nA rule.\n\n| Surface | Type | Note |\n| --- | --- | --- |\n| `find` | verb | none |\n";
        assert!(
            tier_rows(bad_header)
                .1
                .iter()
                .any(|failure| failure.contains("header")),
            "a wrong tier table header is not refused"
        );

        let (_, failures) = read_pages(
        "# CLI reference\n\n## Plumbing verbs\n\n| Command | What it does |\n| --- | --- |\n| `devscout parse <file>` | Dump |\n",
        "",
        "",
    );
        assert_named(&failures, "cli.md", "## Commands");
    })
}

#[test]
fn stability_policy_ac_2_each_surface_has_its_decided_tier() {
    crate::test_process::run_test(None, || {
        let stability = read_file("docs/reference/stability.md");
        let (tiers, failures) = tier_rows(&stability);
        assert!(
            failures.is_empty(),
            "the tier tables could not be read:\n  {}",
            failures.join("\n  ")
        );
        let decided = decided_tier_failures(&tiers);
        assert!(
            decided.is_empty(),
            "a surface is not in its decided tier:\n  {}",
            decided.join("\n  ")
        );
    })
}

#[test]
fn stability_policy_ac_3_the_ledger_rows_parse_and_keep_their_windows() {
    crate::test_process::run_test(None, || {
        let stability = read_file("docs/reference/stability.md");
        let (rows, failures) = ledger_rows(&stability);
        assert!(
            failures.is_empty(),
            "the ledger holds a row that does not parse:\n  {}",
            failures.join("\n  ")
        );
        assert!(!rows.is_empty(), "the ledger holds no rows");
    })
}

#[test]
fn enclosing_declaration_ac_12_the_experimental_section_names_its_only_surface() {
    crate::test_process::run_test(None, || {
        let stability = read_file("docs/reference/stability.md");
        let experimental =
            section(&stability, "## Experimental").expect("the Experimental section");
        assert!(
        folded(experimental)
            .contains("`at` and `batch` are the only Experimental surfaces in 0.11.0."),
        "the Experimental section does not name `at` and `batch` as its only surfaces in 0.11.0"
    );
        assert!(
            !stability.contains("No surface is Experimental in 0.11.0."),
            "the page still says that no surface is Experimental in 0.11.0"
        );
        let (tiers, failures) = tier_rows(&stability);
        assert!(failures.is_empty(), "the tier tables could not be read");
        let matching: Vec<&TierRow> = tiers
            .iter()
            .filter(|row| {
                row.kind == "variable" && strip_code(&row.surface) == "SCOUT_EXPERIMENTAL"
            })
            .collect();
        assert_eq!(
            matching.len(),
            1,
            "the variable is named by {} tier rows",
            matching.len()
        );
        assert_eq!(matching[0].tier, "Preview");
    })
}

#[test]
fn stability_policy_ac_3_malformed_rows_are_refused() {
    crate::test_process::run_test(None, || {
        let cases: [(&str, &str, &str); 12] = [
            (
                "| widget | Stable | 0.9.0 | 0.11.0 | deprecated |",
                "widget",
                "5 columns",
            ),
            (
                "| widget | Stable | 0.9.0 | 0.11.0 | deprecated | note | extra |",
                "widget",
                "7 columns",
            ),
            (
                "| widget | Beta | 0.9.0 | 0.11.0 | deprecated | note |",
                "widget",
                "Beta",
            ),
            (
                "| widget | Stable | 0.9.0 | 0.11.0 | gone | note |",
                "widget",
                "gone",
            ),
            (
                "| widget | Stable | 0.9.0 | 0.11.0 | trial | note |",
                "widget",
                "trial",
            ),
            (
                "| widget | Stable | 0.9 | 0.11.0 | deprecated | note |",
                "widget",
                "0.9",
            ),
            (
                "| widget | Stable | 0.9.0 | 1.0.0 | deprecated | note |",
                "widget",
                "1.0.0",
            ),
            (
                "| widget | Stable | 0.9.0 | 0.10.1 | deprecated | note |",
                "widget",
                "0.10.1",
            ),
            (
                "| widget | Stable | `0.9.0` | 0.11.0 | deprecated | note |",
                "widget",
                "`0.9.0`",
            ),
            (
                "| widget | Stable | 0.9.0 | 0.10.0 | deprecated | note |",
                "widget",
                "0.10.0",
            ),
            (
                "| widget | Preview | 0.10.0 | 0.10.0 | deprecated | note |",
                "widget",
                "0.10.0",
            ),
            (
                "| widget | Experimental | 0.8.0 | 0.11.0 | trial | note |",
                "widget",
                "0.11.0",
            ),
        ];
        for (row, surface, value) in cases {
            let text = single_row_ledger(row);
            let (_, failures) = ledger_rows(&text);
            assert_eq!(
                failures.len(),
                1,
                "the row `{row}` gave {failures:?}; it must give one refusal"
            );
            assert!(
                failures[0].contains(surface),
                "the refusal for `{row}` does not name the surface: {}",
                failures[0]
            );
            assert!(
                failures[0].contains(value),
                "the refusal for `{row}` does not name `{value}`: {}",
                failures[0]
            );
        }

        let text = "## Deprecation ledger\n\n| Surface | Tier | Since | Due | State | Note |\n| --- | --- | --- | --- | --- | --- |\n| widget | Stable | 0.9.0 | 0.11.0 | deprecated | note |\n";
        let (_, failures) = ledger_rows(text);
        assert_eq!(failures.len(), 1, "a wrong header gave {failures:?}");
        assert!(
            failures[0].contains("header"),
            "a wrong header is not refused: {}",
            failures[0]
        );

        let (rows, failures) = ledger_rows(&good_ledger());
        assert!(
            failures.is_empty(),
            "a good ledger was refused: {failures:?}"
        );
        assert_eq!(rows.len(), 4, "a good ledger lost a row");
    })
}

#[test]
fn stability_policy_ac_3_trial_rows_and_the_experimental_tier_agree() {
    crate::test_process::run_test(None, || {
        let stability = read_file("docs/reference/stability.md");
        let (ledger, ledger_failures) = ledger_rows(&stability);
        assert!(
            ledger_failures.is_empty(),
            "the ledger could not be read:\n  {}",
            ledger_failures.join("\n  ")
        );
        let (tiers, tier_failures) = tier_rows(&stability);
        assert!(
            tier_failures.is_empty(),
            "the tier tables could not be read:\n  {}",
            tier_failures.join("\n  ")
        );
        let failures = trial_agreement(&ledger, &tiers);
        assert!(
            failures.is_empty(),
            "a trial row and the Experimental tier disagree:\n  {}",
            failures.join("\n  ")
        );

        let orphan = in_memory_row("trial-edge", "Experimental", "0.9.0", "0.11.0", "trial");
        let failures = trial_agreement(&[orphan], &[]);
        assert!(
            failures.iter().any(
                |failure| failure.contains("trial-edge") && failure.contains("no Experimental")
            ),
            "a trial row without a tier row is not refused: {failures:?}"
        );

        let tiers = vec![TierRow {
            surface: "`trial-edge`".to_string(),
            kind: "edge".to_string(),
            tier: "Experimental".to_string(),
            note: String::new(),
            location: "in-memory row".to_string(),
        }];
        let failures = trial_agreement(&[], &tiers);
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("trial-edge") && failure.contains("no trial")),
            "a tier row without a trial row is not refused: {failures:?}"
        );
    })
}

#[test]
fn stability_policy_ac_4_no_open_row_is_due() {
    crate::test_process::run_test(None, || {
        let stability = read_file("docs/reference/stability.md");
        let (ledger, failures) = ledger_rows(&stability);
        assert!(
            failures.is_empty(),
            "the ledger could not be read:\n  {}",
            failures.join("\n  ")
        );
        let due = due_failures(&ledger, env!("CARGO_PKG_VERSION"));
        assert!(
            due.is_empty(),
            "an open ledger row is due:\n  {}",
            due.join("\n  ")
        );
    })
}

#[test]
fn stability_policy_ac_4_an_open_row_at_its_due_version_fails() {
    crate::test_process::run_test(None, || {
        let current = env!("CARGO_PKG_VERSION");
        let now = in_memory_row("widget", "Stable", "0.8.0", current, "deprecated");
        let failures = due_failures(&[now], current);
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("widget") && failure.contains(current)),
            "a deprecated row due now is not refused: {failures:?}"
        );

        let trial = in_memory_row("trial-edge", "Experimental", "0.8.0", current, "trial");
        let failures = due_failures(&[trial], current);
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("trial-edge")),
            "a trial row due now is not refused: {failures:?}"
        );

        let removed = in_memory_row("widget", "Stable", "0.8.0", current, "removed");
        let failures = due_failures(&[removed], current);
        assert!(
            failures.is_empty(),
            "a removed row due now was refused: {failures:?}"
        );

        let later_version = next_minor(current).expect("the package version has no next minor");
        let later = in_memory_row("widget", "Stable", "0.8.0", &later_version, "deprecated");
        let failures = due_failures(&[later], current);
        assert!(
            failures.is_empty(),
            "a row due at the next minor was refused: {failures:?}"
        );

        let failures = due_failures(&[], "1.0.0");
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("1.0.0") && failure.contains("0.N.P")),
            "a package version outside 0.N.P is not refused with the version: {failures:?}"
        );
    })
}

#[test]
fn stability_policy_ac_5_the_moved_page_stubs_are_gone() {
    crate::test_process::run_test(None, || {
        for path in OLD_PAGES {
            assert!(
                !manifest_dir().join(path).exists(),
                "{path} was not deleted"
            );
        }
        let stability = read_file("docs/reference/stability.md");
        let (ledger, failures) = ledger_rows(&stability);
        assert!(
            failures.is_empty(),
            "the ledger could not be read:\n  {}",
            failures.join("\n  ")
        );
        for (old, new_page) in OLD_PAGES.iter().zip(NEW_PAGES) {
            let row = ledger
                .iter()
                .find(|row| row.surface == *old)
                .unwrap_or_else(|| panic!("the ledger has no row for {old}"));
            assert_eq!(
                row.tier, "Docs path",
                "the row for {old} has the wrong tier"
            );
            assert_eq!(row.since, "0.9.0", "the row for {old} has the wrong Since");
            assert_eq!(row.due, "0.10.0", "the row for {old} has the wrong Due");
            assert_eq!(
                row.status, "removed",
                "the row for {old} has the wrong status"
            );
            let sibling = new_page.strip_prefix("reference/").unwrap();
            assert!(
                row.note.contains(&format!("]({sibling})")),
                "the note for {old} does not link to sibling {sibling}: {}",
                row.note
            );
        }

        let upgrading = read_file("docs/guides/upgrading.md");
        let moved = section(&upgrading, "## Moved documentation pages")
            .expect("Upgrading has no moved-pages section");
        assert!(
            moved.contains("removed in 0.11.0"),
            "the moved-pages section does not say the old paths are gone"
        );
        for old in OLD_PAGES {
            assert!(
                moved.contains(old),
                "the moved-pages section does not name {old}"
            );
        }
        for new_page in NEW_PAGES {
            assert!(
                moved.contains(new_page),
                "the moved-pages section does not name {new_page}"
            );
        }

        let bench = read_file("bench/ts_parity.py");
        assert!(
            !bench.contains("docs/answer-contract.md"),
            "the bench comment still names the old path"
        );
        assert!(
            bench.contains("docs/reference/json-output.md"),
            "the bench comment does not name the new path"
        );

        let changelog = read_file("CHANGELOG.md");
        let (sections, _, parse_failures) = parse_changelog(&changelog);
        assert!(
            parse_failures.is_empty(),
            "the CHANGELOG could not be read:\n  {}",
            parse_failures.join("\n  ")
        );
        let holders = removal_holders(&sections, &OLD_PAGES);
        assert_eq!(
            holders.len(),
            1,
            "the removal note is in {holders:?}; it must be in exactly one ruled section"
        );
        let holder_body = sections
            .iter()
            .find(|section| section.label == holders[0])
            .expect("the removal section vanished")
            .body
            .join("\n");
        let removed = subsection(&holder_body, "### Removed")
            .expect("the removal section has no Removed subsection");
        for old in OLD_PAGES {
            assert!(
                removed.contains(old),
                "the Removed bullet does not name {old}"
            );
        }
    })
}

#[test]
fn stability_policy_ac_6_the_changelog_keeps_its_rules() {
    crate::test_process::run_test(None, || {
        let changelog = read_file("CHANGELOG.md");
        let failures = changelog_failures(&changelog, env!("CARGO_PKG_REPOSITORY"));
        assert!(
            failures.is_empty(),
            "the CHANGELOG breaks its rules:\n  {}",
            failures.join("\n  ")
        );
    })
}

fn expect_changelog_failure(text: &str, phrase: &str, context: &str) {
    let failures = changelog_failures(text, "https://example.test");
    assert!(
        failures.iter().any(|failure| failure.contains(phrase)),
        "{context}: {failures:?}"
    );
}

fn changelog_shape_cases(good: &str) {
    expect_changelog_failure(
        &good.replace("### Changed", "### Docs"),
        "Docs",
        "a bad category is not refused",
    );
    expect_changelog_failure(
        &good.replace(
            "- one change ([guide](docs/guides/upgrading.md)).",
            "- one\n  two\n  three\n  four",
        ),
        "at most 3",
        "a four-line bullet is not refused",
    );
    expect_changelog_failure(
        &good.replace(
            "- one change ([guide](docs/guides/upgrading.md)).",
            &format!("- {}", "x".repeat(99)),
        ),
        "101 characters",
        "a 101-character line is not refused",
    );
    expect_changelog_failure(
        &good.replace(
            "### Changed\n\n- one change",
            "### Changed\n\nA stray paragraph.\n\n- one change",
        ),
        "outside a bullet",
        "text outside a bullet is not refused",
    );
}

fn changelog_heading_cases(good: &str) {
    expect_changelog_failure(
        &good.replace("## [0.11.0] - 2026-10-20", "## [0.11.0] 2026-10-20"),
        "is not",
        "a bad heading is not refused",
    );
    expect_changelog_failure(
        &good.replace("## [0.10.0] - 2026-10-19", "## [0.12.0] - 2026-10-19"),
        "out of order",
        "version headings out of order are not refused",
    );
}

fn changelog_link_cases(good: &str) {
    expect_changelog_failure(
        &good.replace(
            "[0.10.0]: https://example.test/compare/v0.2.0...v0.10.0\n",
            "",
        ),
        "no link definition",
        "a missing link definition is not refused",
    );
    expect_changelog_failure(
        &good.replace(
            "[0.10.0]: https://example.test/compare/v0.2.0...v0.10.0",
            "[0.10.0]: https://example.test/compare/v0.8.0...v0.10.0",
        ),
        "v0.8.0",
        "a wrong compare target is not refused",
    );
    expect_changelog_failure(
        &good.replace(
            "[Unreleased]: https://example.test/compare/v0.11.0...HEAD",
            "[Unreleased]: https://example.test/compare/v0.10.0...HEAD",
        ),
        "Unreleased",
        "an Unreleased link with an older tag is not refused",
    );
    let mut with_old_definition = good.to_string();
    with_old_definition.push_str("[0.1.0]: https://example.test/tree/v0.1.0\n");
    expect_changelog_failure(
        &with_old_definition,
        "0.1.0",
        "a definition for 0.1.0 is not refused",
    );
    let mut with_orphan = good.to_string();
    with_orphan.push_str("[0.9.9]: https://example.test/compare/v0.8.0...v0.9.9\n");
    expect_changelog_failure(
        &with_orphan,
        "no heading",
        "a definition with no heading is not refused",
    );
}

#[test]
fn stability_policy_ac_6_the_release_edit_keeps_the_rules_green() {
    crate::test_process::run_test(None, || {
        let repository = env!("CARGO_PKG_REPOSITORY");
        let current = env!("CARGO_PKG_VERSION");
        let version = next_minor(current).expect("the package version has no next minor");
        let released = released_changelog(
            &read_file("CHANGELOG.md"),
            &version,
            "2026-10-20",
            repository,
        );

        let failures = changelog_failures(&released, repository);
        assert!(
            failures.is_empty(),
            "a valid release edit breaks the CHANGELOG rules:\n  {}",
            failures.join("\n  ")
        );

        let (sections, _, parse_failures) = parse_changelog(&released);
        assert!(
            parse_failures.is_empty(),
            "the released CHANGELOG could not be read:\n  {}",
            parse_failures.join("\n  ")
        );
        let holders = removal_holders(&sections, &OLD_PAGES);
        assert_eq!(
            holders.len(),
            1,
            "the release edit leaves the removal note in {holders:?}"
        );

        let (ledger, ledger_failures) = ledger_rows(&read_file("docs/reference/stability.md"));
        assert!(
            ledger_failures.is_empty(),
            "the ledger could not be read:\n  {}",
            ledger_failures.join("\n  ")
        );
        let settled = settled_ledger(&ledger, &version).unwrap_or_else(|failure| {
            panic!("the {version} release cannot settle the ledger: {failure}")
        });
        let due = due_failures(&settled, &version);
        assert!(
            due.is_empty(),
            "the {version} release leaves an open ledger row due:\n  {}",
            due.join("\n  ")
        );

        let after = next_minor(&version).expect("the release version has no next minor");
        let two_after = next_minor(&after).expect("the next release version has no next minor");

        // A row due at this release stays refused until the release edit settles it.
        let closing = in_memory_row("sprocket", "Preview", current, &version, "deprecated");
        let unsettled = due_failures(std::slice::from_ref(&closing), &version);
        assert!(
            unsettled.iter().any(|failure| failure.contains("sprocket")),
            "a row due at {version} is not refused before its release settles it: {unsettled:?}"
        );
        let settled_row = settled_ledger(std::slice::from_ref(&closing), &version)
            .expect("the release version is readable");
        let due = due_failures(&settled_row, &version);
        assert!(
            due.is_empty(),
            "the settled row is still due at {version}: {due:?}"
        );

        // Each tier keeps its whole window: a row recorded by this release is still
        // pending at it, so the release must not fail its own policy suite.
        let preview = in_memory_row("stats", "Preview", &version, &after, "deprecated");
        let stable = in_memory_row("init", "Stable", &version, &two_after, "deprecated");
        let trial = in_memory_row("bus-hop", "Experimental", &version, &two_after, "trial");
        for row in [&preview, &stable, &trial] {
            let failures = due_failures(std::slice::from_ref(row), &version);
            assert!(
                failures.is_empty(),
                "the {} row `{}` is refused at its deprecating release {version}: {failures:?}",
                row.tier,
                row.surface
            );
        }

        let due = due_failures(std::slice::from_ref(&preview), &after);
        assert!(
            due.iter().any(|failure| failure.contains("stats")),
            "a one-minor Preview deprecation is not due at {after}: {due:?}"
        );
        let settled_row = settled_ledger(std::slice::from_ref(&preview), &after)
            .expect("the release version is readable");
        let due = due_failures(&settled_row, &after);
        assert!(
            due.is_empty(),
            "the {after} release leaves the settled Preview row due: {due:?}"
        );
    })
}

#[test]
fn stability_policy_ac_6_malformed_changelogs_fail() {
    crate::test_process::run_test(None, || {
        let good = good_changelog();
        let failures = changelog_failures(&good, "https://example.test");
        assert!(
            failures.is_empty(),
            "a good in-memory CHANGELOG was refused: {failures:?}"
        );
        changelog_shape_cases(&good);
        changelog_heading_cases(&good);
        changelog_link_cases(&good);
    })
}

mod test_process;
