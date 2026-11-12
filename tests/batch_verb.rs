//! The `batch` verb against two mapped fixture repositories, one C# and one
//! TypeScript.
//!
//! The oracle for every answer is the single call: each record must hold the
//! exit status, stdout and stderr that `devscout <argv>` gives from the same
//! directory with the same environment. SAFETY: every spawned process gets
//! `HOME`, `SCOUT_REGISTRY` and `SCOUT_CONTENT_DB` pointed at a fresh temp dir,
//! and `SCOUT_EXPERIMENTAL` and `SCOUT_TELEMETRY` are set or removed
//! explicitly, so the operator's settings and shell never reach the run.

mod test_process;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use test_process::TestCommand;

use serde_json::Value;

const BATCH_USAGE: &str = "usage: devscout batch < lines.jsonl\n       each line is a JSON array of arguments for find, refs, read, impact or tests\n";
const OFF: &str = "error: `batch` is Experimental; set SCOUT_EXPERIMENTAL=batch to turn it on\n";
const MALFORMED: &str = "error: SCOUT_EXPERIMENTAL must be a comma-separated list of \
lowercase names, for example SCOUT_EXPERIMENTAL=at\n";
const RECORD_KEYS: [&str; 6] = ["schema_version", "line", "argv", "exit", "stdout", "stderr"];

// A loaded machine can take many seconds to start a process; the bound only
// turns a missing answer into a failure rather than a hang.
const WAIT: Duration = Duration::from_secs(180);

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-batch-{prefix}")))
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

// A commit without `git commit`, which repository policy reserves for the
// operator. The freshness check needs a HEAD to compare the index with.
fn bootstrap_initial_commit(dir: &Path) {
    const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
    let output = test_process::git_command()
        .args(["commit-tree", EMPTY_TREE, "-m", "init"])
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

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create copy target");
    for entry in fs::read_dir(from).expect("read fixture dir") {
        let entry = entry.expect("fixture entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("fixture entry type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("copy fixture file");
        }
    }
}

fn fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(path)
}

fn argv(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_string()).collect()
}

fn input_of(lines: &[Vec<String>]) -> String {
    lines
        .iter()
        .map(|line| format!("{}\n", serde_json::to_string(line).unwrap()))
        .collect()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("output is UTF-8")
}

fn records_of(out: &Output) -> Vec<Value> {
    text(&out.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).expect("each stdout line is one JSON record"))
        .collect()
}

/// Two mapped repositories side by side, `cs` and `ts`, registered in one
/// scratch home.
struct Workspace {
    home: test_process::TestPath,
    cs: test_process::TestPath,
    ts: test_process::TestPath,
    path: Option<String>,
}

impl Workspace {
    fn build(prefix: &str) -> Workspace {
        let base = temp_dir(prefix);
        let home = base.join("home");
        fs::create_dir_all(&home).expect("create home dir");
        let cs = base.join("cs");
        let ts = base.join("ts");
        copy_tree(&fixture("conformance/csharp"), &cs);
        copy_tree(&fixture("batch-verb/csharp"), &cs);
        copy_tree(&fixture("conformance/typescript"), &ts);
        let workspace = Workspace {
            home,
            cs,
            ts,
            path: None,
        };
        for root in [&workspace.cs, &workspace.ts] {
            run_git(root, &["init", "-q", "."]);
            bootstrap_initial_commit(root);
            let init = workspace.single(root, &argv(&["init", "--no-hooks", "--no-map"]));
            assert!(init.status.success(), "init failed: {init:?}");
            let map = workspace.single(root, &argv(&["map", "."]));
            assert!(map.status.success(), "map failed: {map:?}");
        }
        workspace
    }

    fn command(&self, cwd: &Path) -> TestCommand {
        let mut command = test_process::devscout_command();
        command
            .current_dir(cwd)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .env_remove("SCOUT_EXPERIMENTAL")
            .env_remove("SCOUT_TELEMETRY");
        if let Some(path) = &self.path {
            command.env("PATH", path);
        }
        command
    }

    fn single(&self, cwd: &Path, args: &[String]) -> Output {
        self.command(cwd)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .expect("devscout must run")
    }

