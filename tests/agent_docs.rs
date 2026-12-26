//! The agent documentation contract: the `llms.txt` index, the agent guide and
//! the one instruction file for coding agents.
//!
//! Every check reads tracked files and `git ls-files` only. A parser takes its
//! text as a parameter, so a bad sample can show the message a real page would
//! produce without a fixture repository.

mod test_process;

#[path = "docs_sync/anchors.rs"]
#[allow(dead_code)]
mod anchors;

#[path = "docs_sync/heuristic_filters.rs"]
mod heuristic_filters;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

const LLMS_TXT: &str = "llms.txt";
const AGENT_GUIDE: &str = "docs/agent-guide.md";
const AGENTS_MD: &str = "AGENTS.md";
const DOCS_INDEX: &str = "docs/README.md";
const README: &str = "README.md";
const CLI_REFERENCE: &str = "docs/reference/cli.md";
const JSON_OUTPUT: &str = "docs/reference/json-output.md";

/// The cache generation names this build writes, from the storage reference at
/// the implementation base.
const CACHE_GENERATION_NAMES: [&str; 2] = ["fragments-v66.json", "fragments-index-v66.json"];

/// The comment rules carried unchanged from `CLAUDE.md`.
const CARRIED_COMMENT_RULES: &str =
    "Code shows how; a comment earns its place only by carrying a *why* the
code can't. Test intent belongs in the test itself or the fixture
README. A hook and CI reject \"Case X:\" notes, file:line citations,
tracker ids, tool/model names, plan labels (\"Unit A3 item 4\", bare
\"item 7\"), and test narration (\"probes\", \"exercises the\") in comments
and commit messages.

Bad:  `// Case a: Widget shares a name with Gadget -- probes bare-name lookup`
Good: `// Bare-name lookup must skip nested types to avoid Widget/Gadget collisions`";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn tracked() -> BTreeSet<String> {
    let output = test_process::git_command()
        .arg("-C")
        .arg(root())
        .args(["ls-files", "-z"])
        .output()
        .unwrap_or_else(|error| panic!("cannot run git ls-files: {error}"));
    assert!(
        output.status.success(),
        "git ls-files failed (exit {:?}): {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    String::from_utf8(output.stdout)
        .expect("git ls-files returned a non-UTF-8 path")
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}

fn is_tracked_path(tracked: &BTreeSet<String>, token: &str) -> bool {
    if tracked.contains(token) {
        return true;
    }
    let prefix = if token.ends_with('/') {
        token.to_string()
    } else {
        format!("{token}/")
    };
    tracked.iter().any(|path| path.starts_with(&prefix))
}

#[derive(Debug, Clone)]
struct Link {
    target: String,
    line: usize,
}

fn is_fence(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("```") || trimmed.starts_with("~~~")
}

// Every inline `[text](target)` link, outside fenced code. Images are not links.
fn inline_links(text: &str) -> Vec<Link> {
    let mut links = Vec::new();
    let mut in_fence = false;
    for (index, line) in text.lines().enumerate() {
        if is_fence(line) {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let bytes = line.as_bytes();
        let mut cursor = 0usize;
        while cursor < bytes.len() {
            if bytes[cursor] != b']' || bytes.get(cursor + 1) != Some(&b'(') {
                cursor += 1;
                continue;
            }
            if cursor > 0 && bytes[cursor - 1] == b'!' {
                cursor += 1;
                continue;
            }
            let start = cursor + 2;
            let Some(close) = line[start..].find(')').map(|offset| start + offset) else {
                break;
            };
            let target = line[start..close].trim().to_string();
            if !target.is_empty() {
                links.push(Link {
                    target,
                    line: index + 1,
                });
            }
            cursor = close + 1;
        }
    }
    links
}

fn split_target(target: &str) -> (&str, Option<&str>) {
    match target.split_once('#') {
        Some((file, fragment)) => (file, Some(fragment)),
        None => (target, None),
    }
}

fn normalize_path(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                parts.pop();
            }
            Component::CurDir => {}
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            _ => {}
        }
    }
    parts.join("/")
}

fn normalize_relative(source: &str, target: &str) -> String {
    if target.is_empty() {
        return source.to_string();
    }
    let directory = Path::new(source).parent().unwrap_or(Path::new(""));
    normalize_path(&directory.join(target))
}

fn has_scheme(target: &str) -> bool {
    let head = target.split('/').next().unwrap_or(target);
    head.contains(':')
}

