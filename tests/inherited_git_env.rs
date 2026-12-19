//! A test start reads and writes only its own fixture when the caller
//! inherited `GIT_` names, and the source tree admits no start outside the
//! shared helper.

mod test_process;

use std::collections::BTreeMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use serde_json::Value;

const CHILD_ROOT: &str = "SCOUT_INHERITED_GIT_ENV_ROOT";
const CHILD_FIRST: &str = "inherited_git_env_ac_3_child";
const CHILD_MAP: &str = "inherited_git_env_ac_4_child";

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-inherited-git-{prefix}")))
        .canonicalize()
        .expect("canonicalize temp dir")
}

fn git(dir: &Path, args: &[&str]) -> Output {
    test_process::git_command()
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("git must run")
}

fn git_text(dir: &Path, args: &[&str]) -> String {
    let output = git(dir, args);
    assert!(
        output.status.success(),
        "git {args:?} failed in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("git output is utf-8")
        .trim()
        .to_string()
}

/// A repository with one commit, built through the helper, and its head.
fn committed_repo(dir: &Path, marker: &str) -> String {
    fs::create_dir_all(dir).expect("create repo dir");
    git_text(dir, &["init", "-q"]);
    git_text(dir, &["config", "user.email", "fixture@example.invalid"]);
    git_text(dir, &["config", "user.name", "fixture"]);
    fs::write(dir.join(format!("{marker}.txt")), format!("{marker}\n")).expect("write marker");
    git_text(dir, &["add", "."]);
    git_text(dir, &["commit", "-q", "-m", marker]);
    git_text(dir, &["rev-parse", "HEAD"])
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).expect("read snapshot dir") {
            let entry = entry.expect("snapshot entry");
            let path = entry.path();
            if entry.file_type().expect("entry type").is_dir() {
                pending.push(path);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .expect("snapshot path is under the root")
                    .to_path_buf();
                files.insert(relative, fs::read(&path).expect("read snapshot file"));
            }
        }
    }
    files
}

fn last_env<'a>(command: &'a test_process::TestCommand, name: &OsStr) -> Option<Option<&'a OsStr>> {
    command
        .get_envs()
        .filter(|(key, _)| *key == name)
        .last()
        .map(|(_, value)| value)
}

fn start_call(argument: &str) -> String {
    format!("let command = {}::new({argument});", "Command")
}

fn scan_one(source: &str) -> Vec<String> {
    let sources = [("src/example.rs".to_string(), source.as_bytes().to_vec())];
    scan_sources(&sources, &[])
}