    fn batch_command(&self, cwd: &Path, experimental: Option<&str>, args: &[&str]) -> TestCommand {
        let mut command = self.command(cwd);
        command.arg("batch").args(args);
        if let Some(value) = experimental {
            command.env("SCOUT_EXPERIMENTAL", value);
        }
        command
    }

    fn batch(&self, cwd: &Path, input: &[u8]) -> Output {
        run_with_input(self.batch_command(cwd, Some("batch"), &[]), input)
    }
}

fn run_with_input(mut command: TestCommand, input: &[u8]) -> Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("devscout must start");
    let mut stdin = child.stdin.take().expect("piped stdin");
    let input = input.to_vec();
    // A child that stops reading closes the pipe; the write error is the
    // child's business, and its output still tells what it did.
    let writer = thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let out = child.wait_with_output().expect("devscout must finish");
    writer.join().expect("stdin writer");
    out
}

// Waits for a child whose stdin stays open: a child that reads its stdin
// never finishes, and the bound fails the test instead of hanging it.
fn wait_with_open_stdin(mut command: TestCommand) -> Output {
    let child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("devscout must start");
    test_process::wait_with_output_deadline(child, WAIT)
}

#[test]
fn batch_verb_ac_1_the_switch_and_the_arguments_decide_before_any_stdin_read() {
    crate::test_process::run_test(None, || {
        let ws = Workspace::build("switch");
        let line = input_of(&[argv(&["refs", "InMemoryCatalogStore"])]);

        for value in [None, Some(""), Some("at"), Some("future-name")] {
            let out = wait_with_open_stdin(ws.batch_command(&ws.cs, value, &[]));
            assert_eq!(out.status.code(), Some(1), "{value:?}: {out:?}");
            assert_eq!(text(&out.stdout), OFF, "{value:?}");
            assert_eq!(text(&out.stderr), "", "{value:?}");
            let out = run_with_input(ws.batch_command(&ws.cs, value, &[]), line.as_bytes());
            assert_eq!(text(&out.stdout), OFF, "no record comes out: {value:?}");
        }

        for value in ["Batch", "at,,batch", "batch x", "batch,"] {
            let out = wait_with_open_stdin(ws.batch_command(&ws.cs, Some(value), &[]));
            assert_eq!(out.status.code(), Some(1), "{value}: {out:?}");
            assert_eq!(text(&out.stdout), MALFORMED, "{value}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt as _;
            let mut command = ws.batch_command(&ws.cs, None, &[]);
            command.env(
                "SCOUT_EXPERIMENTAL",
                std::ffi::OsString::from_vec(vec![b'b', 0xff]),
            );
            let out = wait_with_open_stdin(command);
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            assert_eq!(text(&out.stdout), MALFORMED);
        }

        for value in ["batch", "at,batch", "batch,future-name"] {
            let out = run_with_input(ws.batch_command(&ws.cs, Some(value), &[]), line.as_bytes());
            assert_eq!(out.status.code(), Some(0), "{value}: {out:?}");
            let records = records_of(&out);
            assert_eq!(records.len(), 1, "{value}");
            assert_eq!(records[0]["exit"], 0, "{value}");
        }

        let out = wait_with_open_stdin(ws.batch_command(&ws.cs, Some("batch"), &["extra"]));
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert_eq!(text(&out.stdout), BATCH_USAGE);

        for help in ["--help", "-h"] {
            let out = wait_with_open_stdin(ws.batch_command(&ws.cs, None, &[help]));
            assert_eq!(out.status.code(), Some(0), "{help}: {out:?}");
            assert_eq!(text(&out.stdout), BATCH_USAGE, "{help}");
        }

        let out = ws.batch(&ws.cs, b"");
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(text(&out.stdout), "");
        assert_eq!(text(&out.stderr), "");
    })
}

// Every line the oracle runs. The C# root is the starting directory; the
// TypeScript root is reached through `-C`.
fn oracle_lines() -> Vec<Vec<String>> {
    let mut lines: Vec<Vec<String>> = vec![
        argv(&["find", "InMemoryCatalogStore"]),
        argv(&["find", "Zzqx"]),
        argv(&["find", "CountItemz"]),
        argv(&["find", "Catalog", "--resources"]),
        argv(&["find", "Catalog", "--json"]),
        argv(&["find", "--help"]),
        argv(&["find"]),
    ];
    let symbols = [
        "InMemoryCatalogStore",
        "AddItem",
        "Pending",
        "CatalogController",
        "CountItems",
        "NoSuchThing",
        "CountItemz",
    ];
    for verb in ["refs", "read", "impact", "tests"] {
        for symbol in symbols {
            lines.push(argv(&[verb, symbol]));
            lines.push(argv(&[verb, symbol, "--json"]));
            lines.push(argv(&[verb, symbol, "--compact"]));
        }
        for ambiguous in ["CatalogController", "CountItems"] {
            lines.push(argv(&[verb, ambiguous, "--pick", "1"]));
            lines.push(argv(&[verb, ambiguous, "--pick", "all"]));
            lines.push(argv(&[verb, ambiguous, "--pick", "all", "--json"]));
            lines.push(argv(&[verb, ambiguous, "--pick", "9"]));
        }
        lines.push(argv(&[verb, "--help"]));
        lines.push(argv(&[verb, "InMemoryCatalogStore", "--bogus"]));
        lines.push(argv(&[verb]));
        lines.push(argv(&[verb, "InMemoryCatalogStore", "--no-guess"]));
    }
    lines.extend([
        argv(&["refs", "InMemoryCatalogStore", "--out", "--all"]),
        argv(&["impact", "InMemoryCatalogStore.cs"]),
        argv(&["impact", "Admin/CatalogController.cs", "--json"]),
        argv(&["impact", "InMemoryCatalogStore", "--hops", "1"]),
        argv(&["-C", "../ts", "refs", "CatalogItem"]),
        argv(&["-C", "../ts", "refs", "CatalogItem", "--json"]),
        argv(&["-C", "../ts", "read", "CatalogBadge", "--compact"]),
        argv(&["-C", "../ts", "impact", "catalogTypes.ts"]),
        argv(&["-C", "../ts", "tests", "CatalogItem"]),
        argv(&["-C", "../ts", "find", "CatalogBadge"]),
        argv(&["-C", "../ts", "refs", "NoSuchThing"]),
        argv(&["-C", "nowhere", "refs", "CatalogItem"]),
        argv(&["refs", "InMemoryCatalogStore"]),
    ]);
    lines
}

#[test]
fn batch_verb_ac_2_each_record_is_byte_identical_to_its_single_call() {
    crate::test_process::run_test(None, || {
        let ws = Workspace::build("oracle");
        let changed = ws.ts.join("catalogTypes.ts");
        let mut body = fs::read_to_string(&changed).expect("read fixture file");
        body.push_str("\nexport const catalogVersion = 2;\n");
        fs::write(&changed, body).expect("change a mapped file");

        let lines = oracle_lines();
        let out = ws.batch(&ws.cs, input_of(&lines).as_bytes());
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(text(&out.stderr), "");
        let records = records_of(&out);
        assert_eq!(records.len(), lines.len());

        let mut outcomes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut find_exits = BTreeSet::new();
        for (line, record) in lines.iter().zip(&records) {
            let single = ws.single(&ws.cs, line);
            assert_eq!(
                record["exit"].as_i64(),
                single.status.code().map(i64::from),
                "{line:?}"
            );
            assert_eq!(
                record["stdout"].as_str().unwrap(),
                text(&single.stdout),
                "{line:?}"
            );
            assert_eq!(
                record["stderr"].as_str().unwrap(),
                text(&single.stderr),
                "{line:?}"
            );

            let verb = line[0].as_str();
            if verb == "find" {
                find_exits.insert(single.status.code());
            }
            if line.iter().any(|a| a == "--json") {
                if let Ok(answer) = serde_json::from_str::<Value>(&text(&single.stdout)) {
                    if let Some(outcome) = answer["outcome"].as_str() {
                        outcomes
                            .entry(verb.to_string())
                            .or_default()
                            .insert(outcome.to_string());
                    }
                }
            }
        }

        let all = ["ambiguous", "fallback-advised", "hit", "zero-hit"];
        for verb in ["refs", "read", "impact"] {
            let want: BTreeSet<String> = all.iter().map(|o| (*o).to_string()).collect();
            assert_eq!(outcomes.get(verb), Some(&want), "{verb}");
        }
        let want: BTreeSet<String> = ["ambiguous", "fallback-advised", "hit"]
            .iter()
            .map(|o| (*o).to_string())
            .collect();
        assert_eq!(outcomes.get("tests"), Some(&want));
        assert!(find_exits.contains(&Some(0)) && find_exits.contains(&Some(3)));

        let stderr_of = |args: &[&str]| {
            let at = lines.iter().position(|l| *l == argv(args)).unwrap();
            records[at]["stderr"].as_str().unwrap().to_string()
        };
        assert!(
            stderr_of(&["-C", "../ts", "refs", "CatalogItem"]).contains("is stale"),
            "the changed root carries the stale warning"
        );
        assert!(stderr_of(&["refs", "CountItemz"]).contains("did you mean:"));
        assert!(stderr_of(&["find", "CountItemz"]).contains("zero hits"));
    })
}

#[test]
fn batch_verb_ac_3_each_record_has_its_keys_in_order_and_is_flushed_per_line() {
    crate::test_process::run_test(None, || {
        let ws = Workspace::build("shape");
        let out = ws.batch(
        &ws.cs,
        b"[\"refs\",\"InMemoryCatalogStore\"]\n{}\r\n  [\"refs\", \"NoSuchThing\"] \r\n[\"map\"]",
    );
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let raw = text(&out.stdout);
        let raw_lines: Vec<&str> = raw.lines().collect();
        assert_eq!(raw_lines.len(), 4, "{raw}");
        for (n, raw_line) in raw_lines.iter().enumerate() {
            assert!(
                raw_line.starts_with(&format!(
                    "{{\"schema_version\":1,\"line\":{},\"argv\":",
                    n + 1
                )),
                "{raw_line}"
            );
            let mut from = 0;
            for key in RECORD_KEYS {
                let at = raw_line[from..]
                    .find(&format!("\"{key}\":"))
                    .unwrap_or_else(|| panic!("{key} after the key before it: {raw_line}"));
                from += at + key.len();
            }
            let record: Value = serde_json::from_str(raw_line).unwrap();
            let keys: Vec<&String> = record.as_object().unwrap().keys().collect();
            assert_eq!(keys.len(), RECORD_KEYS.len(), "{raw_line}");
        }
        let records = records_of(&out);
        assert_eq!(
            records[0]["argv"],
            serde_json::json!(["refs", "InMemoryCatalogStore"])
        );
        assert_eq!(records[0]["exit"], 0);
        assert_eq!(records[1]["argv"], Value::Null);
        assert_eq!(
            records[2]["argv"],
            serde_json::json!(["refs", "NoSuchThing"])
        );
        assert_eq!(records[2]["exit"], 3);
        assert_eq!(records[3]["argv"], serde_json::json!(["map"]));
        assert_eq!(records[3]["exit"], 2);

        let mut child = ws
            .batch_command(&ws.cs, Some("batch"), &[])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("devscout must start");
        let mut stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, receive) = mpsc::channel();
        let reader = thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if send.send(line.expect("read a record")).is_err() {
                    return;
                }
            }
        });
        for (n, symbol) in ["InMemoryCatalogStore", "AddItem", "NoSuchThing"]
            .iter()
            .enumerate()
        {
            writeln!(stdin, "[\"refs\",\"{symbol}\"]").unwrap();
            stdin.flush().unwrap();
            let record = receive
                .recv_timeout(WAIT)
                .expect("the record arrives while stdin stays open");
            let record: Value = serde_json::from_str(&record).unwrap();
            assert_eq!(record["line"], n + 1);
            assert_eq!(record["argv"][1], *symbol);
        }
        drop(stdin);
        assert!(child.wait().unwrap().success());
        reader.join().unwrap();
    })
}