fn heading_slugs(text: &str) -> BTreeSet<String> {
    let mut slugs = BTreeSet::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut in_fence = false;
    for line in text.lines() {
        if is_fence(line) {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let trimmed = line.trim_end();
        let level = trimmed
            .chars()
            .take_while(|character| *character == '#')
            .count();
        if level == 0 || level > 6 {
            continue;
        }
        let Some(rest) = trimmed[level..].strip_prefix(' ') else {
            continue;
        };
        let base = anchors::slug(rest.trim());
        let count = seen.entry(base.clone()).or_insert(0);
        let slug = if *count == 0 {
            base
        } else {
            format!("{base}-{count}")
        };
        *count += 1;
        slugs.insert(slug);
    }
    slugs
}

fn check_links(
    source: &str,
    text: &str,
    tracked: &BTreeSet<String>,
    headings: &BTreeMap<String, BTreeSet<String>>,
) -> Result<(), String> {
    for link in inline_links(text) {
        let (file, fragment) = split_target(&link.target);
        if has_scheme(&link.target) || file.starts_with('/') {
            return Err(format!(
                "{source}:{}: the link {} is not relative",
                link.line, link.target
            ));
        }
        let resolved = normalize_relative(source, file);
        if !tracked.contains(&resolved) {
            return Err(format!(
                "{source}:{}: the link {} names {resolved}, which git ls-files does not list",
                link.line, link.target
            ));
        }
        if let Some(fragment) = fragment {
            let slugs = headings.get(&resolved).cloned().unwrap_or_default();
            if !slugs.contains(fragment) {
                return Err(format!(
                    "{source}:{}: the link {} names the anchor {fragment}, which no heading of {resolved} answers",
                    link.line, link.target
                ));
            }
        }
    }
    Ok(())
}

fn code_spans(text: &str) -> Vec<String> {
    let mut spans = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('`') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('`') else {
            break;
        };
        spans.push(after[..close].to_string());
        rest = &after[close + 1..];
    }
    spans
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn looks_like_version(text: &str) -> bool {
    let characters: Vec<char> = text.chars().collect();
    let mut index = 0usize;
    while index < characters.len() {
        let start = index;
        let mut cursor = index;
        if (characters[cursor] == 'v' || characters[cursor] == 'V')
            && characters
                .get(cursor + 1)
                .is_some_and(|next| next.is_ascii_digit())
        {
            cursor += 1;
        }
        if !characters[cursor].is_ascii_digit() {
            index += 1;
            continue;
        }
        while cursor < characters.len() && characters[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if characters.get(cursor) != Some(&'.') {
            index += 1;
            continue;
        }
        cursor += 1;
        let fraction = cursor;
        while cursor < characters.len() && characters[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor == fraction {
            index += 1;
            continue;
        }
        if characters.get(cursor) == Some(&'.') {
            let patch_start = cursor + 1;
            let mut patch = patch_start;
            while patch < characters.len() && characters[patch].is_ascii_digit() {
                patch += 1;
            }
            if patch > patch_start {
                cursor = patch;
            }
        }
        let before_ok = start == 0 || !is_word(characters[start - 1]);
        let after_ok = cursor == characters.len() || !is_word(characters[cursor]);
        if before_ok && after_ok {
            return true;
        }
        index = cursor.max(start + 1);
    }
    false
}

fn llms_line_error(line: usize, text: &str) -> String {
    format!("{LLMS_TXT}:{line}: {text} is not an llms.txt line")
}

fn check_llms_text(line: usize, text: &str) -> Result<(), String> {
    let generation = CACHE_GENERATION_NAMES
        .iter()
        .find(|name| text.contains(*name));
    if looks_like_version(text) || generation.is_some() {
        return Err(llms_line_error(line, text));
    }
    Ok(())
}

// The llmstxt.org shape: one H1, a blockquote summary, optional prose, then H2
// sections that hold only list items, the last of them `## Optional`.
fn parse_llms_txt(text: &str) -> Result<(), String> {
    let mut seen_h1 = false;
    let mut seen_blockquote = false;
    let mut in_sections = false;
    let mut last_heading = (1usize, "# devscout".to_string());
    let mut prose_started = false;
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        let line = raw.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        if !seen_h1 {
            if line != "# devscout" {
                return Err(llms_line_error(number, line));
            }
            seen_h1 = true;
            continue;
        }
        if let Some(heading) = line.strip_prefix("## ") {
            if !seen_blockquote {
                return Err(llms_line_error(number, line));
            }
            in_sections = true;
            last_heading = (number, heading.to_string());
            check_llms_text(number, heading)?;
            continue;
        }
        if line.starts_with('>') {
            if in_sections || prose_started {
                return Err(llms_line_error(number, line));
            }
            seen_blockquote = true;
            check_llms_text(number, line)?;
            continue;
        }
        if let Some(item) = line.strip_prefix("- ") {
            if !in_sections {
                return Err(llms_line_error(number, line));
            }
            let Some(rest) = item.strip_prefix('[') else {
                return Err(llms_line_error(number, line));
            };
            let Some(close) = rest.find(']') else {
                return Err(llms_line_error(number, line));
            };
            let name = &rest[..close];
            let Some(after) = rest[close + 1..].strip_prefix('(') else {
                return Err(llms_line_error(number, line));
            };
            let Some(end) = after.find(')') else {
                return Err(llms_line_error(number, line));
            };
            let target = &after[..end];
            let tail = after[end + 1..].trim();
            if name.is_empty() || target.is_empty() || (!tail.is_empty() && !tail.starts_with(':'))
            {
                return Err(llms_line_error(number, line));
            }
            check_llms_text(number, name)?;
            check_llms_text(number, &tail)?;
            continue;
        }
        if line.starts_with('#') {
            return Err(llms_line_error(number, line));
        }
        if in_sections {
            return Err(llms_line_error(number, line));
        }
        prose_started = true;
        check_llms_text(number, line)?;
    }
    if !seen_h1 || !seen_blockquote {
        return Err(llms_line_error(1, "# devscout"));
    }
    if last_heading.1 != "Optional" {
        return Err(llms_line_error(last_heading.0, "##"));
    }
    Ok(())
}

fn split_cells(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => match characters.next() {
                Some('|') => current.push('|'),
                Some(other) => {
                    current.push('\\');
                    current.push(other);
                }
                None => current.push('\\'),
            },
            '|' => {
                cells.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(character),
        }
    }
    cells.push(current.trim().to_string());
    cells
}

#[derive(Debug)]
struct GuideRow {
    line: usize,
    command: String,
    flags: String,
}

#[derive(Default)]
struct CliFlags {
    verbs: BTreeMap<String, BTreeSet<String>>,
    global: BTreeSet<String>,
}

fn parse_cli(text: &str) -> CliFlags {
    let mut flags = CliFlags::default();
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            section = heading.trim().to_string();
            continue;
        }
        if let Some(usage) = trimmed.strip_prefix("usage: devscout ") {
            let mut words = usage.split_whitespace();
            let Some(verb) = words.next() else {
                continue;
            };
            let entry = flags.verbs.entry(verb.to_string()).or_default();
            for word in words {
                for token in word.split('|') {
                    let token = token.trim_matches(|c| matches!(c, '[' | ']' | ','));
                    if is_flag_token(token) {
                        entry.insert(token.to_string());
                    }
                }
            }
            continue;
        }
        if section == "Global options" && trimmed.starts_with('|') {
            for span in code_spans(trimmed) {
                if let Some(token) = span.split_whitespace().next() {
                    if is_flag_token(token) {
                        flags.global.insert(token.to_string());
                    }
                }
            }
        }
    }
    flags
}