#[test]
fn inherited_git_env_ac_1_the_helper_cleans_every_git_name() {
    crate::test_process::run_test(None, || {
        let mut vars: Vec<(OsString, OsString)> = vec![
            ("GIT_DIR".into(), "/decoy/.git".into()),
            ("GIT_INDEX_FILE".into(), "/decoy/.git/index".into()),
            ("GIT_WORK_TREE".into(), "/decoy".into()),
            ("GIT_CONFIG_PARAMETERS".into(), "'a.b'='c'".into()),
            ("GIT_UNRECOGNIZED_NAME".into(), "1".into()),
            ("PATH".into(), "/bin".into()),
        ];
        #[cfg(unix)]
        let binary_name = {
            use std::os::unix::ffi::OsStringExt;
            let name = OsString::from_vec(b"GIT_\xff".to_vec());
            vars.push((name.clone(), "1".into()));
            name
        };

        let command = test_process::clean_command_from("git", &vars);
        for name in [
            "GIT_DIR",
            "GIT_INDEX_FILE",
            "GIT_WORK_TREE",
            "GIT_CONFIG_PARAMETERS",
            "GIT_UNRECOGNIZED_NAME",
        ] {
            assert_eq!(
                last_env(&command, OsStr::new(name)),
                Some(None),
                "{name} is not removed"
            );
        }
        #[cfg(unix)]
        assert_eq!(
            last_env(&command, &binary_name),
            Some(None),
            "a non-utf-8 GIT_ name is not removed"
        );
        assert_eq!(
            last_env(&command, OsStr::new("PATH")),
            None,
            "a name outside GIT_ stays inherited"
        );
        for (name, value) in [
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_AUTHOR_NAME", test_process::FIXTURE_NAME),
            ("GIT_AUTHOR_EMAIL", test_process::FIXTURE_EMAIL),
            ("GIT_COMMITTER_NAME", test_process::FIXTURE_NAME),
            ("GIT_COMMITTER_EMAIL", test_process::FIXTURE_EMAIL),
        ] {
            assert_eq!(
                last_env(&command, OsStr::new(name)),
                Some(Some(OsStr::new(value))),
                "{name} carries the wrong value"
            );
        }

        let mut later = test_process::clean_command_from("git", &vars);
        later
            .env("GIT_INDEX_FILE", "/fixture/index")
            .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00+00:00");
        assert_eq!(
            last_env(&later, OsStr::new("GIT_INDEX_FILE")),
            Some(Some(OsStr::new("/fixture/index"))),
            "a value set after the helper does not win"
        );
        assert_eq!(
            last_env(&later, OsStr::new("GIT_AUTHOR_DATE")),
            Some(Some(OsStr::new("2026-01-01T00:00:00+00:00"))),
            "a value set after the helper does not win"
        );
    })
}

#[test]
fn inherited_git_env_ac_2_the_scan_refuses_each_unlisted_form() {
    crate::test_process::run_test(None, || {
        let cases: Vec<(String, String)> = vec![
            (
                "a raw Git start".to_string(),
                format!("fn f() {{\n    {}\n}}", start_call("\"git\"")),
            ),
            (
                "a devscout start".to_string(),
                format!(
                    "fn f() {{\n    {}\n}}",
                    start_call("env!(\"CARGO_BIN_EXE_devscout\")")
                ),
            ),
            (
                "a program variable".to_string(),
                format!("fn f() {{\n    {}\n}}", start_call("program")),
            ),
            (
                "a start without an argument list".to_string(),
                format!("fn f() {{\n    {};\n}}", ["Command", "::new"].concat()),
            ),
            (
                "an argument list without its close".to_string(),
                format!("fn f() {{\n    {}(", ["Command", "::new"].concat()),
            ),
            (
                "a start across lines".to_string(),
                format!(
                    "fn f() {{\n    {}(\n        \"git\"\n    )\n}}",
                    ["Command", "::new"].concat()
                ),
            ),
        ];
        for (label, source) in cases {
            let problems = scan_one(&source);
            assert_eq!(problems.len(), 1, "{label}: {problems:?}");
            assert!(
                problems[0].contains("src/example.rs:2"),
                "{label} names no file and line: {}",
                problems[0]
            );
        }

        let aliased = "use std::process::Command as Spawn;\n";
        let problems = scan_one(aliased);
        assert_eq!(problems.len(), 1, "an aliased import is not refused");
        assert!(
            problems[0].contains("aliased"),
            "the alias refusal reads {problems:?}"
        );

        let non_utf8 = [("src/example.rs".to_string(), vec![0xff, 0xfe, b'\n'])];
        let problems = scan_sources(&non_utf8, &[]);
        assert_eq!(problems.len(), 1, "a non-utf-8 source is not refused");
        assert!(
            problems[0].contains("not UTF-8"),
            "the source refusal reads {problems:?}"
        );

        let empty = [("src/example.rs".to_string(), b"fn f() {}\n".to_vec())];
        let problems = scan_sources(&empty, &[]);
        assert_eq!(problems.len(), 1, "a tree with no start is not refused");
        assert!(
            problems[0].contains("no start"),
            "the empty-tree refusal reads {problems:?}"
        );
    })
}