// Every tree a refused line could change if it ran: the index under the Git
// directory, the root's own `.scout`, the registry and the telemetry log.
fn snapshot(ws: &Workspace, root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, into: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, into);
            } else {
                into.insert(path.clone(), fs::read(&path).unwrap_or_default());
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(&root.join(".git").join("scout"), &mut files);
    walk(&root.join(".scout"), &mut files);
    let registry = ws.home.join("repos.json");
    files.insert(
        registry.as_path().to_path_buf(),
        fs::read(&registry).unwrap_or_default(),
    );
    files
}

#[test]
fn batch_verb_ac_4_malformed_lines_and_other_verbs_get_the_usage_record() {
    crate::test_process::run_test(None, || {
        let ws = Workspace::build("refused");
        let malformed: [&[u8]; 8] = [
            b"[\"refs\",",
            b"{}",
            b"5",
            b"[]",
            b"[\"refs\",5]",
            b"",
            b"[\"refs\",\"\xff\"]",
            b"[\"refs\",\"A\"][\"refs\",\"B\"]",
        ];
        let refused = [
            "at",
            "map",
            "init",
            "clear",
            "batch",
            "noop",
            "help",
            "--version",
            "export",
            "unknown",
        ];
        let valid = b"[\"refs\",\"InMemoryCatalogStore\"]\n";

        let mut input = Vec::new();
        let mut expected_argv = Vec::new();
        for line in malformed {
            input.extend_from_slice(line);
            input.push(b'\n');
            input.extend_from_slice(valid);
            expected_argv.push(Value::Null);
        }
        for verb in refused {
            for line in [vec![verb], vec!["-C", ".", verb]] {
                input.extend_from_slice(serde_json::to_string(&line).unwrap().as_bytes());
                input.push(b'\n');
                input.extend_from_slice(valid);
                expected_argv.push(serde_json::json!(line));
            }
        }

        let before = snapshot(&ws, &ws.cs);
        let mut command = ws.batch_command(&ws.cs, Some("batch"), &[]);
        command.env("SCOUT_TELEMETRY", "1");
        let out = run_with_input(command, &input);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let records = records_of(&out);
        assert_eq!(records.len(), expected_argv.len() * 2);
        for (n, pair) in records.chunks(2).enumerate() {
            let (usage, answer) = (&pair[0], &pair[1]);
            assert_eq!(usage["argv"], expected_argv[n], "{usage}");
            assert_eq!(usage["exit"], 2, "{usage}");
            assert_eq!(usage["stdout"], BATCH_USAGE, "{usage}");
            assert_eq!(usage["stderr"], "", "{usage}");
            assert_eq!(
                answer["exit"], 0,
                "the line after a refused one still answers: {answer}"
            );
        }

        // Only the refused lines this time, so no answered line writes telemetry.
        let mut only_refused = Vec::new();
        for verb in ["map", "clear", "init"] {
            for line in [vec![verb], vec![verb, "--all"], vec!["-C", ".", verb, "."]] {
                only_refused.extend_from_slice(serde_json::to_string(&line).unwrap().as_bytes());
                only_refused.push(b'\n');
            }
        }
        let before_refused = snapshot(&ws, &ws.cs);
        let mut command = ws.batch_command(&ws.cs, Some("batch"), &[]);
        command.env("SCOUT_TELEMETRY", "1");
        let out = run_with_input(command, &only_refused);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert!(records_of(&out).iter().all(|r| r["exit"] == 2));
        assert_eq!(snapshot(&ws, &ws.cs), before_refused);
        assert!(!before.is_empty());
    })
}

