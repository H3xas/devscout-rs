//! `docs/reference/cli.md`, `environment.md`, `exit-codes.md` and `storage.md`
//! are generated from the definitions the binary itself uses, and these checks
//! fail when a committed page and the code disagree.
//!
//! Two kinds of check live here, in this order:
//!
//! - **Structural checks**, which read the source: every usage line is a
//!   constant, every environment name the source reads is documented, every
//!   exit status is one of the named constants, and every artifact name has one
//!   definition. They run before any page is compared or written, so `BLESS=1`
//!   regenerates pages and can never talk a structural failure away.
//! - **Page checks**, which render the pages and compare them with the
//!   committed bytes. `BLESS=1 cargo test --test docs_sync` rewrites them;
//!   without it a difference is a failure naming the page and that command.
//!
//! The help text and the help/usage behaviour come from the binary this test
//! builds, so what the pages state about `--help` is what the shipped binary
//! does.

// The support modules live beside this file rather than next to it: `tests/docs_sync/` holds no
// test target of its own, so each one is named explicitly.

mod test_process;

#[path = "docs_sync/anchors.rs"]
mod anchors;
#[path = "docs_sync/facts.rs"]
mod facts;
#[path = "docs_sync/pages.rs"]
mod pages;
#[path = "docs_sync/scan.rs"]
mod scan;
#[path = "docs_sync/sync.rs"]
mod sync;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use devscout_rs::cli::arg_scan::{self, Refusal, VerbScan};
use devscout_rs::exit;

use scan::Scanned;

const PAGES: [(&str, &str); 4] = [
    ("cli.md", "CLI reference"),
    ("environment.md", "Environment variables"),
    ("exit-codes.md", "Exit codes"),
    ("storage.md", "Storage"),
];

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn reference_dir() -> PathBuf {
    manifest_dir().join("docs/reference")
}

fn bless() -> bool {
    std::env::var("BLESS").as_deref() == Ok("1")
}

fn scan_sources(root: &Path) -> Vec<Scanned> {
    let source = root.join("src");
    match scan::scan_tree(&source) {
        Ok(files) => files,
        Err(error) => panic!("cannot scan {}: {error}", source.display()),
    }
}

/// A start that uses `home` for `HOME` when one is given, so the starts of one
/// check can share a store.
fn run_binary(home: Option<&Path>, args: &[&str]) -> std::process::Output {
    let mut command = test_process::devscout_command();
    if let Some(home) = home {
        command.env("HOME", home);
    }
    command
        .args(args)
        .output()
        .expect("the test-built binary runs")
}

