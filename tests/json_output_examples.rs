//! The whole-answer `--json` examples on `docs/reference/json-output.md` must
//! equal what the built binary prints for their own commands on the shipped
//! fixtures.
//!
//! Every test runs the compiled binary as a subprocess against a graph the
//! binary itself mapped: resolution reads real source text off disk, so an
//! in-process model call could not reach the same path. The page is compared
//! as parsed JSON values and is never rewritten, so there is no bless mode.
//!
//! SAFETY: every spawned process gets HOME, SCOUT_REGISTRY and SCOUT_CONTENT_DB
//! pointed at a fresh temp dir, so the operator's real settings and registry
//! are never read and never written.

mod test_process;

use std::fs;
use std::path::Path;
use std::process::{Output, Stdio};

use serde_json::Value;

const PAGE: &str = "docs/reference/json-output.md";

const CANDIDATE_SECTIONS_FILES: &[&str] = &[
    "IHold.cs",
    "Hold.cs",
    "Crane.cs",
    "Dock.cs",
    "Manifest.cs",
    "Office.cs",
    "Purser.cs",
    "Clerk.cs",
    "Logbook.cs",
    "Galley.cs",
    "FleetGalley.cs",
    "Cook.cs",
    "Mooring.cs",
    "Hawser.cs",
];

const CONFORMANCE_FILES: &[&str] = &[
    "ICatalogStore.cs",
    "InMemoryCatalogStore.cs",
    "CatalogController.cs",
    "CatalogStoreTests.cs",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum FixtureKind {
    CandidateSections,
    Conformance,
}

struct Fixture {
    root: test_process::TestPath,
    home: test_process::TestPath,
}

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-json-output-examples-{prefix}")))
        .canonicalize()
        .expect("canonicalize temp dir")
}

fn run_git(dir: &Path, args: &[&str]) {
    let status = test_process::git_command()
        .args(args)
        .current_dir(dir)
        .status()
        .expect("git binary must be on PATH");
    assert!(status.success(), "git {args:?} failed in {}", dir.display());
}

/// An initial commit without ever invoking `git commit` -- repository policy,
/// even for a throwaway temp-dir fixture.
fn bootstrap_initial_commit(dir: &Path) {
    const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
    let output = test_process::git_command()
        .args(["commit-tree", EMPTY_TREE, "-m", "init"])
        .env("GIT_AUTHOR_NAME", "devscout-test")
        .env("GIT_AUTHOR_EMAIL", "devscout-test@example.com")
        .env("GIT_COMMITTER_NAME", "devscout-test")
        .env("GIT_COMMITTER_EMAIL", "devscout-test@example.com")
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("git commit-tree must run");
    assert!(
        output.status.success(),
        "git commit-tree failed: {output:?}"
    );
    let sha = String::from_utf8(output.stdout).unwrap().trim().to_string();
    run_git(dir, &["update-ref", "refs/heads/master", &sha]);
    run_git(dir, &["symbolic-ref", "HEAD", "refs/heads/master"]);
}

impl Fixture {
    fn build(kind: FixtureKind) -> Fixture {
        let (source, files) = match kind {
            FixtureKind::CandidateSections => {
                ("fixtures/candidate-sections", CANDIDATE_SECTIONS_FILES)
            }
            FixtureKind::Conformance => ("fixtures/conformance/csharp", CONFORMANCE_FILES),
        };
        let base = temp_dir("fixture");
        let root = base.join("repo");
        let home = base.join("home");
        fs::create_dir_all(&root).expect("create repo dir");
        fs::create_dir_all(&home).expect("create home dir");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(source);
        for name in files {
            fs::copy(source.join(name), root.join(name)).expect("copy fixture file");
        }
        run_git(&root, &["init", "-q", "."]);
        bootstrap_initial_commit(&root);
        let fixture = Fixture { root, home };
        let init = fixture.run(&["init", "--no-hooks", "--no-map"]);
        assert!(init.status.success(), "init failed: {init:?}");
        let map = fixture.run(&["map", "."]);
        assert!(map.status.success(), "map failed: {map:?}");
        fixture
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut command = test_process::devscout_command();
        command
            .args(args)
            .current_dir(&self.root)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"));
        // The one Experimental verb on the page answers only while the switch
        // names it, so its own run sets the switch and every other run leaves
        // it unset.
        if args.first() == Some(&"at") {
            command.env("SCOUT_EXPERIMENTAL", "at");
        } else {
            command.env_remove("SCOUT_EXPERIMENTAL");
        }
        command.output().expect("devscout must run")
    }
}

