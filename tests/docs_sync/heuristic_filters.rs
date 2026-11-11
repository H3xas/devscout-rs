use super::{code_spans, inline_links, split_cells, CLI_REFERENCE, README};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const FLAGS: [&str; 3] = ["--no-guess", "--no-dispatch", "--no-bus"];
const AUDIT: &str = include_str!("heuristic_filter_passages.json");
const MATRIX: &str = "docs/reference/support-matrix.json";
const GENERATED_MATRIX: &str = "docs/reference/support-matrix.md";
const README_BULLET: &str = "- **Heuristic rows are labelled.**";

type Documents = BTreeMap<String, String>;

fn refusal(context: &str, detail: impl std::fmt::Display) -> String {
    let location = if context.contains(':') {
        context.to_string()
    } else {
        format!("{context}:1")
    };
    format!("unreadable heuristic flag documentation: {location}: {detail}")
}

fn normalized(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn has_flag(text: &str) -> bool {
    FLAGS.iter().any(|flag| text.contains(flag))
}

#[derive(Debug)]
struct Passage {
    location: String,
    text: String,
    source: String,
}

fn passages(path: &str, text: &str) -> Result<Vec<Passage>, String> {
    if path.ends_with(".json") {
        let value: serde_json::Value = serde_json::from_str(text)
            .map_err(|error| refusal(&format!("{path}:{}", error.line()), error))?;
        let mut found = Vec::new();
        json_passages(path, "$", &value, &mut found);
        return Ok(found);
    }
    let mut found = Vec::new();
    let mut pending = String::new();
    let mut start = 1;
    let mut fence: Option<(char, usize)> = None;
    let flush = |pending: &mut String, start: usize, found: &mut Vec<Passage>| {
        if has_flag(pending) {
            found.push(Passage {
                location: format!("{path}:{start}"),
                text: normalized(pending),
                source: pending.clone(),
            });
        }
        pending.clear();
    };
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        let marker = trimmed.chars().next().filter(|c| matches!(c, '`' | '~'));
        let width = marker.map_or(0, |c| trimmed.chars().take_while(|x| *x == c).count());
        if width >= 3 {
            if let Some((character, length)) = fence {
                pending.push_str(line);
                pending.push('\n');
                if marker == Some(character) && width >= length {
                    fence = None;
                    flush(&mut pending, start, &mut found);
                }
            } else {
                flush(&mut pending, start, &mut found);
                start = index + 1;
                pending.push_str(line);
                pending.push('\n');
                fence = Some((marker.unwrap(), width));
            }
            continue;
        }
        if fence.is_some() {
            pending.push_str(line);
            pending.push('\n');
            continue;
        }
        if trimmed.is_empty() {
            flush(&mut pending, start, &mut found);
            continue;
        }
        let single = trimmed.starts_with('|') || trimmed.starts_with('#');
        if single || trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            flush(&mut pending, start, &mut found);
        }
        if pending.is_empty() {
            start = index + 1;
        }
        pending.push_str(line);
        pending.push('\n');
        if single {
            flush(&mut pending, start, &mut found);
        }
    }
    if fence.is_some() {
        return Err(refusal(&format!("{path}:{start}"), "unclosed code fence"));
    }
    flush(&mut pending, start, &mut found);
    Ok(found)
}

fn json_passages(path: &str, field: &str, value: &serde_json::Value, found: &mut Vec<Passage>) {
    match value {
        serde_json::Value::String(text) if has_flag(text) => found.push(Passage {
            location: format!("{path}:{field}"),
            text: normalized(text),
            source: text.clone(),
        }),
        serde_json::Value::Array(values) => {
            for (index, value) in values.iter().enumerate() {
                json_passages(path, &format!("{field}[{index}]"), value, found);
            }
        }
        serde_json::Value::Object(values) => {
            for (key, value) in values {
                json_passages(path, &format!("{field}.{key}"), value, found);
            }
        }
        _ => {}
    }
}

#[derive(Debug)]
struct Effects {
    tokens: BTreeMap<String, String>,
    reference_locations: BTreeSet<String>,
}