#[test]
fn test_temp_cleanup_ac_2_owned_command_names_are_not_raw_starts() {
    let sources = [
        (HELPER_FILE.to_string(), start_call("program").into_bytes()),
        (
            "tests/example.rs".to_string(),
            b"use test_process::TestCommand as Owned; let owned = TestCommand::new(clean_command(program));".to_vec(),
        ),
    ];
    assert!(scan_sources(&sources, &[]).is_empty());
    let mixed = "use process::{TestCommand as Owned, Command as Raw};";
    assert!(scan_one(mixed)
        .iter()
        .any(|problem| problem.contains("aliased Command import")));
}

#[test]
fn inherited_git_env_ac_2_a_bad_list_entry_is_refused() {
    crate::test_process::run_test(None, || {
        let source = [(
            "src/example.rs".to_string(),
            start_call("\"git\"").into_bytes(),
        )];
        let malformed = [AllowedStart {
            file: "",
            program: "\"git\"",
            count: 1,
            kind: StartKind::NoGit,
            reason: "malformed entry",
        }];
        let problems = scan_sources(&source, &malformed);
        assert!(
            problems.iter().any(|problem| problem.contains("malformed")),
            "a malformed entry is not refused: {problems:?}"
        );

        let wrong_count = [AllowedStart {
            file: "src/example.rs",
            program: "\"git\"",
            count: 2,
            kind: StartKind::Product,
            reason: "count mismatch",
        }];
        let problems = scan_sources(&source, &wrong_count);
        assert_eq!(problems.len(), 1, "a count mismatch is not refused");
        assert!(
            problems[0].contains("closed list says 2"),
            "the count refusal reads {problems:?}"
        );
    })
}

#[test]
fn inherited_git_env_ac_2_the_tree_has_no_unlisted_start() {
    crate::test_process::run_test(None, || {
        let sources = tree_sources();
        assert!(sources.len() > 100, "the scan read too few sources");
        let problems = scan_sources(&sources, ALLOWED_STARTS);
        assert!(
            problems.is_empty(),
            "the tree holds a start outside the helper:\n{}",
            problems.join("\n")
        );
    })
}

#[test]
fn inherited_git_env_ac_3_the_decoy_repository_is_not_written() {
    crate::test_process::run_test(None, || {
        let base = temp_dir("decoy-first");
        let decoy = base.join("decoy");
        let decoy_head = committed_repo(&decoy, "decoy");
        let git_dir = decoy.join(".git");
        let before = snapshot(&git_dir);

        let child = test_process::clean_command(std::env::current_exe().expect("test executable"))
            .args([CHILD_FIRST, "--exact", "--nocapture", "--test-threads=1"])
            .env("GIT_DIR", &git_dir)
            .env("GIT_INDEX_FILE", git_dir.join("index"))
            .env("GIT_WORK_TREE", &decoy)
            .env(CHILD_ROOT, &base)
            .stdin(Stdio::null())
            .output()
            .expect("start the child test");
        let after = snapshot(&git_dir);

        assert!(
            child.status.success(),
            "the child failed: {}",
            String::from_utf8_lossy(&child.stderr)
        );
        assert_eq!(
            before, after,
            "a test start wrote into the decoy repository"
        );

        let fixture = PathBuf::from(
            fs::read_to_string(base.join("fixture-path"))
                .expect("the child names its fixture")
                .trim(),
        );
        let recorded = fs::read_to_string(base.join("fixture-head"))
            .expect("the child names its commit")
            .trim()
            .to_string();
        assert_ne!(recorded, decoy_head, "the fixture shares the decoy head");
        assert_eq!(
            git_text(&fixture, &["rev-parse", "HEAD"]),
            recorded,
            "the fixture repository does not hold the commit"
        );
    })
}