// A `git` first on `PATH` that counts its `status` runs, then hands every
// call to the real `git`.
fn counting_git(dir: &Path, count: &Path) -> String {
    let real = env::var_os("PATH")
        .map(|path| env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .map(|dir| dir.join("git"))
        .find(|candidate| candidate.is_file())
        .expect("git on PATH");
    let script = dir.join("git");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\nfor arg in \"$@\"; do\n  if [ \"$arg\" = status ]; then\n    echo status >> '{}'\n    break\n  fi\ndone\nexec '{}' \"$@\"\n",
            count.display(),
            real.display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let rest = env::var("PATH").unwrap_or_default();
    format!("{}:{rest}", dir.display())
}

#[cfg(unix)]
#[test]
fn batch_verb_ac_5_each_root_pays_one_git_status() {
    crate::test_process::run_test(None, || {
        let mut ws = Workspace::build("loads");
        let wrapper = ws.home.join("bin");
        fs::create_dir_all(&wrapper).unwrap();
        let count = ws.home.join("status-count");
        ws.path = Some(counting_git(&wrapper, &count));

        let lines = [
            argv(&["refs", "InMemoryCatalogStore"]),
            argv(&["refs", "InMemoryCatalogStore", "--no-guess"]),
            argv(&["read", "CatalogController"]),
            argv(&["impact", "InMemoryCatalogStore.cs"]),
            argv(&["tests", "InMemoryCatalogStore"]),
            argv(&["find", "Catalog"]),
            argv(&["refs", "CountItemz"]),
            argv(&["-C", "../ts", "refs", "CatalogItem"]),
            argv(&["-C", "../ts", "find", "CatalogBadge"]),
            argv(&["-C", "../ts", "refs", "NoSuchThing"]),
        ];
        let out = ws.batch(&ws.cs, input_of(&lines).as_bytes());
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(records_of(&out).len(), lines.len());
        let status_runs = fs::read_to_string(&count).unwrap_or_default();
        assert_eq!(status_runs.lines().count(), 2, "{status_runs}");

        fs::remove_file(&count).unwrap();
        let single = ws.single(&ws.cs, &lines[0]);
        assert!(single.status.success(), "{single:?}");
        let status_runs = fs::read_to_string(&count).unwrap_or_default();
        assert_eq!(status_runs.lines().count(), 1, "a single call pays one too");
    })
}

// The fields of each telemetry event a comparison can hold equal: everything
// but the time stamp, the elapsed time and the answer size.
fn events(root: &Path) -> Vec<(String, String, String, u64)> {
    let log = root
        .join(".git")
        .join("scout")
        .join("log")
        .join("queries.jsonl");
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|line| {
            let event: Value = serde_json::from_str(line).unwrap();
            (
                event["verb"].as_str().unwrap().to_string(),
                event["seed"].as_str().unwrap().to_string(),
                event["outcome"].as_str().unwrap().to_string(),
                event["candidate_count"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn batch_verb_ac_6_a_batch_writes_the_events_of_its_single_calls() {
    crate::test_process::run_test(None, || {
        let ws = Workspace::build("telemetry");
        let lines = [
            argv(&["refs", "InMemoryCatalogStore"]),
            argv(&["read", "CatalogController"]),
            argv(&["impact", "CountItems", "--json"]),
            argv(&["tests", "NoSuchThing"]),
            argv(&["find", "Catalog"]),
            argv(&["refs", "AddItem", "--pick", "all"]),
            argv(&["refs", "--bogus"]),
            argv(&["refs"]),
            argv(&["map"]),
            argv(&["-C", "../ts", "refs", "CatalogItem"]),
        ];
        let log_of = |root: &Path| {
            root.join(".git")
                .join("scout")
                .join("log")
                .join("queries.jsonl")
        };
        for root in [&ws.cs, &ws.ts] {
            let _ = fs::remove_file(log_of(root));
        }

        for line in &lines {
            if line[0] == "map" {
                continue;
            }
            let mut command = ws.command(&ws.cs);
            command
                .args(line)
                .env("SCOUT_TELEMETRY", "1")
                .stdin(Stdio::null());
            command.output().expect("devscout must run");
        }
        let single = (events(&ws.cs), events(&ws.ts));
        for root in [&ws.cs, &ws.ts] {
            let _ = fs::remove_file(log_of(root));
        }

        let mut command = ws.batch_command(&ws.cs, Some("batch"), &[]);
        command.env("SCOUT_TELEMETRY", "1");
        let out = run_with_input(command, input_of(&lines).as_bytes());
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let batch = (events(&ws.cs), events(&ws.ts));

        assert_eq!(batch, single);
        assert_eq!(single.0.len(), 6, "one event per answered line: {single:?}");
        assert_eq!(single.1.len(), 1);
    })
}