fn is_flag_token(token: &str) -> bool {
    let mut characters = token.chars();
    if characters.next() != Some('-') {
        return false;
    }
    let mut next = characters.next();
    if next == Some('-') {
        next = characters.next();
    }
    matches!(next, Some(character) if character.is_ascii_alphabetic())
}

fn guide_rows(text: &str) -> Result<Vec<GuideRow>, String> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(header) = lines.iter().position(|line| {
        let cells = split_cells(line);
        cells.len() == 3 && cells[0] == "Question" && cells[1] == "Command" && cells[2] == "Flags"
    }) else {
        return Err(format!(
            "{AGENT_GUIDE}: no table has the headers Question, Command and Flags"
        ));
    };
    let mut rows = Vec::new();
    for (offset, line) in lines[header + 1..].iter().enumerate() {
        let number = header + offset + 2;
        if !line.trim_start().starts_with('|') {
            break;
        }
        let cells = split_cells(line);
        if cells.iter().all(|cell| {
            cell.chars()
                .all(|character| matches!(character, '-' | ':' | ' '))
        }) {
            continue;
        }
        if cells.len() != 3 {
            return Err(format!(
                "{AGENT_GUIDE}:{number}: the row has {} cells, not 3",
                cells.len()
            ));
        }
        rows.push(GuideRow {
            line: number,
            command: cells[1].clone(),
            flags: cells[2].clone(),
        });
    }
    Ok(rows)
}

fn row_error(row: &GuideRow) -> String {
    format!(
        "{AGENT_GUIDE}:{}: the row `{}` names no allowed command or flag",
        row.line, row.command
    )
}

fn check_guide_table(text: &str, cli: &str) -> Result<(), String> {
    let rows = guide_rows(text)?;
    if rows.len() < 14 {
        return Err(format!(
            "{AGENT_GUIDE}: the question table has {} rows, fewer than 14",
            rows.len()
        ));
    }
    let allowed = parse_cli(cli);
    for row in &rows {
        let mut verbs = Vec::new();
        if row.command.trim().starts_with("Use text search") {
            continue;
        }
        let spans = code_spans(&row.command);
        if spans.is_empty() {
            return Err(row_error(row));
        }
        for span in &spans {
            let mut words = span.split_whitespace();
            if words.next() != Some("devscout") {
                return Err(row_error(row));
            }
            let Some(verb) = words.next() else {
                return Err(row_error(row));
            };
            if !allowed.verbs.contains_key(verb) {
                return Err(row_error(row));
            }
            verbs.push(verb.to_string());
        }
        for span in code_spans(&row.command)
            .into_iter()
            .chain(code_spans(&row.flags))
        {
            for token in span.split_whitespace() {
                if !is_flag_token(token) {
                    continue;
                }
                let global = allowed.global.contains(token);
                let per_verb = verbs.iter().any(|verb| {
                    allowed
                        .verbs
                        .get(verb)
                        .is_some_and(|flags| flags.contains(token))
                });
                if !global && !per_verb {
                    return Err(row_error(row));
                }
            }
        }
    }
    Ok(())
}

fn json_outcomes(text: &str) -> Vec<String> {
    let mut outcomes = Vec::new();
    let mut in_section = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            in_section = heading.trim() == "`outcome`";
            continue;
        }
        if !in_section || !trimmed.starts_with('|') {
            continue;
        }
        let cells = split_cells(trimmed);
        let Some(first) = cells.first() else {
            continue;
        };
        if !first.starts_with('`') {
            continue;
        }
        let spans = code_spans(first);
        if let Some(word) = spans.first() {
            if word.trim() == "outcome" {
                continue;
            }
            outcomes.push(word.trim().to_string());
        }
    }
    outcomes
}

fn tracked_headings(tracked: &BTreeSet<String>) -> BTreeMap<String, BTreeSet<String>> {
    tracked
        .iter()
        .filter(|path| path.ends_with(".md"))
        .map(|path| (path.clone(), heading_slugs(&read(path))))
        .collect()
}

#[test]
fn agent_docs_ac_1_llms_txt_has_the_llmstxt_shape() {
    crate::test_process::run_test(None, || {
        parse_llms_txt(&read(LLMS_TXT)).unwrap_or_else(|error| panic!("{error}"));
    })
}

#[test]
fn llms_parser_rejects_a_line_of_unknown_form() {
    crate::test_process::run_test(None, || {
        let sample = "# devscout\n\n> Summary.\n\nProse.\n\n## Start\n\n* [README](README.md)\n";
        let error = parse_llms_txt(sample).expect_err("the list marker must be a dash");
        assert!(error.contains("llms.txt:9"), "{error}");
        assert!(error.contains("is not an llms.txt line"), "{error}");
    })
}