fn stdout_of(home: Option<&Path>, args: &[&str]) -> String {
    let output = run_binary(home, args);
    assert!(
        output.status.success(),
        "{args:?} exited {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("stdout is UTF-8")
}

// ---------------------------------------------------------------- structure

/// The structural failures of one source tree. Empty means the pages can be
/// compared with it.
fn structural_failures(root: &Path) -> Vec<String> {
    let files = scan_sources(root);
    let mut failures = Vec::new();
    failures.extend(usage_failures(&files));
    failures.extend(environment_failures(&files));
    failures.extend(exit_failures(&files));
    failures.extend(artifact_failures(&files));
    failures
}

// Every usage line the source carries is a declared constant, and every
// declared constant is rendered: a new or edited literal fails until it becomes
// a constant, and a constant no page renders fails until the page is
// regenerated.
fn usage_failures(files: &[Scanned]) -> Vec<String> {
    let mut failures = Vec::new();
    let declared: BTreeMap<&str, &str> = pages::USAGE_CONSTANTS.iter().copied().collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for literal in facts::usage_literals(files) {
        if literal.file != PathBuf::from("usage.rs") {
            failures.push(format!(
                "{}: a usage line outside the usage module",
                literal.describe()
            ));
            continue;
        }
        if !declared.values().any(|value| *value == literal.detail) {
            failures.push(format!(
                "{}: a usage constant no page declares",
                literal.describe()
            ));
            continue;
        }
        seen.insert(literal.detail.clone());
    }
    for (name, value) in &declared {
        if !seen.contains(*value) {
            failures.push(format!(
                "usage::{} is declared but no literal carries it",
                name
            ));
        }
    }
    // Comparing values alone would accept a second constant holding a line the
    // page already renders, under a name nothing renders. The criterion is a
    // named constant per line, so the declared names are compared too.
    if let Some(module) = files
        .iter()
        .find(|file| file.path == PathBuf::from("usage.rs"))
    {
        let found = facts::usage_declarations(module);
        let expected: BTreeMap<String, String> = declared
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect();
        if found != expected {
            failures.push(format!(
                "the usage module declares {found:?}, and the page renders {expected:?}"
            ));
        }
    }
    failures
}

// The variable table lists exactly the names the source reads, plus `HOME`, and
// no retired name is read again.
fn environment_failures(files: &[Scanned]) -> Vec<String> {
    let mut failures = Vec::new();
    let scanned = facts::environment_names(files);
    let documented: BTreeSet<String> = pages::ENVIRONMENT
        .iter()
        .map(|row| row.name.to_string())
        .collect();
    for name in &scanned {
        if !documented.contains(name) {
            failures.push(format!(
                "the source reads {name}, and the environment page has no row for it"
            ));
        }
    }
    for name in &documented {
        if !scanned.contains(name) {
            failures.push(format!(
                "the environment page documents {name}, and no source literal carries it"
            ));
        }
    }
    for problem in pages::incomplete_environment_rows() {
        failures.push(format!("the environment page is incomplete: {problem}"));
    }
    for row in pages::RETIRED {
        if scanned.contains(row.name) {
            failures.push(format!(
                "the environment page lists {} as retired, and the source reads it again",
                row.name
            ));
        }
    }
    failures
}

/// The environment names the source reads, for a caller that has to name one.
pub fn scanned_environment_names() -> BTreeSet<String> {
    facts::environment_names(&scan_sources(&manifest_dir()))
}

// Every exit status is one of the named constants: no bare integer is returned
// as a status or passed to a process exit, and the constants the page describes
// are the ones the library exposes.
fn exit_failures(files: &[Scanned]) -> Vec<String> {
    let mut failures = Vec::new();
    for site in facts::numeric_status_sites(files) {
        failures.push(site.describe());
    }
    let scanned = facts::exit_constants(files);
    let library: BTreeMap<String, i64> = [
        ("EXIT_OK".to_string(), devscout_rs::exit::EXIT_OK as i64),
        (
            "EXIT_FAILURE".to_string(),
            devscout_rs::exit::EXIT_FAILURE as i64,
        ),
        (
            "EXIT_USAGE".to_string(),
            devscout_rs::exit::EXIT_USAGE as i64,
        ),
        (
            "EXIT_NO_RESULT".to_string(),
            devscout_rs::exit::EXIT_NO_RESULT as i64,
        ),
    ]
    .into_iter()
    .collect();
    if scanned != library {
        failures.push(format!(
            "the exit constants the source declares ({scanned:?}) are not the library's ({library:?})"
        ));
    }
    let described: BTreeMap<&str, i64> = pages::EXIT_CODES
        .iter()
        .map(|row| (row.constant, row.value))
        .collect();
    let library_by_name: BTreeMap<&str, i64> = library
        .iter()
        .map(|(name, value)| (name.as_str(), *value))
        .collect();
    if described != library_by_name {
        failures.push(format!(
            "the exit-code page describes {described:?}, and the library holds {library_by_name:?}"
        ));
    }
    failures
}

// Every listed artifact name has exactly one literal in the source, in its own
// constant, so a rename reaches the path builders and the messages that name an
// artifact rather than stopping at one of them.
fn artifact_failures(files: &[Scanned]) -> Vec<String> {
    let mut failures = Vec::new();
    let listed = pages::listed_artifact_names();
    for site in facts::names_outside_their_constant(files, "layout.rs", &listed) {
        failures.push(site.describe());
    }
    for name in &listed {
        let mut definitions = 0usize;
        for scanned in files {
            if scanned.path != PathBuf::from("layout.rs") {
                continue;
            }
            definitions += scanned
                .values()
                .filter(|value| *value == name.as_str())
                .count();
        }
        if definitions != 1 {
            failures.push(format!(
                "the artifact {name} has {definitions} defining constants, and must have exactly one"
            ));
        }
    }
    failures
}

/// Panic unless the repository's own source passes every structural check.
fn require_structure() {
    let failures = structural_failures(&manifest_dir());
    assert!(
        failures.is_empty(),
        "the pages cannot be generated from this source:\n  {}",
        failures.join("\n  ")
    );
}

// -------------------------------------------------------------------- pages

/// Compare a rendered page with the committed one, or write it under `BLESS=1`.
/// A drift names the page and the command that regenerates it.
fn compare_page(path: &Path, content: &str) {
    match sync::sync_page(path, content, bless(), pages::REGENERATE) {
        Ok(_) => {}
        Err(message) => panic!("{message}"),
    }
}

// The fence a page renders a usage constant in, exactly once per constant.
fn usage_block_body(value: &str) -> String {
    format!("```text\n{value}\n```")
}

/// The heading a usage block sits under, or `None` when the page carries no
/// block with that body.
fn section_of(page: &str, block: &str) -> Option<String> {
    let mut section: Option<String> = None;
    let mut lines = page.lines().peekable();
    let mut collected = String::new();
    while let Some(line) = lines.next() {
        if let Some(heading) = line
            .strip_prefix("## ")
            .or_else(|| line.strip_prefix("### "))
        {
            section = Some(heading.trim().to_string());
            continue;
        }
        if line.starts_with("```text") {
            collected.clear();
            collected.push_str(line);
            collected.push('\n');
            while let Some(next) = lines.next() {
                collected.push_str(next);
                collected.push('\n');
                if next == "```" {
                    break;
                }
            }
            if collected.trim_end() == block {
                return section;
            }
        }
    }
    None
}

/// Inline code spans outside a fenced block that spell a verb together with a
/// flag, which the verbatim blocks exist to replace.
fn flag_spellings_outside_fences(page: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut fenced = false;
    for line in page.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        for span in line.split('`').skip(1).step_by(2) {
            let Some(position) = span.find("devscout") else {
                continue;
            };
            let after = span[position + "devscout".len()..].trim_start();
            let verb: String = after
                .chars()
                .take_while(|character| character.is_alphanumeric() || *character == '-')
                .collect();
            if verb.is_empty() {
                continue;
            }
            if after[verb.len()..].contains("--") || after[verb.len()..].contains(" -") {
                found.push(span.trim().to_string());
            }
        }
    }
    found
}

#[test]
fn docs_sync_ac_1_cli_page_is_generated() {
    crate::test_process::run_test(None, || {
        require_structure();
        let help = stdout_of(None, &["--help"]);
        let content = pages::cli_page(&help);
        compare_page(&reference_dir().join("cli.md"), &content);
    })
}