#[test]
fn inherited_git_env_ac_4_the_binary_under_test_reads_its_fixture() {
    crate::test_process::run_test(None, || {
        let base = temp_dir("decoy-map");
        let decoy = base.join("decoy");
        let decoy_head = committed_repo(&decoy, "decoy");
        let git_dir = decoy.join(".git");

        let child = test_process::clean_command(std::env::current_exe().expect("test executable"))
            .args([CHILD_MAP, "--exact", "--nocapture", "--test-threads=1"])
            .env("GIT_DIR", &git_dir)
            .env("GIT_INDEX_FILE", git_dir.join("index"))
            .env("GIT_WORK_TREE", &decoy)
            .env(CHILD_ROOT, &base)
            .stdin(Stdio::null())
            .output()
            .expect("start the child test");
        assert!(
            child.status.success(),
            "the child failed: {}",
            String::from_utf8_lossy(&child.stderr)
        );

        let fixture = PathBuf::from(
            fs::read_to_string(base.join("fixture-path"))
                .expect("the child names its fixture")
                .trim(),
        );
        let fixture_head = fs::read_to_string(base.join("fixture-head"))
            .expect("the child names its commit")
            .trim()
            .to_string();
        assert_ne!(
            fixture_head, decoy_head,
            "the fixture shares the decoy head"
        );

        let graph_path = devscout_rs::graph::graph_json_path(&fixture).unwrap();
        let graph: Value =
            serde_json::from_slice(&fs::read(&graph_path).expect("read the persisted graph"))
                .expect("the graph is JSON");
        assert_eq!(
            graph["built_at_head"],
            Value::String(fixture_head),
            "the graph records the decoy head"
        );
    })
}

#[test]
fn inherited_git_env_ac_3_child() {
    crate::test_process::run_test(None, || {
        let Some(root) = env::var_os(CHILD_ROOT) else {
            return;
        };
        let base = PathBuf::from(root);
        let fixture = base.join("fixture");
        let head = committed_repo(&fixture, "fixture");
        fs::write(
            base.join("fixture-path"),
            fixture.to_str().expect("utf-8 path"),
        )
        .expect("write the fixture path");
        fs::write(base.join("fixture-head"), head).expect("write the fixture head");
    })
}

#[test]
fn inherited_git_env_ac_4_child() {
    crate::test_process::run_test(None, || {
        let Some(root) = env::var_os(CHILD_ROOT) else {
            return;
        };
        let base = PathBuf::from(root);
        let fixture = base.join("fixture");
        let home = base.join("home");
        fs::create_dir_all(&home).expect("create home dir");
        let head = committed_repo(&fixture, "fixture");

        let run = |args: &[&str]| {
            test_process::devscout_command()
                .args(args)
                .current_dir(&fixture)
                .env("HOME", &home)
                .env("SCOUT_REGISTRY", home.join("repos.json"))
                .env("SCOUT_CONTENT_DB", home.join("content.db"))
                .stdin(Stdio::null())
                .output()
                .expect("devscout must run")
        };
        let init = run(&["init", "--no-hooks", "--no-map"]);
        assert!(init.status.success(), "init failed: {init:?}");
        let map = run(&["map", "."]);
        assert!(map.status.success(), "map failed: {map:?}");

        fs::write(
            base.join("fixture-path"),
            fixture.to_str().expect("utf-8 path"),
        )
        .expect("write the fixture path");
        fs::write(base.join("fixture-head"), head).expect("write the fixture head");
    })
}

/// The start kind an entry admits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StartKind {
    /// Product code that starts Git or the fact engine outside the tests.
    Product,
    /// A start that clears its whole environment before it sets a value.
    EnvClear,
    /// A literal program that runs no Git.
    NoGit,
}

impl StartKind {
    fn label(self) -> &'static str {
        match self {
            StartKind::Product => "product",
            StartKind::EnvClear => "env-clear",
            StartKind::NoGit => "no-git",
        }
    }
}