const EXAMPLES: &[(&str, FixtureKind)] = &[
    (
        "devscout at InMemoryCatalogStore.cs:11 --json",
        FixtureKind::Conformance,
    ),
    (
        "devscout refs Manifest --json",
        FixtureKind::CandidateSections,
    ),
    ("devscout refs Stow --json", FixtureKind::CandidateSections),
    (
        "devscout refs Stow --pick all --json",
        FixtureKind::CandidateSections,
    ),
    ("devscout refs CountItems --json", FixtureKind::Conformance),
    (
        "devscout read InMemoryCatalogStore --json",
        FixtureKind::Conformance,
    ),
    (
        "devscout impact ICatalogStore --json",
        FixtureKind::Conformance,
    ),
    (
        "devscout tests InMemoryCatalogStore --json",
        FixtureKind::Conformance,
    ),
];

const WORKED_EXAMPLES: &[&str] = &[
    "devscout refs CountItems --json",
    "devscout read InMemoryCatalogStore --json",
    "devscout impact ICatalogStore --json",
    "devscout tests InMemoryCatalogStore --json",
];

#[derive(Debug)]
struct PageExample {
    line: usize,
    json_close: usize,
    command: String,
    json: String,
}

fn page_text() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PAGE);
    fs::read_to_string(&path).expect("read the JSON output reference")
}

fn is_command_block(body: &[&str]) -> bool {
    body.len() == 1 && body[0].starts_with("devscout ") && body[0].ends_with(" --json")
}

#[test]
fn json_output_examples_ac_6_a_standalone_fragment_keeps_the_next_example() {
    crate::test_process::run_test(None, || {
        let page = "```json\n{}\n```\n\n```\ndevscout read Thing --json\n```\n\n```json\n{}\n```\n";
        let examples = parse_page(page).unwrap();
        assert_eq!(examples.len(), 1);
        assert_eq!(examples[0].command, "devscout read Thing --json");
        assert_eq!(examples[0].json, "{}");
    })
}

/// Collect every fenced block whose only line is a `devscout ... --json`
/// command, paired with the `json` block that follows it. A `json` block with
/// no command block before it is a fragment, not an example, and is skipped.
fn parse_page(page: &str) -> Result<Vec<PageExample>, String> {
    let lines: Vec<&str> = page.split('\n').collect();
    let mut examples = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim().starts_with("```") && lines[i].trim() != "```" {
            i += 1;
            while i < lines.len() && lines[i].trim() != "```" {
                i += 1;
            }
            i += 1;
            continue;
        }
        if lines[i].trim() != "```" {
            i += 1;
            continue;
        }
        let open = i;
        let mut body = Vec::new();
        i += 1;
        while i < lines.len() && lines[i].trim() != "```" {
            body.push(lines[i]);
            i += 1;
        }
        let close = i;
        if !is_command_block(&body) {
            i = close + 1;
            continue;
        }
        let command = body[0].trim().to_string();
        let mut next = close + 1;
        while next < lines.len() && lines[next].trim().is_empty() {
            next += 1;
        }
        if next >= lines.len() || lines[next].trim() != "```json" {
            return Err(format!(
                "page line {}: command `{command}` has no json block after it",
                open + 1
            ));
        }
        let fence = next + 1;
        let mut body = Vec::new();
        let mut end = fence;
        while end < lines.len() && lines[end].trim() != "```" {
            body.push(lines[end]);
            end += 1;
        }
        let json = body.join("\n");
        serde_json::from_str::<Value>(&json).map_err(|error| {
            format!(
                "page line {}: the json block for `{command}` does not parse: {error}",
                fence + 1
            )
        })?;
        examples.push(PageExample {
            line: open + 1,
            json_close: end + 1,
            command,
            json,
        });
        i = end + 1;
    }
    Ok(examples)
}