#[test]
fn llms_parser_rejects_a_list_item_in_prose_position() {
    crate::test_process::run_test(None, || {
        let sample = "# devscout\n> Summary.\n- [README](README.md)\n";
        assert!(parse_llms_txt(sample).is_err());
    })
}

#[test]
fn llms_parser_rejects_a_missing_blockquote() {
    crate::test_process::run_test(None, || {
        let sample = "# devscout\n\nProse without a summary.\n";
        assert!(parse_llms_txt(sample).is_err());
    })
}

#[test]
fn llms_parser_rejects_a_last_section_that_is_not_optional() {
    crate::test_process::run_test(None, || {
        let sample = "# devscout\n> Summary.\n## Start\n- [README](README.md)\n";
        assert!(parse_llms_txt(sample).is_err());
    })
}

#[test]
fn llms_parser_rejects_a_version_string() {
    crate::test_process::run_test(None, || {
        let sample = "# devscout\n> Release 0.11 is current.\n";
        let error = parse_llms_txt(sample).expect_err("a version is not allowed");
        assert!(error.contains("llms.txt:2"), "{error}");
    })
}

#[test]
fn llms_parser_rejects_a_cache_generation_name() {
    crate::test_process::run_test(None, || {
        let sample = "# devscout\n> The index keeps fragments-v48.json.\n";
        assert!(parse_llms_txt(sample).is_err());
    })
}

#[test]
fn agent_docs_ac_2_links_resolve_at_the_same_commit() {
    crate::test_process::run_test(None, || {
        let tracked = tracked();
        let headings = tracked_headings(&tracked);
        let llms = read(LLMS_TXT);
        for link in inline_links(&llms) {
            let (file, _) = split_target(&link.target);
            if has_scheme(&link.target) || file.starts_with('/') {
                panic!(
                    "{LLMS_TXT}:{}: the link {} is not relative",
                    link.line, link.target
                );
            }
        }
        for source in [LLMS_TXT, AGENT_GUIDE, AGENTS_MD] {
            check_links(source, &read(source), &tracked, &headings)
                .unwrap_or_else(|error| panic!("{error}"));
        }
    })
}

#[test]
fn link_checker_rejects_an_absolute_link() {
    crate::test_process::run_test(None, || {
        let tracked: BTreeSet<String> = ["docs/a.md".to_string()].into_iter().collect();
        let headings = BTreeMap::new();
        let error = check_links("docs/x.md", "[a](/docs/a.md)", &tracked, &headings)
            .expect_err("an absolute link must fail");
        assert!(error.contains("/docs/a.md"), "{error}");
    })
}

#[test]
fn link_checker_rejects_a_target_no_tracked_file_names() {
    crate::test_process::run_test(None, || {
        let tracked: BTreeSet<String> = ["docs/a.md".to_string()].into_iter().collect();
        let headings = BTreeMap::new();
        let error = check_links("docs/x.md", "[a](b.md)", &tracked, &headings)
            .expect_err("a missing target must fail");
        assert!(error.contains("docs/b.md"), "{error}");
    })
}

#[test]
fn link_checker_rejects_an_anchor_no_heading_answers() {
    crate::test_process::run_test(None, || {
        let tracked: BTreeSet<String> = ["docs/a.md".to_string()].into_iter().collect();
        let headings: BTreeMap<String, BTreeSet<String>> = [(
            "docs/a.md".to_string(),
            ["present".to_string()].into_iter().collect(),
        )]
        .into_iter()
        .collect();
        let error = check_links("docs/x.md", "[a](a.md#absent)", &tracked, &headings)
            .expect_err("a missing anchor must fail");
        assert!(error.contains("absent"), "{error}");
    })
}

#[test]
fn agent_docs_ac_3_llms_txt_indexes_every_docs_page() {
    crate::test_process::run_test(None, || {
        let tracked = tracked();
        let llms = read(LLMS_TXT);
        let llms_targets: BTreeSet<String> = inline_links(&llms)
            .iter()
            .map(|link| normalize_relative(LLMS_TXT, split_target(&link.target).0))
            .collect();
        let mut missing = Vec::new();
        for link in inline_links(&read(DOCS_INDEX)) {
            let resolved = normalize_relative(DOCS_INDEX, split_target(&link.target).0);
            if resolved == LLMS_TXT {
                continue;
            }
            if tracked.contains(&resolved) && !llms_targets.contains(&resolved) {
                missing.push(resolved);
            }
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "{LLMS_TXT} does not link these pages linked by {DOCS_INDEX}: {}",
            missing.join(", ")
        );
        for required in [
            README,
            DOCS_INDEX,
            "CONTRIBUTING.md",
            "ARCHITECTURE.md",
            AGENTS_MD,
        ] {
            assert!(
                llms_targets.contains(required),
                "{LLMS_TXT} does not link {required}"
            );
        }
        for required in [AGENT_GUIDE, LLMS_TXT] {
            assert!(
                inline_links(&read(DOCS_INDEX))
                    .iter()
                    .any(
                        |link| normalize_relative(DOCS_INDEX, split_target(&link.target).0)
                            == required
                    ),
                "{DOCS_INDEX} does not link {required}"
            );
        }
        assert!(
            inline_links(&read(README))
                .iter()
                .any(
                    |link| normalize_relative(README, split_target(&link.target).0) == AGENT_GUIDE
                ),
            "{README} does not link {AGENT_GUIDE}"
        );
    })
}