fn effects(cli: &str) -> Result<Effects, String> {
    let mut in_query = false;
    let mut sections = 0;
    let mut table = false;
    let mut rows = BTreeMap::new();
    for (index, line) in cli.lines().enumerate() {
        let line = normalized(line);
        if line.starts_with("### ") || line.starts_with("## ") {
            in_query = line == "### refs, read, impact and tests";
            if in_query {
                sections += 1;
            }
            table = false;
        }
        if !in_query {
            continue;
        }
        if line == "| Flag | Verbs | Effect |" {
            if table {
                return Err(refusal(CLI_REFERENCE, "duplicate query flag table"));
            }
            table = true;
        }
        if !table || !line.starts_with('|') {
            continue;
        }
        let cells = split_cells(&line);
        let Some(flag) = cells.first().map(|s| s.trim_matches('`')) else {
            continue;
        };
        if FLAGS.contains(&flag)
            && (cells.len() != 3
                || cells[1] != "all four"
                || rows
                    .insert(flag.to_string(), (index + 1, cells[2].clone()))
                    .is_some())
        {
            return Err(refusal(
                &format!("{CLI_REFERENCE}:{}", index + 1),
                "invalid or duplicate effect row",
            ));
        }
    }
    if sections != 1 || rows.len() != FLAGS.len() {
        return Err(refusal(CLI_REFERENCE, "missing or duplicate query effects"));
    }
    let mut tokens = BTreeMap::new();
    for (flag, keys, grammar) in [
        (FLAGS[0], vec!["guess", "ext"], "Drop the `{guess}` tier, keeping `{ext}`"),
        (FLAGS[1], vec!["implements", "overrides"], "Drop the `{implements}` and `{overrides}` edges that dependency-injection registrations record"),
        (FLAGS[2], vec!["bus"], "Skip `{bus}` edges and restore the traversal and hub classification these verbs had before them"),
    ] {
        let (line, effect) = &rows[flag];
        let values = code_spans(effect);
        if values.len() != keys.len() || values.iter().any(|s| s.is_empty() || s.contains(['{', '}'])) {
            return Err(refusal(&format!("{CLI_REFERENCE}:{line}"), "malformed effect"));
        }
        for (key, value) in keys.into_iter().zip(values) {
            tokens.insert(key.to_string(), value);
        }
        if render(grammar, &tokens)? != *effect {
            return Err(refusal(&format!("{CLI_REFERENCE}:{line}"), "unrecognized effect grammar"));
        }
    }
    for (key, flag) in ["guess_flag", "dispatch_flag", "bus_flag"]
        .into_iter()
        .zip(FLAGS)
    {
        tokens.insert(key.to_string(), flag.to_string());
    }
    let reference_locations = rows
        .values()
        .map(|(line, _)| format!("{CLI_REFERENCE}:{line}"))
        .collect();
    Ok(Effects {
        tokens,
        reference_locations,
    })
}

fn render(template: &str, tokens: &BTreeMap<String, String>) -> Result<String, String> {
    let mut result = template.to_string();
    for (key, value) in tokens {
        result = result.replace(&format!("{{{key}}}"), value);
    }
    if result.contains(['{', '}']) {
        return Err(refusal("passage audit", "unknown template field"));
    }
    Ok(result)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AuditedPassage {
    path: String,
    kind: PassageKind,
    template: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum PassageKind {
    Description,
    Usage,
    Measurement,
}

pub(super) fn documents() -> Result<Documents, String> {
    let mut documents = Documents::new();
    for path in super::tracked() {
        if path == README || path == "llms.txt" || path.starts_with("docs/") {
            let text = decode_document(&path, std::fs::read(super::root().join(&path)))?;
            documents.insert(path, text);
        }
    }
    Ok(documents)
}

fn decode_document(path: &str, bytes: std::io::Result<Vec<u8>>) -> Result<String, String> {
    let bytes = bytes.map_err(|error| refusal(path, error))?;
    String::from_utf8(bytes).map_err(|error| refusal(path, error))
}

fn document<'a>(documents: &'a Documents, path: &str) -> Result<&'a str, String> {
    documents
        .get(path)
        .map(String::as_str)
        .ok_or_else(|| refusal(path, "missing document"))
}

pub(super) fn check_readme(readme: &str, cli: &str) -> Result<(), String> {
    let effects = effects(cli)?;
    let bullets = passages(README, readme)?;
    let bullet = bullets
        .iter()
        .filter(|p| p.text.starts_with(README_BULLET))
        .collect::<Vec<_>>();
    if bullet.len() != 1 {
        return Err(refusal(
            README,
            "missing or duplicate heuristic routing bullet",
        ));
    }
    let expected = render(README_TEMPLATE, &effects.tokens)?;
    if bullet[0].text != normalized(&expected) {
        return Err(refusal(
            &bullet[0].location,
            format!(
                "routing bullet disagrees with query effects: {}",
                bullet[0].text
            ),
        ));
    }
    if !inline_links(&bullet[0].text)
        .iter()
        .any(|link| link.target == "docs/agent-guide.md")
    {
        return Err(refusal(
            &bullet[0].location,
            "missing relative agent-guide link",
        ));
    }
    Ok(())
}