fn table_position(command: &str) -> Option<usize> {
    EXAMPLES.iter().position(|(listed, _)| *listed == command)
}

/// The page must hold the table examples in table order. The first example
/// whose table position is lower than the one before it on the page is
/// refused, so a page that repeats a command is not refused on its order.
fn check_order(examples: &[PageExample]) -> Result<(), String> {
    let mut previous: Option<(&PageExample, usize)> = None;
    for example in examples {
        let position = table_position(&example.command)
            .expect("the table lists every page command that reached this check");
        if let Some((earlier, earlier_position)) = previous {
            if position < earlier_position {
                return Err(format!(
                    "page line {}: command `{}` must come before `{}`",
                    example.line, example.command, earlier.command
                ));
            }
        }
        previous = Some((example, position));
    }
    Ok(())
}

/// A table command the page does not hold is refused at the slot the table
/// gives it: after the nearest earlier table example the page holds, else
/// before the nearest later one, else at the last line of a page that holds
/// no table example.
fn check_missing(examples: &[PageExample], last_line: usize) -> Result<(), String> {
    for (position, (command, _)) in EXAMPLES.iter().enumerate() {
        if examples.iter().any(|example| example.command == *command) {
            continue;
        }
        let earlier = EXAMPLES[..position]
            .iter()
            .rev()
            .find_map(|(earlier, _)| examples.iter().find(|example| example.command == *earlier));
        if let Some(earlier) = earlier {
            return Err(format!(
                "page line {}: command `{command}` is in the example table but the page no longer holds it; it comes after `{}`",
                earlier.json_close, earlier.command
            ));
        }
        let later = EXAMPLES[position + 1..]
            .iter()
            .find_map(|(later, _)| examples.iter().find(|example| example.command == *later));
        if let Some(later) = later {
            return Err(format!(
                "page line {}: command `{command}` is in the example table but the page no longer holds it; it comes before `{}`",
                later.line, later.command
            ));
        }
        return Err(format!(
            "page line {last_line}: command `{command}` is in the example table but the page no longer holds it"
        ));
    }
    Ok(())
}

/// The page and the table must name the same commands in the same order. A
/// page command the table does not list is as much a failure as a table
/// command the page no longer holds.
fn check_table(examples: &[PageExample], last_line: usize) -> Result<(), String> {
    for example in examples {
        if table_position(&example.command).is_none() {
            return Err(format!(
                "page line {}: command `{}` is not in the example table",
                example.line, example.command
            ));
        }
    }
    check_order(examples)?;
    check_missing(examples, last_line)
}

fn check_page(page: &str) -> Result<Vec<PageExample>, String> {
    let examples = parse_page(page)?;
    check_table(&examples, page.lines().count())?;
    Ok(examples)
}

fn example<'a>(examples: &'a [PageExample], command: &str) -> &'a PageExample {
    examples
        .iter()
        .find(|example| example.command == command)
        .unwrap_or_else(|| panic!("the page must hold `{command}`"))
}

/// Remove one example's command block and JSON block from the page text.
fn without(page: &str, example: &PageExample) -> String {
    page.replace(&format!("```\n{}\n```", example.command), "")
        .replace(&format!("```json\n{}\n```", example.json), "")
}

/// One example's command block and JSON block, as page lines.
fn block_lines(example: &PageExample) -> Vec<String> {
    let mut block = vec![
        "```".to_string(),
        example.command.clone(),
        "```".to_string(),
        String::new(),
        "```json".to_string(),
    ];
    block.extend(example.json.split('\n').map(str::to_string));
    block.push("```".to_string());
    block.push(String::new());
    block
}

fn insert_lines(page: &str, at: usize, blocks: &[String]) -> String {
    let mut lines: Vec<String> = page.split('\n').map(str::to_string).collect();
    lines.splice(at..at, blocks.iter().cloned());
    lines.join("\n")
}