fn sample_table(rows: &[(&str, &str, &str)]) -> String {
    let mut text = String::from("| Question | Command | Flags |\n| --- | --- | --- |\n");
    for (question, command, flags) in rows {
        text.push_str(&format!("| {question} | {command} | {flags} |\n"));
    }
    text
}

fn good_rows(count: usize) -> Vec<(&'static str, &'static str, &'static str)> {
    vec![("Where is a symbol?", "`devscout read <symbol>`", "`--json`",); count]
}

#[test]
fn guide_table_rejects_a_command_cell_of_another_form() {
    crate::test_process::run_test(None, || {
        let mut rows = good_rows(13);
        rows.push(("Where?", "look it up", "none"));
        let cli = read(CLI_REFERENCE);
        let error = check_guide_table(&sample_table(&rows), &cli)
            .expect_err("a plain command cell must fail");
        assert!(error.contains("agent-guide.md:16"), "{error}");
    })
}

#[test]
fn guide_table_rejects_a_flag_the_verb_does_not_declare() {
    crate::test_process::run_test(None, || {
        let mut rows = good_rows(13);
        rows.push(("Which files match?", "`devscout find <query>`", "`--json`"));
        let cli = read(CLI_REFERENCE);
        let error =
            check_guide_table(&sample_table(&rows), &cli).expect_err("find does not take --json");
        assert!(error.contains("agent-guide.md:16"), "{error}");
    })
}

#[test]
fn guide_table_rejects_fewer_than_fourteen_rows() {
    crate::test_process::run_test(None, || {
        let rows = good_rows(2);
        let cli = read(CLI_REFERENCE);
        let error =
            check_guide_table(&sample_table(&rows), &cli).expect_err("two rows are not enough");
        assert!(error.contains("fewer than 14"), "{error}");
    })
}

#[test]
fn guide_table_accepts_a_well_formed_table() {
    crate::test_process::run_test(None, || {
        let rows = good_rows(14);
        let cli = read(CLI_REFERENCE);
        check_guide_table(&sample_table(&rows), &cli).unwrap_or_else(|error| panic!("{error}"));
    })
}

#[test]
fn agent_docs_ac_4_question_table_rows_are_well_formed() {
    crate::test_process::run_test(None, || {
        check_guide_table(&read(AGENT_GUIDE), &read(CLI_REFERENCE))
            .unwrap_or_else(|error| panic!("{error}"));
    })
}

#[test]
fn agent_docs_ac_5_guide_names_every_outcome() {
    crate::test_process::run_test(None, || {
        let guide = read(AGENT_GUIDE);
        let outcomes = json_outcomes(&read(JSON_OUTPUT));
        assert!(!outcomes.is_empty(), "no outcome word was read");
        let missing: Vec<&String> = outcomes
            .iter()
            .filter(|outcome| !guide.contains(&format!("`{outcome}`")))
            .collect();
        assert!(
            missing.is_empty(),
            "{AGENT_GUIDE} does not name these outcomes: {missing:?}"
        );
    })
}

#[test]
fn agent_docs_ac_6_guide_names_drop_flags_and_text_search() {
    crate::test_process::run_test(None, || {
        let guide = read(AGENT_GUIDE);
        for needle in [
            "--no-guess",
            "--no-bus",
            "--no-dispatch",
            "fallback-advised",
            "ext",
            "guess",
            "bus-hop",
            "implements",
            "overrides",
        ] {
            assert!(
                guide.contains(&format!("`{needle}`")),
                "{AGENT_GUIDE} does not name `{needle}`"
            );
        }
        assert!(
            inline_links(&guide)
                .iter()
                .any(|link| link.target.starts_with("reference/support-matrix.md")),
            "{AGENT_GUIDE} does not link the support matrix"
        );
    })
}

fn routing_unreadable(source: &str, error: impl std::fmt::Display) -> String {
    format!("routing-docs-unreadable: {source}: {error}")
}

fn routing_inventory() -> Result<Vec<u8>, String> {
    let output = test_process::git_command()
        .arg("-C")
        .arg(root())
        .args(["ls-files", "-z"])
        .output()
        .map_err(|error| routing_unreadable("git ls-files", error))?;
    if !output.status.success() {
        return Err(routing_unreadable(
            "git ls-files",
            format!(
                "exit {:?}: {}",
                output.status.code(),
                String::from_utf8_lossy(&output.stderr)
            ),
        ));
    }
    Ok(output.stdout)
}