/// One admitted start: its file, its program expression, its exact count and
/// why it is admitted.
struct AllowedStart {
    file: &'static str,
    program: &'static str,
    count: usize,
    kind: StartKind,
    reason: &'static str,
}

const ALLOWED_STARTS: &[AllowedStart] = &[
    AllowedStart {
        file: "src/store/guard/git.rs",
        program: "\"git\"",
        count: 1,
        kind: StartKind::Product,
        reason: "product admission query removes inherited repository and index redirection",
    },
    AllowedStart {
        file: "src/manifest.rs",
        program: "\"git\"",
        count: 1,
        kind: StartKind::Product,
        reason: "product read of HEAD",
    },
    AllowedStart {
        file: "src/walk/ignored.rs",
        program: "\"git\"",
        count: 2,
        kind: StartKind::Product,
        reason: "product reads of the ignored set and dependency ignore policy",
    },
    AllowedStart {
        file: "src/freshness/status.rs",
        program: "\"git\"",
        count: 1,
        kind: StartKind::Product,
        reason: "product status read that honors an inherited index",
    },
    AllowedStart {
        file: "src/freshness/status_index.rs",
        program: "\"git\"",
        count: 1,
        kind: StartKind::Product,
        reason: "product status read on a private index copy",
    },
    AllowedStart {
        file: "src/cli/compiler_facts.rs",
        program: "engine",
        count: 1,
        kind: StartKind::Product,
        reason: "product start of the compiler-facts engine",
    },
    AllowedStart {
        file: "tests/ts_parity_rerun.rs",
        program: "\"sh\"",
        count: 1,
        kind: StartKind::EnvClear,
        reason: "a shell run that clears its environment first",
    },
    AllowedStart {
        file: "tests/private_status_index.rs",
        program: "std::env::current_exe().unwrap()",
        count: 1,
        kind: StartKind::EnvClear,
        reason: "a child test run that clears its environment first",
    },
    AllowedStart {
        file: "src/atomic_file/tests.rs",
        program: "exe",
        count: 1,
        kind: StartKind::EnvClear,
        reason: "a child test run that clears its environment first",
    },
    AllowedStart {
        file: "tests/comment_hygiene.rs",
        program: "\"python3\"",
        count: 1,
        kind: StartKind::NoGit,
        reason: "the hygiene script reads no repository",
    },
    AllowedStart {
        file: "tests/ignored_output.rs",
        program: "\"sh\"",
        count: 1,
        kind: StartKind::NoGit,
        reason: "locates the git program and runs no repository read",
    },
    AllowedStart {
        file: "tests/index_freshness.rs",
        program: "\"sh\"",
        count: 1,
        kind: StartKind::NoGit,
        reason: "locates the git program and runs no repository read",
    },
    AllowedStart {
        file: "tests/index_freshness_hook.rs",
        program: "\"sh\"",
        count: 1,
        kind: StartKind::NoGit,
        reason: "locates the git program and runs no repository read",
    },
    AllowedStart {
        file: "tests/index_freshness_validation.rs",
        program: "\"sh\"",
        count: 2,
        kind: StartKind::NoGit,
        reason: "locates the git program and runs no repository read",
    },
    AllowedStart {
        file: "tests/private_status_index.rs",
        program: "\"sh\"",
        count: 1,
        kind: StartKind::NoGit,
        reason: "locates the git program and runs no repository read",
    },
    AllowedStart {
        file: "tests/support/mod.rs",
        program: "\"sh\"",
        count: 1,
        kind: StartKind::NoGit,
        reason: "locates the git program and runs no repository read",
    },
];

/// The file whose own start builds every other start.
const HELPER_FILE: &str = "src/test_process.rs";

fn tree_sources() -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sources = Vec::new();
    for directory in ["src", "tests"] {
        collect_sources(&root.join(directory), root, &mut sources);
    }
    sources.sort_by(|left, right| left.0.cmp(&right.0));
    sources
}