/// The page line and the side of it that a dropped-example refusal names.
fn slot_of(error: &str) -> (usize, bool) {
    let rest = error
        .strip_prefix("page line ")
        .expect("a dropped-example refusal names a page line");
    let (line, rest) = rest
        .split_once(':')
        .expect("a dropped-example refusal names a page line");
    let line = line.parse().expect("the page line is a number");
    if rest.contains(" comes after ") {
        (line, true)
    } else if rest.contains(" comes before ") {
        (line, false)
    } else {
        panic!("a dropped-example refusal names a slot: {error}")
    }
}

fn answer_of(fx: &Fixture, command: &str) -> (Output, Value) {
    let args: Vec<&str> = command.split_whitespace().skip(1).collect();
    let output = fx.run(&args);
    let stdout = String::from_utf8(output.stdout.clone()).expect("stdout is utf-8");
    let value = serde_json::from_str(&stdout).expect("the binary prints a json answer");
    (output, value)
}

fn without_freshness(mut value: Value) -> Value {
    if let Value::Object(map) = &mut value {
        map.remove("freshness");
    }
    value
}

/// The first JSON path whose value differs, so a drifted block names the key
/// to fix rather than dumping both documents.
fn first_difference(page: &Value, real: &Value, path: &str) -> Option<String> {
    match (page, real) {
        (Value::Object(page), Value::Object(real)) => {
            for (key, value) in page {
                match real.get(key) {
                    Some(other) => {
                        if let Some(found) =
                            first_difference(value, other, &format!("{path}.{key}"))
                        {
                            return Some(found);
                        }
                    }
                    None => return Some(format!("{path}.{key}: missing from the binary answer")),
                }
            }
            real.keys()
                .find(|key| !page.contains_key(*key))
                .map(|key| format!("{path}.{key}: missing from the page"))
        }
        (Value::Array(page), Value::Array(real)) => {
            if page.len() != real.len() {
                return Some(format!(
                    "{path}: the page holds {} entries and the binary {}",
                    page.len(),
                    real.len()
                ));
            }
            page.iter()
                .zip(real)
                .enumerate()
                .find_map(|(index, (page, real))| {
                    first_difference(page, real, &format!("{path}[{index}]"))
                })
        }
        _ if page == real => None,
        _ => Some(path.to_string()),
    }
}

fn compare(example: &PageExample, page: &Value, real: &Value) -> Result<(), String> {
    match first_difference(page, real, "$") {
        Some(path) => Err(format!(
            "page line {}: `{}` differs from the binary at {path}",
            example.line, example.command
        )),
        None => Ok(()),
    }
}

fn page_value(example: &PageExample) -> Value {
    serde_json::from_str(&example.json).expect("the block parses")
}

/// True when the value of `needle` in `text` is followed only by whitespace
/// and the closing brace, so it is the last key of its object.
fn ends_its_object(text: &str, needle: &str, count: usize) -> bool {
    let mut found = 0;
    let mut rest = text;
    while let Some(at) = rest.find(needle) {
        let after = &rest[at + needle.len()..];
        if after.trim_start().starts_with('}') {
            found += 1;
        }
        rest = after;
    }
    found == count
}

#[test]
fn json_output_examples_ac_1_the_ambiguous_examples_are_fixture_runs() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let examples = check_page(&page).expect("the page holds its examples");
        let fx = Fixture::build(FixtureKind::CandidateSections);

        for command in ["devscout refs Manifest --json", "devscout refs Stow --json"] {
            let example = example(&examples, command);
            let (output, real) = answer_of(&fx, command);
            assert_eq!(output.status.code(), Some(1), "{command}: {output:?}");
            compare(example, &page_value(example), &real).unwrap();
        }

        let member = page_value(example(&examples, "devscout refs Stow --json"));
        assert_eq!(member["candidates"][0]["owner"], "Nautical.Crew.Hold");
        assert_eq!(member["candidates"][1]["owner"], "Nautical.Crew.IHold");
        let typed = page_value(example(&examples, "devscout refs Manifest --json"));
        assert_eq!(typed["candidates"][0]["id"], "Harbor.Office.Manifest");
        assert_eq!(typed["candidates"][1]["id"], "Nautical.Crew.Manifest");

        assert!(page.contains("fixtures/candidate-sections/"));
        assert!(!page.contains("scratch repo"));
        assert!(!page.contains("has no name that resolves ambiguously"));
    })
}