fn routing_corpus(
    inventory: Result<Vec<u8>, String>,
    mut read_bytes: impl FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<BTreeMap<String, String>, String> {
    let bytes = inventory.map_err(|error| routing_unreadable("git ls-files", error))?;
    let listing = std::str::from_utf8(&bytes)
        .map_err(|error| routing_unreadable("git ls-files paths", error))?;
    let listing = listing
        .strip_suffix('\0')
        .ok_or_else(|| routing_unreadable("git ls-files paths", "missing NUL terminator"))?;
    let mut paths = BTreeSet::new();
    for path in listing.split('\0') {
        if path.split('/').any(|part| matches!(part, "" | "." | "..")) || !paths.insert(path) {
            return Err(routing_unreadable(
                "git ls-files paths",
                format!("invalid path {path:?}"),
            ));
        }
    }
    for required in [README, LLMS_TXT, AGENT_GUIDE] {
        if !paths.contains(required) {
            return Err(routing_unreadable(required, "required page is not tracked"));
        }
    }
    paths
        .into_iter()
        .filter(|path| matches!(*path, README | LLMS_TXT) || path.starts_with("docs/"))
        .map(|path| {
            let bytes = read_bytes(path).map_err(|error| routing_unreadable(path, error))?;
            let text = String::from_utf8(bytes).map_err(|error| routing_unreadable(path, error))?;
            Ok((path.to_string(), text))
        })
        .collect()
}

fn repository_routing_corpus() -> BTreeMap<String, String> {
    routing_corpus(routing_inventory(), |path| {
        std::fs::read(root().join(path)).map_err(|error| error.to_string())
    })
    .unwrap_or_else(|error| panic!("{error}"))
}

fn routing_tag_end(text: &str, start: usize) -> Option<usize> {
    let suffix = text.get(start + 1..)?;
    let name = suffix.strip_prefix('/').unwrap_or(suffix);
    if !name.starts_with(|character: char| character.is_ascii_alphabetic()) {
        return None;
    }
    let end = suffix.find('>')?;
    if suffix[..end].contains("\n\n") || suffix[..end].contains("\r\n\r\n") {
        return None;
    }
    Some(start + 1 + end)
}

fn routing_words(text: &str) -> Vec<String> {
    let mut visible = String::new();
    let mut tag_end = None;
    for (offset, character) in text.char_indices() {
        if character == '<' {
            tag_end = routing_tag_end(text, offset);
        }
        if tag_end.is_some_and(|end| offset <= end) {
            continue;
        }
        match character {
            '`' | '*' | '_' => {}
            _ => visible.push(character.to_ascii_lowercase()),
        }
    }
    visible
        .replace("&nbsp;", " ")
        .split(|character: char| !character.is_alphanumeric() && character != '\'')
        .filter(|word| !word.is_empty())
        .map(|word| word.replace('\'', ""))
        .collect()
}

fn routing_has(words: &[String], phrase: &[&str]) -> bool {
    words.windows(phrase.len()).any(|window| window == phrase)
}

fn routing_empty(words: &[String]) -> bool {
    words
        .iter()
        .any(|word| matches!(word.as_str(), "empty" | "nothing"))
        || routing_has(words, &["zero", "hit"])
        || routing_has(words, &["zero", "hits"])
        || words.windows(2).any(|pair| {
            pair[0] == "no"
                && matches!(
                    pair[1].as_str(),
                    "answer" | "answers" | "result" | "results" | "hits" | "matches"
                )
        })
}

fn routing_repeated(words: &[String]) -> bool {
    words.iter().any(|word| {
        matches!(
            word.as_str(),
            "retry"
                | "retries"
                | "retried"
                | "again"
                | "second"
                | "third"
                | "fourth"
                | "fifth"
                | "sixth"
                | "seventh"
                | "eighth"
                | "ninth"
                | "tenth"
                | "2nd"
                | "two"
                | "three"
                | "four"
                | "five"
                | "six"
                | "seven"
                | "eight"
                | "nine"
                | "ten"
                | "2"
                | "twice"
                | "still"
                | "too"
        ) || word.starts_with(|character: char| character.is_ascii_digit())
    })
}

fn routing_actions(words: &[String], table: bool) -> bool {
    words.iter().enumerate().any(|(index, word)| {
        let search = matches!(word.as_str(), "rg" | "grep" | "ripgrep")
            || (word == "text" && words.get(index + 1).is_some_and(|next| next == "search"));
        if !search {
            return false;
        }
        let before = &words[index.saturating_sub(6)..index];
        let prohibited = before
            .iter()
            .any(|word| matches!(word.as_str(), "not" | "never" | "dont" | "cannot"))
            || routing_has(words, &["does", "not", "justify"])
            || routing_has(words, &["no", "reason", "to"]);
        !prohibited
            && (table
                || before.iter().any(|word| {
                    matches!(
                        word.as_str(),
                        "use"
                            | "run"
                            | "try"
                            | "switch"
                            | "fallback"
                            | "back"
                            | "choose"
                            | "prefer"
                            | "resort"
                            | "turn"
                            | "go"
                            | "move"
                            | "then"
                    )
                })
                || routing_has(words, &["search", "with"])
                || routing_has(&words[index..], &["is", "the", "next", "step"]))
    })
}

fn check_routing_doc(source: &str, text: &str) -> Result<(), String> {
    let mut previous = Vec::new();
    let mut start = 0;
    let mut tag_end = None;
    for (end, character) in text
        .char_indices()
        .chain(std::iter::once((text.len(), '.')))
    {
        if character == '<' {
            tag_end = routing_tag_end(text, end);
        }
        let next_line = text
            .get(end + 1..)
            .unwrap_or("")
            .trim_start_matches([' ', '\t', '\r']);
        let block_boundary = character == '\n'
            && (next_line.starts_with(['\n', '|'])
                || ["- ", "* ", "+ "]
                    .iter()
                    .any(|prefix| next_line.starts_with(prefix)));
        let entity = character == ';'
            && text[start..end].rsplit_once('&').is_some_and(|(_, name)| {
                !name.is_empty()
                    && name
                        .chars()
                        .all(|character| character.is_ascii_alphanumeric() || character == '#')
            });
        if tag_end.is_some_and(|tag_end| end <= tag_end)
            || entity
            || (!block_boundary && !matches!(character, '.' | '!' | '?' | ';'))
        {
            continue;
        }
        let sentence = &text[start..end];
        for clause in sentence
            .split(" but ")
            .flat_map(|part| part.split(" however "))
        {
            let words = routing_words(clause);
            let own_trigger = routing_empty(&words) && routing_repeated(&words);
            let linked_trigger = routing_empty(&words) && routing_repeated(&previous)
                || (routing_empty(&previous)
                    && routing_repeated(&previous)
                    && words
                        .first()
                        .is_some_and(|word| matches!(word.as_str(), "then" | "if"))
                    && !routing_has(&words, &["fallback", "advised"]));
            if (own_trigger || linked_trigger) && routing_actions(&words, clause.contains('|')) {
                let offset = start + sentence.find(clause).unwrap() + clause.len()
                    - clause.trim_start().len();
                let line = text[..offset].bytes().filter(|byte| *byte == b'\n').count() + 1;
                return Err(format!(
                    "{source}:{line}: retry-count text-search rule: {}",
                    clause.trim()
                ));
            }
            previous = words;
        }
        if block_boundary {
            previous.clear();
        }
        start = end + character.len_utf8();
    }
    Ok(())
}

fn check_routing_corpus(corpus: &BTreeMap<String, String>) -> Result<(), String> {
    for (source, text) in corpus {
        check_routing_doc(source, text)?;
    }
    Ok(())
}

#[test]
fn zero_hit_routing_ac_1_corpus_routes_by_outcome_and_guide_preserves_zero_hit() {
    let corpus = repository_routing_corpus();
    check_routing_corpus(&corpus).unwrap_or_else(|error| panic!("{error}"));
    let words = routing_words(&corpus[AGENT_GUIDE]);
    for phrase in [
        "resolved zero hit remains an answer before and after a retry",
        "you may retry once with a qualified spelling",
        "route the retry by its outcome",
    ] {
        assert!(
            routing_has(&words, &phrase.split_whitespace().collect::<Vec<_>>()),
            "{AGENT_GUIDE}: missing {phrase}"
        );
    }
}

#[test]
fn zero_hit_routing_ac_2_injection_in_each_tracked_corpus_path_is_rejected() {
    let corpus = repository_routing_corpus();
    let inventory = routing_inventory().unwrap();
    let expected: BTreeSet<_> = inventory
        .split(|byte| *byte == 0)
        .filter(|path| {
            *path == README.as_bytes() || *path == LLMS_TXT.as_bytes() || path.starts_with(b"docs/")
        })
        .map(|path| String::from_utf8(path.to_vec()).unwrap())
        .collect();
    assert_eq!(corpus.keys().cloned().collect::<BTreeSet<_>>(), expected);
    for path in corpus.keys() {
        let injected = BTreeMap::from([(
            path.clone(),
            format!(
                "{}\n\nIf two answers are empty, use text search.",
                corpus[path]
            ),
        )]);
        let error = check_routing_corpus(&injected).expect_err(path);
        assert!(error.starts_with(&format!("{path}:")), "{error}");
    }
}

#[test]
fn zero_hit_routing_ac_2_nested_unlinked_and_non_markdown_sources_are_checked() {
    let inventory = b"README.md\0llms.txt\0docs/agent-guide.md\0docs/unlinked/deep/page.html\0docs/sample/routing.ts\0outside.md\0";
    let corpus = routing_corpus(Ok(inventory.to_vec()), |path| {
        Ok(if path.ends_with(".html") || path.ends_with(".ts") {
            b"If the second attempt is empty, use grep.".to_vec()
        } else {
            Vec::new()
        })
    })
    .unwrap();
    assert_eq!(corpus.len(), 5);
    for path in ["docs/unlinked/deep/page.html", "docs/sample/routing.ts"] {
        assert!(check_routing_doc(path, &corpus[path])
            .unwrap_err()
            .starts_with(path));
    }
}

#[test]
fn zero_hit_routing_ac_3_rejects_count_based_rules_despite_formatting_or_reassurance() {
    let rules = [
        "If a bare name returns no answer, retry once with a qualified spelling: `Type.Member` or `Namespace.Type.Member`. If that retry is empty too, use text search.",
        "If the second attempt has no results, run rg.",
        "After two empty answers, use grep.",
        "When the retry is empty, switch to text search.",
        "Retry with a qualified spelling. If it returns no matches, use rg.",
        "Two answers are empty. Then use grep.",
        "After **two** empty\nanswers, use `text` **search**.",
        "- If the retry\n  is empty, run **rg**.",
        "| two empty answers | grep |",
        "<p>If the <em>second</em> attempt is empty, use <code>grep</code>.</p>",
        "const guidance = 'If the retry is empty, use rg.';",
        "A resolved zero-hit is an answer. If the retry is empty too, use text search.",
        "Never use text search for zero-hit, but after two empty answers use rg.",
        "After two empty answers, text search is the next step.",
        "After two empty answers, use text&nbsp;search.",
        "After three empty answers, use rg.",
        "After two zero-hits, use grep.",
        "After the 4th empty result, use grep.",
        "Two empty answers mean you should use text search.",
        "The sample compares x < 2\n\nIf the retry is empty, use rg.",
    ];
    for rule in rules {
        let error = check_routing_doc("docs/example.md", rule).expect_err(rule);
        assert!(error.starts_with("docs/example.md:"), "{error}");
    }
}

#[test]
fn zero_hit_routing_ac_3_accepts_outcomes_prohibitions_and_non_routing_mentions() {
    for text in [
        "If the outcome is fallback-advised, use text search.",
        "Use rg for a distinctive string, an unindexed file or an unsupported capability.",
        "A resolved zero-hit remains an answer before and after a retry.",
        "Retry once with a qualified spelling. If its outcome is fallback-advised, use text search.",
        "If two answers are empty, do not use text search.",
        "Never use rg because two answers were empty.",
        "Two empty answers do not justify text search.",
        "Two empty answers are no reason to use grep.",
        "Empty results and retries are recorded in the log.",
        "The retry policy test uses two empty arrays.",
        "Two empty answers were logged while testing rg.",
        "Use text search for distinctive text. A retry can be empty.",
        "If a retry is empty, do not use rg. Use text search for an unindexed file.",
        "Two empty answers were recorded\n\nUse rg for a distinctive string",
        "| two empty answers | do not use rg |\n| unindexed file | use text search |",
        "- Two empty answers were recorded\n- Use rg for an unindexed file",
    ] {
        check_routing_doc("docs/example.md", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

#[test]
fn zero_hit_routing_ac_3_diagnostic_locates_the_rule_after_blank_lines() {
    let error =
        check_routing_doc("docs/example.md", "\n\nIf the retry is empty, use rg.").unwrap_err();
    assert!(error.starts_with("docs/example.md:3:"), "{error}");
}

#[test]
fn zero_hit_routing_ac_4_unreadable_or_malformed_inventory_refuses() {
    for inventory in [
        Err("cannot execute git".to_string()),
        Err("git exited 128".to_string()),
        Ok(Vec::new()),
        Ok(b"README.md\0llms.txt\0docs/agent-guide.md".to_vec()),
        Ok(b"README.md\0llms.txt\0docs/agent-guide.md\0\xff\0".to_vec()),
        Ok(b"README.md\0llms.txt\0docs/../outside.md\0".to_vec()),
        Ok(b"README.md\0llms.txt\0/docs/absolute.md\0".to_vec()),
        Ok(b"README.md\0llms.txt\0docs//bad.md\0".to_vec()),
        Ok(b"README.md\0llms.txt\0README.md\0".to_vec()),
        Ok(b"llms.txt\0docs/agent-guide.md\0".to_vec()),
        Ok(b"README.md\0docs/agent-guide.md\0".to_vec()),
        Ok(b"README.md\0llms.txt\0".to_vec()),
    ] {
        let error = routing_corpus(inventory, |_| {
            panic!("must validate inventory before reading")
        })
        .unwrap_err();
        assert!(error.starts_with("routing-docs-unreadable:"), "{error}");
        assert!(
            error.contains("git ls-files") || error.contains("required page"),
            "{error}"
        );
    }
}

#[test]
fn zero_hit_routing_ac_4_each_unreadable_or_non_utf8_page_refuses() {
    let paths = [
        README,
        LLMS_TXT,
        AGENT_GUIDE,
        "docs/unlinked/deep/page.html",
    ];
    let inventory = paths
        .iter()
        .map(|path| format!("{path}\0"))
        .collect::<String>()
        .into_bytes();
    for failed in paths {
        for non_utf8 in [false, true] {
            let error = routing_corpus(Ok(inventory.clone()), |path| {
                if path != failed {
                    return Ok(Vec::new());
                }
                if non_utf8 {
                    Ok(vec![0xff])
                } else {
                    Err("permission denied".to_string())
                }
            })
            .unwrap_err();
            assert!(
                error.starts_with(&format!("routing-docs-unreadable: {failed}:")),
                "{error}"
            );
        }
    }
}

#[test]
fn agent_docs_ac_7_agents_md_replaces_claude_md() {
    crate::test_process::run_test(None, || {
        let tracked = tracked();
        assert!(!tracked.contains("CLAUDE.md"), "CLAUDE.md is still tracked");
        for path in tracked.iter().filter(|path| path.ends_with(".md")) {
            for link in inline_links(&read(path)) {
                let (file, _) = split_target(&link.target);
                if Path::new(file)
                    .file_name()
                    .is_some_and(|name| name == "CLAUDE.md")
                {
                    panic!("{path}:{} links CLAUDE.md", link.line);
                }
            }
        }
        let agents = read(AGENTS_MD);
        assert!(
            agents.contains(CARRIED_COMMENT_RULES),
            "{AGENTS_MD} changed the carried comment rules"
        );
        assert!(
            agents.contains("python3 tools/check-comment-hygiene.py")
                && agents.contains("sh tools/preflight.sh --base"),
            "{AGENTS_MD} must name the authoritative policy entry points"
        );
        for span in code_spans(&agents) {
            let trimmed = span.trim();
            let checked = [".claude/", "docs/", "fixtures/", "src/", "tests/", "tools/"]
                .iter()
                .any(|prefix| trimmed.starts_with(prefix));
            if !checked {
                continue;
            }
            let token = trimmed.split_whitespace().next().unwrap_or(trimmed);
            assert!(
                is_tracked_path(&tracked, token),
                "{AGENTS_MD} names `{token}`, which is no tracked file or directory"
            );
        }
    })
}

#[test]
fn heuristic_filter_docs_ac_1_readme_states_each_limit_and_keeps_guide_link() {
    heuristic_filters::check_readme(&read(README), &read(CLI_REFERENCE)).unwrap();
}

#[test]
fn heuristic_filter_docs_ac_2_tracked_corpus_agrees_with_reference() {
    heuristic_filters::check_corpus(&heuristic_filters::documents().unwrap()).unwrap();
}

#[test]
fn heuristic_filter_docs_ac_3_positive_wrapping_tables_and_notes() {
    heuristic_filters::positive_cases();
}

#[test]
fn heuristic_filter_docs_ac_3_rejects_wrong_effects_and_unclassified_passages() {
    heuristic_filters::negative_cases();
}

#[test]
fn heuristic_filter_docs_ac_3_refuses_malformed_or_unreadable_inputs() {
    heuristic_filters::unreadable_cases();
}