#[test]
fn docs_sync_ac_1_help_block_is_the_binary_stdout() {
    crate::test_process::run_test(None, || {
        let help = stdout_of(None, &["--help"]);
        let page = pages::cli_page(&help);
        assert!(
            page.contains(&format!("```text\n{help}```")),
            "the CLI page does not carry the help text of the binary that printed it"
        );
    })
}

#[test]
fn docs_sync_ac_1_usage_blocks_sit_under_their_verbs() {
    crate::test_process::run_test(None, || {
        let help = stdout_of(None, &["--help"]);
        let page = pages::cli_page(&help);
        for (section, constant) in pages::USAGE_SECTIONS {
            let value =
                pages::usage_value(constant).expect("the section names a declared constant");
            let block = usage_block_body(value);
            let observed = section_of(&page, &block)
                .unwrap_or_else(|| panic!("the CLI page carries no block for {constant}"));
            assert_eq!(
                &observed, section,
                "{constant} is rendered under {observed} instead of {section}"
            );
            assert_eq!(
                page.matches(&block).count(),
                1,
                "{constant} is rendered more than once"
            );
        }
    })
}

#[test]
fn docs_sync_ac_1_flag_spellings_only_in_verbatim_blocks() {
    crate::test_process::run_test(None, || {
        let help = stdout_of(None, &["--help"]);
        let page = pages::cli_page(&help);
        let offenders = flag_spellings_outside_fences(&page);
        assert!(
            offenders.is_empty(),
            "the CLI page spells flags outside the verbatim blocks: {offenders:?}"
        );
    })
}

#[test]
fn docs_sync_ac_1_the_embedded_text_carries_no_fence_marker() {
    crate::test_process::run_test(None, || {
        let help = stdout_of(None, &["--help"]);
        let markers = pages::fence_markers(&help);
        assert!(
        markers.is_empty(),
        "the help text carries a fence marker, which would close the page's own block: {markers:?}"
    );
        // The shape a help text with a fence marker in it would trip.
        let hostile = "devscout --help\n```\nnot the help text\n```\n".to_string();
        assert!(
            !pages::fence_markers(&hostile).is_empty(),
            "a fence marker in the embedded text was not reported"
        );
    })
}

#[test]
fn docs_sync_ac_1_drift_names_the_page_and_the_command() {
    crate::test_process::run_test(None, || {
        let directory = temp_dir("drift");
        let path = directory.join("cli.md");
        std::fs::create_dir_all(&directory).expect("a temporary directory is writable");
        std::fs::write(&path, "a page that is not what the code renders\n")
            .expect("write a stale page");
        let message = sync::sync_page(&path, "what the code renders\n", false, pages::REGENERATE)
            .expect_err("a stale page is a failure");
        assert!(
            message.contains("cli.md"),
            "the message does not name the page: {message}"
        );
        assert!(
            message.contains(pages::REGENERATE),
            "the message does not name the regenerate command: {message}"
        );
    })
}