#[test]
fn json_output_examples_ac_2_the_sections_example_is_a_fixture_run() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let examples = check_page(&page).expect("the page holds its examples");
        let command = "devscout refs Stow --pick all --json";
        let example = example(&examples, command);
        let fx = Fixture::build(FixtureKind::CandidateSections);

        let (output, real) = answer_of(&fx, command);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let block = page_value(example);
        compare(example, &block, &real).unwrap();

        let sections = block["sections"].as_array().expect("a sections array");
        assert_eq!(sections.len(), 2);
        let mut union = Vec::new();
        for (index, section) in sections.iter().enumerate() {
            assert_eq!(section["pick"], index + 1);
            let answer = &section["answer"];
            assert_eq!(answer["query"], "Stow", "a section keeps the typed query");
            assert_eq!(answer["outcome"], "hit");
            let members = answer["members"].as_array().expect("a members array");
            assert_eq!(members.len(), 1);
            assert_eq!(members[0]["inbound"]["uses-member"]["total"], 1);
            let next = answer["next"].as_array().expect("its own next list");
            union.extend(next.iter().cloned());
        }
        assert_eq!(block["next"], Value::Array(union));
        assert_eq!(block["outcome"], "hit");
        assert_eq!(block["freshness"]["state"], "fresh");
    })
}

#[test]
fn json_output_examples_ac_3_the_worked_examples_are_pinned() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let examples = check_page(&page).expect("the page holds its examples");
        let fx = Fixture::build(FixtureKind::Conformance);

        for command in WORKED_EXAMPLES {
            let example = example(&examples, *command);
            let (output, real) = answer_of(&fx, command);
            assert_eq!(output.status.code(), Some(0), "{command}: {output:?}");
            compare(example, &page_value(example), &without_freshness(real)).unwrap();
        }

        let read = example(&examples, "devscout read InMemoryCatalogStore --json");
        let block = page_value(read);
        let rows = block["inbound"]["uses-type"]["rows"]
            .as_array()
            .expect("uses-type rows");
        assert_eq!(rows[0]["occurrenceIndex"], 0);
        assert_eq!(rows[1]["occurrenceIndex"], 1);
        assert_eq!(rows[2].get("occurrenceIndex"), None);
        assert!(
            ends_its_object(&read.json, "\"occurrenceIndex\": 0", 1),
            "occurrenceIndex 0 must be the last key of its row"
        );
        assert!(
            ends_its_object(&read.json, "\"occurrenceIndex\": 1", 1),
            "occurrenceIndex 1 must be the last key of its row"
        );
    })
}

#[test]
fn enclosing_declaration_ac_6_the_page_example_is_a_fixture_run() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let examples = check_page(&page).expect("the page holds its examples");
        let command = "devscout at InMemoryCatalogStore.cs:11 --json";
        let example = example(&examples, command);
        let fx = Fixture::build(FixtureKind::Conformance);

        let (output, real) = answer_of(&fx, command);
        assert_eq!(output.status.code(), Some(0), "{command}: {output:?}");
        compare(example, &page_value(example), &real).unwrap();

        let block = page_value(example);
        assert_eq!(block["outcome"], "hit");
        assert_eq!(block["parseErrors"], false);
        assert_eq!(
            block["chain"][0]["name"],
            "Widgetworks.Catalog.InMemoryCatalogStore.CountItems"
        );
        assert_eq!(block["chain"][1]["depth"], 0);
    })
}