const README_TEMPLATE: &str = "- **Heuristic rows are labelled.** A heuristic `uses-member` row carries a `tier`: `{ext}` or `{guess}`. Message-bus rows are possible routes (`{bus}`), not verified ones. `{guess_flag}` drops `{guess}` while keeping `{ext}`; `{dispatch_flag}` drops DI-recorded `{implements}`/`{overrides}` edges; `{bus_flag}` skips `{bus}` edges. No flag drops `{ext}`. The [agent guide](docs/agent-guide.md) maps each question to a command.";

pub(super) fn check_corpus(documents: &Documents) -> Result<(), String> {
    let effects = effects(document(documents, CLI_REFERENCE)?)?;
    check_readme(
        document(documents, README)?,
        document(documents, CLI_REFERENCE)?,
    )?;
    document(documents, "llms.txt")?;
    document(documents, MATRIX)?;
    document(documents, GENERATED_MATRIX)?;
    let audit: Vec<AuditedPassage> =
        serde_json::from_str(AUDIT).map_err(|error| refusal("passage audit", error))?;
    let mut used = vec![false; audit.len()];
    for (path, text) in documents {
        for passage in passages(path, text)? {
            if path == CLI_REFERENCE && effects.reference_locations.contains(&passage.location) {
                continue;
            }
            let mut matches = Vec::new();
            for (index, entry) in audit
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.path == *path)
            {
                let expected = match entry.kind {
                    PassageKind::Description => render(&entry.template, &effects.tokens)?,
                    PassageKind::Usage | PassageKind::Measurement => entry.template.clone(),
                };
                if passage.text == normalized(&expected) {
                    matches.push(index);
                }
            }
            if matches.len() != 1 {
                return Err(refusal(
                    &passage.location,
                    format!(
                        "mismatch or unclassified flag-bearing passage: {}",
                        passage.text
                    ),
                ));
            }
            used[matches[0]] = true;
        }
    }
    for (entry, used) in audit.iter().zip(used) {
        if !used {
            return Err(refusal(
                &entry.path,
                format!("audited passage disappeared: {}", entry.template),
            ));
        }
    }
    Ok(())
}