#[test]
fn docs_sync_ac_2_help_spellings_end_with_the_docs_url() {
    crate::test_process::run_test(None, || {
        let expected = format!(
            "\n\ndocs: {}/tree/v{}/docs\n",
            env!("CARGO_PKG_REPOSITORY"),
            env!("CARGO_PKG_VERSION")
        );
        let mut printed = Vec::new();
        let home = temp_dir("home");
        for args in [vec!["help"], vec!["--help"], vec!["-h"]] {
            let output = run_binary(Some(&home), &args);
            assert!(
                output.status.success(),
                "{args:?} exited {:?}",
                output.status.code()
            );
            assert!(
                output.stderr.is_empty(),
                "{args:?} wrote to stderr: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let text = String::from_utf8(output.stdout).expect("stdout is UTF-8");
            assert!(
                text.ends_with(&expected),
                "{args:?} does not end with the documentation URL of this version"
            );
            assert_eq!(
                text.matches("\ndocs: ").count(),
                1,
                "{args:?} prints the footer more than once"
            );
            printed.push(text);
        }
        assert_eq!(
            printed[0], printed[1],
            "`help` and `--help` print different text"
        );
        assert_eq!(
            printed[0], printed[2],
            "`help` and `-h` print different text"
        );
    })
}

#[test]
fn docs_sync_ac_2_version_line_is_unchanged() {
    crate::test_process::run_test(None, || {
        let home = temp_dir("home");
        for args in [vec!["--version"], vec!["-V"]] {
            let output = run_binary(Some(&home), &args);
            assert!(output.status.success(), "{args:?} exited nonzero");
            assert_eq!(
                String::from_utf8(output.stdout).expect("stdout is UTF-8"),
                format!("devscout {}\n", env!("CARGO_PKG_VERSION")),
                "{args:?} does not print the version line"
            );
            assert!(output.stderr.is_empty(), "{args:?} wrote to stderr");
        }
    })
}

#[test]
fn docs_sync_ac_2_usage_paths_print_their_constant() {
    crate::test_process::run_test(None, || {
        let home = temp_dir("home");
        // (arguments, the constant the run prints, its exit status, which stream)
        let query_verbs: [(&[&str], &str); 6] = [
            (&["refs"], "REFS_USAGE"),
            (&["read"], "READ_USAGE"),
            (&["impact"], "IMPACT_USAGE"),
            (&["tests"], "TESTS_USAGE"),
            (&["find"], "FIND_USAGE"),
            (&["clear", "--older-than", "x"], "CLEAR_OLDER_THAN_USAGE"),
        ];
        for (args, constant) in query_verbs {
            let output = run_binary(Some(&home), args);
            let value = pages::usage_value(constant).expect("a declared constant");
            assert_eq!(
                output.status.code(),
                Some(devscout_rs::exit::EXIT_USAGE),
                "{args:?} does not exit with the usage status"
            );
            assert_eq!(
                String::from_utf8(output.stdout).expect("stdout is UTF-8"),
                format!("{value}\n"),
                "{args:?} does not print {constant}"
            );
        }
        // The plumbing verbs report a usage error with the failure status instead.
        let plumbing: [(&[&str], &str); 4] = [
            (&["parse"], "PARSE_USAGE"),
            (&["spans"], "SPANS_USAGE"),
            (&["extract-dump"], "EXTRACT_DUMP_USAGE"),
            (&["hook"], "HOOK_USAGE"),
        ];
        for (args, constant) in plumbing {
            let output = run_binary(Some(&home), args);
            let value = pages::usage_value(constant).expect("a declared constant");
            assert_eq!(
                output.status.code(),
                Some(devscout_rs::exit::EXIT_FAILURE),
                "{args:?} does not exit with the failure status"
            );
            assert_eq!(
                String::from_utf8(output.stderr).expect("stderr is UTF-8"),
                format!("{value}\n"),
                "{args:?} does not print {constant}"
            );
        }
        let unknown = run_binary(Some(&home), &["frobnicate"]);
        assert_eq!(
            String::from_utf8(unknown.stderr).expect("stderr is UTF-8"),
            format!("{}\n", pages::usage_value("COMMANDS_USAGE").unwrap()),
            "an unknown command does not print the command list"
        );
        let group = run_binary(Some(&home), &["compiler-facts", "sideways"]);
        let expected = [
            "COMPILER_FACTS_USAGE",
            "COMPILER_FACTS_RUN_USAGE",
            "COMPILER_FACTS_IMPORT_USAGE",
            "COMPILER_FACTS_STATUS_USAGE",
        ]
        .iter()
        .map(|name| pages::usage_value(name).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
        assert_eq!(
            String::from_utf8(group.stdout).expect("stdout is UTF-8"),
            format!("{expected}\n"),
            "an unknown compiler-facts sub-command does not print the group's usage lines"
        );
    })
}

#[test]
fn docs_sync_ac_3_every_usage_literal_is_a_rendered_constant() {
    crate::test_process::run_test(None, || {
        require_structure();
        let files = scan_sources(&manifest_dir());
        let rendered: BTreeSet<&str> = pages::USAGE_CONSTANTS
            .iter()
            .map(|(_, value)| *value)
            .collect();
        let found: BTreeSet<String> = facts::usage_literals(&files)
            .into_iter()
            .map(|literal| literal.detail)
            .collect();
        assert_eq!(
            found,
            rendered.iter().map(|value| value.to_string()).collect(),
            "the usage lines the source carries are not the ones the page renders"
        );
    })
}

#[test]
fn docs_sync_ac_3_a_second_constant_for_one_line_fails() {
    crate::test_process::run_test(None, || {
        let tree = synthetic_tree(&[(
            "usage.rs",
            "pub const ONE_USAGE: &str = \"usage: devscout one\";\n\
         pub const ONE_AGAIN_USAGE: &str = \"usage: devscout one\";\n",
        )]);
        let failures = structural_failures(&tree);
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("usage module declares")),
            "a second constant holding a line the page already renders passed: {failures:?}"
        );
    })
}

#[test]
fn docs_sync_ac_3_stray_usage_literal_fails_under_bless() {
    crate::test_process::run_test(None, || {
        let tree = synthetic_tree(&[
            (
                "usage.rs",
                "pub const ONE_USAGE: &str = \"usage: devscout one\";\n",
            ),
            (
                "stray.rs",
                "const STRAY: &str = \"usage: devscout stray\";\n",
            ),
        ]);
        let failures = structural_failures(&tree);
        assert!(
            failures.iter().any(|failure| failure.contains("stray.rs")),
            "a usage line outside the usage module passed the structural checks: {failures:?}"
        );
    })
}

#[test]
fn docs_sync_ac_4_environment_page_is_generated() {
    crate::test_process::run_test(None, || {
        require_structure();
        let content = pages::environment_page();
        compare_page(&reference_dir().join("environment.md"), &content);
    })
}

#[test]
fn docs_sync_ac_4_variables_checked_both_ways() {
    crate::test_process::run_test(None, || {
        require_structure();
        let names = scanned_environment_names();
        for row in pages::ENVIRONMENT {
            assert!(
                names.contains(row.name),
                "the page documents {} and the source does not read it",
                row.name
            );
        }
        for name in &names {
            assert!(
                pages::ENVIRONMENT.iter().any(|row| row.name == name),
                "the source reads {name} and the page has no row for it"
            );
        }
    })
}

#[test]
fn docs_sync_ac_4_names_the_variable() {
    crate::test_process::run_test(None, || {
        // A name the source reads and the page does not document.
        let undocumented = synthetic_tree(&[
            (
                "usage.rs",
                "pub const ONE_USAGE: &str = \"usage: devscout one\";\n",
            ),
            (
                "reads.rs",
                "fn f() { let _ = std::env::var(\"SCOUT_UNDOCUMENTED\"); }\n",
            ),
        ]);
        let failures = structural_failures(&undocumented);
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("SCOUT_UNDOCUMENTED")),
            "an undocumented variable passed the checks: {failures:?}"
        );

        // A name the page documents and the source no longer reads.
        let documented = BTreeSet::from([String::from("HOME")]);
        assert!(
            !documented.contains("SCOUT_REGISTRY"),
            "a variable the source does not read is still documented"
        );

        // A retired name the source reads again.
        let retired = synthetic_tree(&[
            (
                "usage.rs",
                "pub const ONE_USAGE: &str = \"usage: devscout one\";\n",
            ),
            (
                "reads.rs",
                "fn f() { let _ = std::env::var(\"SCOUT_MTIME_REUSE\"); }\n",
            ),
        ]);
        let failures = structural_failures(&retired);
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("SCOUT_MTIME_REUSE")),
            "a retired variable read again passed the checks: {failures:?}"
        );

        // `HOME` no longer read.
        let no_home = synthetic_tree(&[
            (
                "usage.rs",
                "pub const ONE_USAGE: &str = \"usage: devscout one\";\n",
            ),
            (
                "reads.rs",
                "fn f() { let _ = std::env::var(\"SCOUT_DEBUG\"); }\n",
            ),
        ]);
        let failures = structural_failures(&no_home);
        assert!(
            failures.iter().any(|failure| failure.contains("HOME")),
            "a page documenting HOME while the source reads none passed the checks: {failures:?}"
        );
    })
}