#[test]
fn json_output_examples_ac_4_one_refusal_for_a_malformed_page() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let examples = check_page(&page).expect("the page holds its examples");

        let unlisted = page.replace(
            "devscout refs Manifest --json",
            "devscout refs Nobody --json",
        );
        let error = check_page(&unlisted).unwrap_err();
        assert!(error.contains("page line "), "{error}");
        assert!(error.contains("devscout refs Nobody --json"), "{error}");

        let dropped = example(&examples, "devscout tests InMemoryCatalogStore --json");
        let without_example = page
            .replace(&format!("```\n{}\n```", dropped.command), "")
            .replace(&format!("```json\n{}\n```", dropped.json), "");
        let stripped =
            parse_page(&without_example).expect("the page without the example still parses");
        let slot = example(&stripped, "devscout impact ICatalogStore --json").json_close;
        let error = check_page(&without_example).unwrap_err();
        assert!(error.starts_with(&format!("page line {slot}: ")), "{error}");
        assert!(
            error.contains("devscout tests InMemoryCatalogStore --json"),
            "{error}"
        );

        let without_json = page.replace(&format!("```json\n{}\n```", dropped.json), "");
        let error = check_page(&without_json).unwrap_err();
        assert!(error.contains("page line "), "{error}");
        assert!(
            error.contains("devscout tests InMemoryCatalogStore --json"),
            "{error}"
        );

        let unparsable = page.replace(
            &format!("```json\n{}\n```", dropped.json),
            "```json\nnot json at all\n```",
        );
        let error = check_page(&unparsable).unwrap_err();
        assert!(error.contains("page line "), "{error}");
        assert!(
            error.contains("devscout tests InMemoryCatalogStore --json"),
            "{error}"
        );
    })
}

#[test]
fn json_output_examples_ac_5_a_drifted_example_fails() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let examples = check_page(&page).expect("the page holds its examples");
        let command = "devscout refs Stow --pick all --json";
        let original = example(&examples, command);

        let mut drifted = page_value(original);
        for section in drifted["sections"]
            .as_array_mut()
            .expect("a sections array")
        {
            let answer = section["answer"].as_object_mut().expect("an answer object");
            let id = answer["members"][0]["id"]
                .as_str()
                .expect("a member id")
                .to_string();
            answer.insert("query".to_string(), Value::String(id));
            answer.insert("members".to_string(), Value::Array(Vec::new()));
        }
        let text = serde_json::to_string_pretty(&drifted).expect("serialize the drifted block");
        let drifted_page = page.replace(&original.json, &text);
        let drifted_examples = check_page(&drifted_page).expect("the drifted page still parses");
        let drifted_example = example(&drifted_examples, command);

        let fx = Fixture::build(FixtureKind::CandidateSections);
        let (_, real) = answer_of(&fx, command);
        let error = compare(drifted_example, &page_value(drifted_example), &real).unwrap_err();
        assert!(
            error.contains(&format!("page line {}", drifted_example.line)),
            "{error}"
        );
        assert!(error.contains(command), "{error}");
        assert!(error.contains("$.sections[0].answer."), "{error}");
    })
}

#[test]
fn json_example_location_ac_1_a_dropped_example_names_the_line_after_the_one_before_it() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let held = check_page(&page).expect("the page holds its examples");
        let dropped = example(&held, "devscout tests InMemoryCatalogStore --json");
        let stripped = without(&page, dropped);
        let stripped_held =
            parse_page(&stripped).expect("the page without the example still parses");
        let earlier = example(&stripped_held, "devscout impact ICatalogStore --json");

        let error = check_page(&stripped).unwrap_err();
        assert_eq!(
        error,
        format!(
            "page line {}: command `{}` is in the example table but the page no longer holds it; it comes after `{}`",
            earlier.json_close, dropped.command, earlier.command
        )
    );
    })
}

#[test]
fn json_example_location_ac_2_a_dropped_first_example_names_the_line_before_the_next_one() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let held = check_page(&page).expect("the page holds its examples");
        let dropped = example(&held, "devscout at InMemoryCatalogStore.cs:11 --json");
        let stripped = without(&page, dropped);
        let stripped_held =
            parse_page(&stripped).expect("the page without the example still parses");
        let later = example(&stripped_held, "devscout refs Manifest --json");

        let error = check_page(&stripped).unwrap_err();
        assert_eq!(
        error,
        format!(
            "page line {}: command `{}` is in the example table but the page no longer holds it; it comes before `{}`",
            later.line, dropped.command, later.command
        )
    );
    })
}