fn collect_sources(directory: &Path, root: &Path, sources: &mut Vec<(String, Vec<u8>)>) {
    let entries = fs::read_dir(directory).expect("read source directory");
    for entry in entries {
        let entry = entry.expect("source entry");
        let path = entry.path();
        let file_type = entry.file_type().expect("source entry type");
        if file_type.is_dir() {
            collect_sources(&path, root, sources);
        } else if path.extension() == Some(OsStr::new("rs")) {
            let relative = path
                .strip_prefix(root)
                .expect("source path is under the root")
                .to_string_lossy()
                .replace('\\', "/");
            sources.push((relative, fs::read(&path).expect("read source file")));
        }
    }
}

fn scan_sources(sources: &[(String, Vec<u8>)], allowed: &[AllowedStart]) -> Vec<String> {
    let mut problems = Vec::new();
    for entry in allowed {
        let mut missing = Vec::new();
        if entry.file.is_empty() || !entry.file.ends_with(".rs") {
            missing.push("file");
        }
        if entry.program.trim().is_empty() {
            missing.push("program");
        }
        if entry.count == 0 {
            missing.push("count");
        }
        if !missing.is_empty() {
            problems.push(format!(
                "closed list entry for {:?} is malformed: {}",
                entry.file,
                missing.join(", ")
            ));
        }
    }

    let needle = ["Command", "::new"].concat();
    let mut starts: Vec<FoundStart> = Vec::new();
    let mut occurrences = 0usize;
    for (file, bytes) in sources {
        let Ok(text) = std::str::from_utf8(bytes) else {
            problems.push(format!("{file}: source is not UTF-8"));
            continue;
        };
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("use ")
                && trimmed.match_indices("Command as ").any(|(at, _)| {
                    !trimmed[..at]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
                })
            {
                problems.push(format!(
                    "{file}:{}: an aliased Command import hides a start",
                    index + 1
                ));
            }
        }
        let mut cursor = 0;
        while let Some(offset) = text[cursor..].find(&needle) {
            let at = cursor + offset;
            cursor = at + needle.len();
            if text[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                continue;
            }
            occurrences += 1;
            let line = text[..at].matches('\n').count() + 1;
            let mut open = at + needle.len();
            while let Some(character) = text[open..].chars().next() {
                if character.is_whitespace() {
                    open += character.len_utf8();
                } else {
                    break;
                }
            }
            if text[open..].chars().next() != Some('(') {
                problems.push(format!("{file}:{line}: {needle} without an argument list"));
                continue;
            }
            let mut depth = 0usize;
            let mut close = None;
            for (index, character) in text[open..].char_indices() {
                match character {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(open + index);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(close) = close else {
                problems.push(format!(
                    "{file}:{line}: an argument list without its closing `)`"
                ));
                continue;
            };
            let program = text[open + 1..close]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            starts.push(FoundStart {
                file: file.clone(),
                line,
                program,
            });
        }
    }

    if occurrences == 0 && problems.is_empty() {
        problems.push("no start was found: the scan cannot see the tree it guards".into());
    }

    for entry in allowed {
        let found = starts
            .iter()
            .filter(|start| start.file == entry.file && start.program == entry.program)
            .count();
        if found != entry.count {
            problems.push(format!(
                "{}: {} {} start(s), the closed list says {} ({}, {})",
                entry.file,
                found,
                entry.program,
                entry.count,
                entry.kind.label(),
                entry.reason
            ));
        }
    }

    for start in &starts {
        if start.file == HELPER_FILE {
            continue;
        }
        let listed = allowed.iter().any(|entry| {
            entry.file == start.file.as_str() && entry.program == start.program.as_str()
        });
        if !listed {
            problems.push(format!(
                "{}:{}: `{}` start outside the helper",
                start.file, start.line, start.program
            ));
        }
    }

    problems
}

struct FoundStart {
    file: String,
    line: usize,
    program: String,
}