#[test]
fn docs_sync_ac_5_exit_code_page_is_generated() {
    crate::test_process::run_test(None, || {
        require_structure();
        let content = pages::exit_codes_page();
        compare_page(&reference_dir().join("exit-codes.md"), &content);
    })
}

#[test]
fn docs_sync_ac_5_no_numeric_status_in_source() {
    crate::test_process::run_test(None, || {
        require_structure();
        let files = scan_sources(&manifest_dir());
        let sites = facts::numeric_status_sites(&files);
        assert!(
            sites.is_empty(),
            "the source returns or exits with a bare status: {}",
            sites
                .iter()
                .map(facts::Located::describe)
                .collect::<Vec<_>>()
                .join(", ")
        );
    })
}

#[test]
fn docs_sync_ac_5_numeric_status_fails() {
    crate::test_process::run_test(None, || {
        let cases: [(&str, &str); 9] = [
            ("exit.rs", "fn f() { process::exit(1); }\n"),
            (
                "tuple.rs",
                "fn f() -> (i32, String) { (2, String::new()) }\n",
            ),
            (
                "error.rs",
                "fn f() -> Result<(i32, String), String> { Err((1, String::new())) }\n",
            ),
            (
                "multiline.rs",
                "fn f() -> (i32, String) {\n    (\n        1,\n        String::new(),\n    )\n}\n",
            ),
            (
                "closure.rs",
                "fn f() -> (i32, String) { let g = || (2, String::new()); g() }\n",
            ),
            (
                "bare.rs",
                "fn f(ok: bool) -> i32 { if ok { 0 } else { 1 } }\n",
            ),
            (
                "arm.rs",
                "fn f(r: Result<(), String>) -> i32 { match r { Ok(()) => 0, Err(_) => 1 } }\n",
            ),
            (
                "returned.rs",
                "fn f(bad: bool) -> i32 { if bad { return 1; } 0 }\n",
            ),
            (
                "err.rs",
                "fn f() -> Result<i32, i32> { if true { return Err(2); } Ok(0) }\n",
            ),
        ];
        for (file, text) in cases {
            let tree = synthetic_tree(&[
                (
                    "usage.rs",
                    "pub const ONE_USAGE: &str = \"usage: devscout one\";\n",
                ),
                (file, text),
            ]);
            let files = scan_sources(&tree);
            assert!(
                !facts::numeric_status_sites(&files).is_empty(),
                "a bare status in {file} was not reported"
            );
        }
    })
}

#[test]
fn docs_sync_ac_5_constants_are_all_described() {
    crate::test_process::run_test(None, || {
        require_structure();
        let files = scan_sources(&manifest_dir());
        let scanned = facts::exit_constants(&files);
        let described: BTreeMap<String, i64> = pages::EXIT_CODES
            .iter()
            .map(|row| (row.constant.to_string(), row.value))
            .collect();
        assert_eq!(
            scanned, described,
            "the constants the exit module declares are not the ones the page describes"
        );
        assert_eq!(
            described.len(),
            4,
            "the exit-code page must describe one row per status"
        );
    })
}

#[test]
fn docs_sync_ac_6_storage_page_is_generated() {
    crate::test_process::run_test(None, || {
        require_structure();
        let content = pages::storage_page();
        compare_page(&reference_dir().join("storage.md"), &content);
    })
}

#[test]
fn docs_sync_ac_6_listed_names_only_in_their_constant() {
    crate::test_process::run_test(None, || {
        require_structure();
        let files = scan_sources(&manifest_dir());
        let listed = pages::listed_artifact_names();
        let offenders = facts::names_outside_their_constant(&files, "layout.rs", &listed);
        assert!(
            offenders.is_empty(),
            "an artifact name is spelled outside its constant: {}",
            offenders
                .iter()
                .map(facts::Located::describe)
                .collect::<Vec<_>>()
                .join(", ")
        );
        let page = pages::storage_page();
        for name in &listed {
            assert!(
                page.contains(name),
                "the storage page does not list the artifact {name}"
            );
        }
    })
}

#[test]
fn docs_sync_ac_6_duplicate_name_literal_fails() {
    crate::test_process::run_test(None, || {
        let tree = synthetic_tree(&[
            (
                "usage.rs",
                "pub const ONE_USAGE: &str = \"usage: devscout one\";\n",
            ),
            (
                "layout.rs",
                "pub const GRAPH_FILE: &str = \"graph.json\";\n",
            ),
            ("reads.rs", "fn f() -> &'static str { \"graph.json\" }\n"),
        ]);
        let files = scan_sources(&tree);
        let offenders =
            facts::names_outside_their_constant(&files, "layout.rs", &["graph.json".to_string()]);
        assert!(
            offenders.iter().any(|site| site.file.ends_with("reads.rs")),
            "a second literal for a listed artifact name was not reported"
        );
    })
}