#[test]
fn json_example_location_ac_3_a_page_with_no_table_example_names_its_last_line() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let held = check_page(&page).expect("the page holds its examples");
        let mut stripped = page.clone();
        for (command, _) in EXAMPLES {
            stripped = without(&stripped, example(&held, command));
        }

        let error = check_page(&stripped).unwrap_err();
        assert_eq!(
            error,
            format!(
            "page line {}: command `{}` is in the example table but the page no longer holds it",
            stripped.lines().count(),
            EXAMPLES[0].0
        )
        );
    })
}

#[test]
fn json_example_location_ac_4_each_dropped_example_restores_at_its_named_slot() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let held = check_page(&page).expect("the page holds its examples");
        for (command, _) in EXAMPLES {
            let dropped = example(&held, command);
            let stripped = without(&page, dropped);
            let (line, after) = slot_of(&check_page(&stripped).unwrap_err());
            let at = if after { line } else { line - 1 };
            let restored = insert_lines(&stripped, at, &block_lines(dropped));
            check_page(&restored).expect("the examples restored at the named slot pass the check");
        }
    })
}

#[test]
fn json_example_location_ac_5_a_page_out_of_table_order_names_the_first_moved_example() {
    crate::test_process::run_test(None, || {
        let page = page_text();
        let held = check_page(&page).expect("the page holds its examples");
        let moved = example(&held, "devscout refs CountItems --json");
        let first = example(&held, "devscout refs Manifest --json");

        let stripped = without(&page, moved);
        let reordered = insert_lines(&stripped, first.line - 1, &block_lines(moved));
        let manifest_at = reordered
            .split('\n')
            .position(|line| line.trim() == first.command)
            .expect("the page holds the first table command");
        let expected = format!(
            "page line {}: command `{}` must come before `{}`",
            manifest_at, first.command, moved.command
        );
        assert_eq!(check_page(&reordered).unwrap_err(), expected);

        let also_missing = without(
            &reordered,
            example(&held, "devscout read InMemoryCatalogStore --json"),
        );
        assert_eq!(check_page(&also_missing).unwrap_err(), expected);

        let also_unlisted =
            also_missing.replace("devscout refs Stow --json", "devscout refs Nobody --json");
        let error = check_page(&also_unlisted).unwrap_err();
        assert!(error.contains("is not in the example table"), "{error}");
        assert!(error.contains("devscout refs Nobody --json"), "{error}");
    })
}

// The two `jsonl` blocks after the batch command block: the input lines and
// the records the page says they get.
fn batch_example(page: &str) -> (String, String) {
    let after = page
        .split_once("```\nSCOUT_EXPERIMENTAL=batch devscout batch < lines.jsonl\n```")
        .expect("the page holds the batch command block")
        .1;
    let mut blocks = after.split("```jsonl\n").skip(1).map(|block| {
        block
            .split_once("```")
            .expect("each jsonl block closes")
            .0
            .to_string()
    });
    let input = blocks.next().expect("the input block");
    let records = blocks.next().expect("the record block");
    (input, records)
}

#[test]
fn batch_verb_ac_3_the_page_example_is_a_fixture_run() {
    crate::test_process::run_test(None, || {
        let (input, page_records) = batch_example(&page_text());
        let fx = Fixture::build(FixtureKind::Conformance);
        let mut command = test_process::devscout_command();
        command
            .arg("batch")
            .current_dir(&fx.root)
            .env("HOME", &fx.home)
            .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
            .env("SCOUT_EXPERIMENTAL", "batch")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("devscout must start");
        {
            use std::io::Write as _;
            let mut stdin = child.stdin.take().expect("piped stdin");
            stdin
                .write_all(input.as_bytes())
                .expect("write the input lines");
        }
        let output = child.wait_with_output().expect("devscout must finish");
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let real = String::from_utf8(output.stdout).expect("stdout is utf-8");
        assert_eq!(
            page_records, real,
            "the page records drifted from the binary"
        );
        let exits: Vec<i64> = real
            .lines()
            .map(|line| {
                serde_json::from_str::<Value>(line).unwrap()["exit"]
                    .as_i64()
                    .unwrap()
            })
            .collect();
        assert_eq!(exits, [0, 3, 2]);
    })
}