pub(super) fn positive_cases() {
    let original = documents().unwrap();
    check_corpus(&original).unwrap();
    let mut wrapped = original.clone();
    for (path, text) in &mut wrapped {
        if path.ends_with(".md") {
            *text = text
                .lines()
                .map(|line| {
                    if line.starts_with('|')
                        || line.starts_with('#')
                        || line.starts_with("```")
                        || line.starts_with("~~~")
                    {
                        line.to_string()
                    } else {
                        line.replace(" while ", " while\n  ")
                            .replace(" drops ", " drops\n  ")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
    }
    check_corpus(&wrapped).unwrap();
    let json: serde_json::Value =
        serde_json::from_str(document(&original, MATRIX).unwrap()).unwrap();
    wrapped.insert(MATRIX.to_string(), serde_json::to_string(&json).unwrap());
    check_corpus(&wrapped).unwrap();
}

fn rejected(documents: &Documents, path: &str) {
    let error =
        check_corpus(documents).expect_err("a changed effect or unclassified passage must fail");
    assert!(
        error.starts_with("unreadable heuristic flag documentation"),
        "{error}"
    );
    assert!(error.contains(path), "{error}");
}

pub(super) fn negative_cases() {
    let original = documents().unwrap();
    for (path, before, after) in [
        (README, "`--no-guess` drops `guess` while keeping `ext`; `--no-dispatch` drops DI-recorded `implements`/`overrides` edges; `--no-bus` skips `bus-hop` edges. No flag drops `ext`.", "`--no-guess`, `--no-dispatch` and `--no-bus` remove them."),
        (MATRIX, "Precise edges, plus heuristic ext and guess edges; `--no-guess` drops only guess and keeps ext.", "Precise edges, plus heuristic ext and guess edges that `--no-guess` removes."),
        (GENERATED_MATRIX, "`--no-guess` drops only guess and keeps ext", "`--no-guess` removes ext and guess"),
        ("docs/agent-guide.md", "`--no-guess` drops the `guess` tier", "`--no-bus` drops the `guess` tier"),
        ("docs/agent-guide.md", "does not remove it", "removes it"),
    ] {
        let mut changed = original.clone();
        let text = changed.get_mut(path).unwrap();
        let passage = passages(path, text)
            .unwrap()
            .into_iter()
            .find(|passage| passage.text.contains(before))
            .unwrap_or_else(|| panic!("missing mutation target: {path}: {before}"));
        let replacement = passage.text.replacen(before, after, 1);
        assert!(text.contains(&passage.source));
        let ending = if path.ends_with(".json") { "" } else { "\n" };
        *text = text.replacen(&passage.source, &format!("{replacement}{ending}"), 1);
        rejected(&changed, path);
        if path == MATRIX {
            assert!(check_corpus(&changed).unwrap_err().contains(":$.groups"));
        }
    }
    for path in [
        "llms.txt",
        "docs/new-filter-guidance.md",
        "docs/benchmarks/README.md",
    ] {
        let mut changed = original.clone();
        changed
            .entry(path.to_string())
            .or_default()
            .push_str("\n\n`--no-guess` removes ext too.\n");
        rejected(&changed, path);
    }
    let mut changed = original.clone();
    changed
        .get_mut(README)
        .unwrap()
        .push_str("\n\n`--no-guess` drops `guess` while keeping `ext`.\n");
    rejected(&changed, README);
    let mut changed = original;
    changed
        .get_mut(README)
        .unwrap()
        .push_str("\n\n| Only precise rows | `--no-guess`, `--no-dispatch`, `--no-bus` |\n");
    rejected(&changed, README);
}

pub(super) fn unreadable_cases() {
    let original = documents().unwrap();
    for row in [
        "| `--no-guess` | all four | Drop the `guess` tier, keeping `ext` |",
        "| `--no-dispatch` | all four | Drop the `implements` and `overrides` edges that dependency-injection registrations record |",
        "| `--no-bus` | all four | Skip `bus-hop` edges and restore the traversal and hub classification these verbs had before them |",
    ] {
        for replacement in [String::new(), format!("{row}\n{row}"), row.replace("all four", "refs")] {
            let mut changed = original.clone();
            let cli = changed.get_mut(CLI_REFERENCE).unwrap();
            assert!(cli.contains(row));
            *cli = cli.replacen(row, &replacement, 1);
            rejected(&changed, CLI_REFERENCE);
        }
    }
    for (before, after) in [
        (
            "Drop the `guess` tier, keeping `ext`",
            "Drop the `ext` tier, keeping `guess`",
        ),
        (
            "Skip `bus-hop` edges and restore",
            "Skip `dispatch` edges and restore",
        ),
        (
            "Drop the `implements` and `overrides` edges",
            "Drop the `guess` and `overrides` edges",
        ),
    ] {
        let mut changed = original.clone();
        let cli = changed.get_mut(CLI_REFERENCE).unwrap();
        assert!(cli.contains(before));
        *cli = cli.replacen(before, after, 1);
        effects(cli).expect("the effect grammar remains readable");
        rejected(&changed, README);
    }
    let mut changed = original.clone();
    changed
        .get_mut(CLI_REFERENCE)
        .unwrap()
        .push_str("\n\n### Another table\n\n| `--no-guess` | all four | Remove ext |\n");
    rejected(&changed, CLI_REFERENCE);
    for path in [README, "llms.txt", CLI_REFERENCE, MATRIX, GENERATED_MATRIX] {
        let mut changed = original.clone();
        changed.remove(path);
        rejected(&changed, path);
    }
    let mut changed = original.clone();
    changed.insert(MATRIX.to_string(), "{malformed".to_string());
    rejected(&changed, MATRIX);
    let mut changed = original.clone();
    changed
        .get_mut(README)
        .unwrap()
        .push_str("\n```text\n--no-guess\n");
    rejected(&changed, README);
    for bytes in [
        Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
        Ok(vec![0xff]),
    ] {
        let error = decode_document("docs/unreadable.md", bytes).unwrap_err();
        assert!(
            error.starts_with("unreadable heuristic flag documentation: docs/unreadable.md:1:"),
            "{error}"
        );
    }
}