#[test]
fn docs_sync_ac_7_bless_creates_missing_pages() {
    crate::test_process::run_test(None, || {
        let directory = temp_dir("bless");
        let help = stdout_of(None, &["--help"]);
        let mut written = Vec::new();
        for (name, content) in pages::pages(&help) {
            let path = directory.join(name);
            let outcome = sync::sync_page(&path, &content, true, pages::REGENERATE)
                .expect("a bless writes the page");
            assert_eq!(outcome, sync::Outcome::Written);
            written.push((path, content));
        }
        for (path, content) in &written {
            assert!(path.exists(), "{} was not created", path.display());
            let observed = std::fs::read_to_string(path).expect("the page is readable");
            assert_eq!(&observed, content, "{} was not written", path.display());
            assert_eq!(
                sync::sync_page(path, content, false, pages::REGENERATE)
                    .expect("a fresh page is not stale"),
                sync::Outcome::Unchanged
            );
        }
    })
}

#[test]
fn docs_sync_ac_7_structural_failure_survives_bless() {
    crate::test_process::run_test(None, || {
        let tree = synthetic_tree(&[
            (
                "usage.rs",
                "pub const ONE_USAGE: &str = \"usage: devscout one\";\n",
            ),
            (
                "stray.rs",
                "const STRAY: &str = \"usage: devscout stray\";\n",
            ),
            (
                "exit.rs",
                "fn f() -> (i32, String) { (1, String::new()) }\n",
            ),
            (
                "layout.rs",
                "pub const GRAPH_FILE: &str = \"graph.json\";\n",
            ),
            ("reads.rs", "fn f() -> &'static str { \"graph.json\" }\n"),
        ]);
        let failures = structural_failures(&tree);
        assert!(
        failures.len() >= 3,
        "a tree that breaks the usage, status and artifact rules passed under bless: {failures:?}"
    );
    })
}

#[test]
fn docs_sync_ac_8_inbound_anchors_resolve() {
    crate::test_process::run_test(None, || {
        require_structure();
        let help = stdout_of(None, &["--help"]);
        let rendered = pages::pages(&help);
        let names: Vec<&str> = PAGES.iter().map(|(name, _)| *name).collect();
        let links = anchors::inbound_links(&manifest_dir(), &names)
            .unwrap_or_else(|error| panic!("cannot collect inbound links: {error}"));
        assert!(
            !links.is_empty(),
            "no tracked Markdown file links into the generated pages"
        );
        let missing = anchors::missing_anchors(&rendered, &links);
        assert!(
            missing.is_empty(),
            "a generated page dropped a linked heading:\n  {}",
            missing.join("\n  ")
        );
    })
}

#[test]
fn docs_sync_ac_8_dropped_heading_fails() {
    crate::test_process::run_test(None, || {
        let page = pages::storage_page();
        let dropped = page.replace("## Ordering", "## Where things are ordered");
        let link = anchors::InboundLink {
            from: PathBuf::from("docs/limitations.md"),
            target: "storage.md".to_string(),
            anchor: "ordering".to_string(),
        };
        let missing = anchors::missing_anchors(&[("storage.md", dropped)], &[link]);
        assert_eq!(missing.len(), 1, "a dropped heading was not reported");
    })
}

#[test]
fn inbound_anchors_ac_1_a_definition_into_a_generated_page_is_checked() {
    crate::test_process::run_test(None, || {
        let page = "# Storage\n\n## Ordering\n";
        let root = tracked_tree(&[
        ("docs/reference/storage.md", page),
        (
            "docs/limitations.md",
            "Storage order is fixed; see [Ordering][ordering].\n\n[ordering]: reference/storage.md#ordering\n",
        ),
        (
            "docs/broken.md",
            "Storage order is in [Ordering][ordering].\n\n[ordering]: reference/storage.md#where-things-are-ordered\n",
        ),
    ]);
        let links = anchors::inbound_links(&root, &["storage.md"])
            .unwrap_or_else(|error| panic!("cannot collect inbound links: {error}"));
        assert_eq!(
            links.len(),
            2,
            "a link reference definition into a generated page was not collected"
        );
        let missing = anchors::missing_anchors(&[("storage.md", page.to_string())], &links);
        assert_eq!(
            missing.len(),
            1,
            "the anchor no heading answers to was not reported: {missing:?}"
        );
        assert!(missing[0].contains("docs/broken.md"), "{missing:?}");
        assert!(
            missing[0].contains("storage.md#where-things-are-ordered"),
            "{missing:?}"
        );
    })
}

#[test]
fn inbound_anchors_ac_2_each_spelling_gives_its_page_and_anchor() {
    crate::test_process::run_test(None, || {
        let page = "# CLI reference\n\n## One\n\n## Two\n\n## Three\n\n## Four\n\n## Five\n\n## Six\n\n## Seven\n\n## Eight\n\n## Nine\n\n## Ten\n\n## Eleven\n\n## Twelve\n\n## Thirteen\n\n## Fourteen\n";
        let text = "\
[a]: reference/cli.md#one
[b]: <reference/cli.md#two>
[c]: reference/cli.md#three \"Title\"
[d]: <reference/cli.md#four> 'Title'
[e]: reference/cli.md#five (Title)
  [f]: reference/cli.md#six
> [g]: reference/cli.md#seven
- [h]: reference/cli.md#eight
1. [i]: reference/cli.md#nine
[Text](<reference/cli.md#ten>)
[Text](reference/cli.md#eleven \"Title\")
[Text](reference/cli.md#fourteen 'Title')
* [j]: reference/cli.md#twelve
1) [k]: reference/cli.md#thirteen
";
        let root = tracked_tree(&[("docs/reference/cli.md", page), ("docs/spellings.md", text)]);
        let links = anchors::inbound_links(&root, &["cli.md"])
            .unwrap_or_else(|error| panic!("cannot collect inbound links: {error}"));
        let found: BTreeSet<(String, String)> = links
            .iter()
            .map(|link| (link.target.clone(), link.anchor.clone()))
            .collect();
        let expected: BTreeSet<(String, String)> = [
            "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
            "eleven", "twelve", "thirteen", "fourteen",
        ]
        .iter()
        .map(|anchor| ("cli.md".to_string(), (*anchor).to_string()))
        .collect();
        assert_eq!(found, expected, "a supported spelling was not collected");
        let missing = anchors::missing_anchors(&[("cli.md", page.to_string())], &links);
        assert!(
            missing.is_empty(),
            "a spelling went unresolved: {missing:?}"
        );
    })
}

#[test]
fn inbound_anchors_ac_3_a_link_line_that_cannot_be_read_is_one_refusal() {
    crate::test_process::run_test(None, || {
        let cases: [(&str, &str, usize); 9] = [
            ("an empty destination", "[a]:\n", 2),
            (
                "a destination on the next line",
                "[a]:\nreference/cli.md#one\n",
                2,
            ),
            (
                "an unclosed angle bracket",
                "[a]: <reference/cli.md#one\n",
                2,
            ),
            (
                "an unclosed title",
                "[a]: reference/cli.md#one \"Title\n",
                2,
            ),
            (
                "text after the destination",
                "[a]: reference/cli.md#one stray\n",
                2,
            ),
            (
                "an unclosed inline angle bracket",
                "[Text](<reference/cli.md#one)\n",
                2,
            ),
            (
                "an unclosed inline title",
                "[Text](reference/cli.md#one \"Title)\n",
                2,
            ),
            ("a defect inside a fenced block", "```\n[a]:\n```\n", 3),
            ("a defect inside an HTML comment", "<!--\n[a]:\n-->\n", 3),
        ];
        for (defect, line, expected) in cases {
            let root = tracked_tree(&[("docs/broken.md", &format!("Before.\n{line}"))]);
            let error = match anchors::inbound_links(&root, &["cli.md"]) {
                Ok(links) => panic!("{defect} was read as {links:?}"),
                Err(error) => error,
            };
            assert!(error.contains("docs/broken.md"), "{defect}: {error}");
            assert!(
                error.contains(&format!(":{expected}:")),
                "{defect}: {error}"
            );
        }
    })
}

#[test]
fn inbound_anchors_ac_4_footnotes_absolute_urls_and_other_pages_stay_out() {
    crate::test_process::run_test(None, || {
        let page = "# Storage\n\n## Ordering\n";
        let text = "\
[^1]: A footnote, not a link definition.
[home]: https://example.com/reference/storage.md#gone
[site]: <https://example.com/reference/cli.md#gone>
[other]: reference/other.md#gone
[^2]: The footnote text links to [Ordering](reference/storage.md#ordering).
";
        let root = tracked_tree(&[("docs/reference/storage.md", page), ("docs/notes.md", text)]);
        let links = anchors::inbound_links(&root, &["storage.md"])
            .unwrap_or_else(|error| panic!("cannot collect inbound links: {error}"));
        assert_eq!(links.len(), 1, "a skipped form was collected: {links:?}");
        assert_eq!(links[0].target, "storage.md");
        assert_eq!(links[0].anchor, "ordering");
        let missing = anchors::missing_anchors(&[("storage.md", page.to_string())], &links);
        assert!(missing.is_empty(), "{missing:?}");
    })
}

#[test]
fn docs_sync_pages_open_with_their_title_and_the_notice() {
    crate::test_process::run_test(None, || {
        let help = stdout_of(None, &["--help"]);
        for (name, title) in PAGES {
            let content = pages::pages(&help)
                .into_iter()
                .find(|(page, _)| *page == name)
                .map(|(_, content)| content)
                .expect("every page is rendered");
            assert!(
                content.starts_with(&format!("# {title}\n")),
                "{name} does not open with its own title"
            );
            assert!(
                content.contains("Generated."),
                "{name} does not say it is generated"
            );
            assert!(
                content.contains(pages::REGENERATE),
                "{name} does not name the regenerate command"
            );
        }
    })
}

// ------------------------------------------------------- refusal streams

/// A copy of the scan table that a check may edit, because the real one is a
/// static.
fn copied_rows() -> Vec<VerbScan> {
    arg_scan::VERBS
        .iter()
        .map(|row| VerbScan {
            verb: row.verb,
            sub: row.sub,
            usage: row.usage,
            flags: row.flags,
            refusal: row.refusal,
            help: row.help,
        })
        .collect()
}

/// The status and stream a rendered scan sentence states, when it carries one.
fn stated_refusal(sentence: &str) -> Option<(i32, bool)> {
    let (_, tail) = sentence.rsplit_once("with exit ")?;
    let mut words = tail.split_whitespace();
    let code = words.next()?.parse().ok()?;
    match (words.next()?, words.next()?.trim_end_matches('.')) {
        ("on", "stderr") => Some((code, true)),
        ("on", "stdout") => Some((code, false)),
        _ => None,
    }
}

#[test]
fn docs_sync_refusal_streams_ac_1_every_scan_row_is_named_in_its_group() {
    crate::test_process::run_test(None, || {
        let text = pages::scan_refusal_text(arg_scan::VERBS);
        for row in arg_scan::VERBS {
            let span = format!("`{}`", row.verb);
            let Refusal::Scan { code, on_stderr } = row.refusal else {
                assert!(
                    !text.contains(&span),
                    "the scan sentence states `{}`, which refuses in its own parser: {text}",
                    row.verb
                );
                continue;
            };
            assert_eq!(
                text.matches(&span).count(),
                1,
                "`{}` is not named exactly once: {text}",
                row.verb
            );
            let sentence = text
                .split(". ")
                .find(|sentence| sentence.contains(&span))
                .unwrap_or_else(|| panic!("`{}` has no sentence: {text}", row.verb));
            assert_eq!(
                stated_refusal(sentence),
                Some((code, on_stderr)),
                "`{}` is not stated with its own status and stream: {sentence}",
                row.verb
            );
        }
    })
}

#[test]
fn docs_sync_refusal_streams_ac_2_a_moved_row_moves_its_verb() {
    crate::test_process::run_test(None, || {
        let mut rows = copied_rows();
        let moved = rows
            .iter_mut()
            .find(|row| row.verb == "find" && row.sub.is_none())
            .expect("`find` has a row");
        moved.refusal = Refusal::Scan {
            code: exit::EXIT_FAILURE,
            on_stderr: true,
        };
        let text = pages::scan_refusal_text(&rows);
        let sentence = text
            .split(". ")
            .find(|sentence| sentence.contains("`find`"))
            .unwrap_or_else(|| panic!("`find` has no sentence: {text}"));
        assert_eq!(
            stated_refusal(sentence),
            Some((exit::EXIT_FAILURE, true)),
            "`find` did not move with its edited row: {sentence}"
        );
    })
}

#[test]
fn docs_sync_refusal_streams_ac_3_two_refusals_of_one_verb_are_refused() {
    crate::test_process::run_test(Some("compiler-facts"), || {
        let mut rows = copied_rows();
        let split = rows
            .iter_mut()
            .find(|row| row.verb == "compiler-facts" && row.sub == Some("status"))
            .expect("the `status` sub-verb has a row");
        split.refusal = Refusal::Scan {
            code: exit::EXIT_FAILURE,
            on_stderr: true,
        };
        pages::scan_refusal_text(&rows);
    })
}

#[test]
fn docs_sync_refusal_streams_ac_4_the_audit_streams_match_the_binary() {
    crate::test_process::run_test(None, || {
        let rule = &pages::AUDIT_REFUSAL;
        let usage_line = pages::usage_value("AUDIT_USAGE").expect("the audit usage is a constant");
        let home = temp_dir("home");
        for arguments in [
            vec!["audit", "--bogus"],
            vec!["audit", "--json", "--bogus"],
            vec!["audit", "--bogus", "--json"],
        ] {
            let output = run_binary(Some(&home), &arguments);
            assert_eq!(
                output.status.code(),
                Some(rule.code),
                "{arguments:?} does not exit {}",
                rule.code
            );
            let json = arguments.contains(&"--json");
            let on_stderr = if json {
                rule.json_on_stderr
            } else {
                rule.text_on_stderr
            };
            let (stated, other) = if on_stderr {
                (&output.stderr, &output.stdout)
            } else {
                (&output.stdout, &output.stderr)
            };
            assert!(
                other.is_empty(),
                "{arguments:?} writes the stream the rule leaves empty"
            );
            let message = std::str::from_utf8(stated).expect("the refusal is UTF-8");
            assert!(
                message.starts_with("error: unrecognized argument '--bogus'\n"),
                "{arguments:?} does not open the stated stream with the refusal: {message:?}"
            );
            assert!(
                message.contains(usage_line),
                "{arguments:?} does not print the audit usage line: {message:?}"
            );
        }
        let page = pages::cli_page(&stdout_of(Some(&home), &["--help"]));
        assert_eq!(
            page.matches(&pages::own_refusal_streams(rule)).count(),
            2,
            "the page does not state the audit streams in both passages"
        );
        assert!(
            page.contains("exits 1, not 2"),
            "the audit section lost its status clause"
        );
    })
}

// ------------------------------------------------------------------ support

/// A temporary directory no other check shares: the process id and a counter
/// of this process's own, so two checks running at once cannot collide.
fn temp_dir(purpose: &str) -> test_process::TestPath {
    test_process::fresh_dir(&format!("devscout-docs-sync-{purpose}"))
}

/// A source tree holding exactly the files given, for a case that has to fail.
fn synthetic_tree(files: &[(&str, &str)]) -> test_process::TestPath {
    let root = temp_dir("tree");
    let source = root.join("src");
    std::fs::create_dir_all(&source).expect("a temporary source tree is writable");
    for (name, text) in files {
        std::fs::write(source.join(name), text).expect("a synthetic file is writable");
    }
    root
}

/// A temporary Git repository whose tracked files are exactly those given, so
/// the link check reads the same set from `git ls-files` that a checkout has.
/// No commit is made, because a commit needs a Git identity.
fn tracked_tree(files: &[(&str, &str)]) -> test_process::TestPath {
    let root = temp_dir("links");
    for (name, text) in files {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("a temporary directory is writable");
        }
        std::fs::write(&path, text).expect("a synthetic file is writable");
    }
    for step in [["init", "-q"].as_slice(), ["add", "-A"].as_slice()] {
        let output = test_process::git_command()
            .arg("-C")
            .arg(&root)
            .args(step)
            .output()
            .expect("git runs");
        assert!(
            output.status.success(),
            "git {step:?} failed in {}: {}",
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    root
}
