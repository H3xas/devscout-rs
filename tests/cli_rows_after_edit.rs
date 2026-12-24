//! Answers from an index that a file has moved away from: a recorded caller
//! stays in the answer at its recorded line, the row says that the file
//! changed, and no row shows text that the index cannot vouch for.

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use std::io::{BufRead, BufReader, Write};
use std::process::{Output, Stdio};

use fixture::{stdout_of, Fixture};
use serde_json::Value;

const MARK: &str = "(file changed since map)";
const FILES: &[(&str, &str)] = &[
    (
        "src/Service.cs",
        "namespace App;\npublic interface IService { void Run(); }\npublic class Service : IService\n{\n    public void Run() { }\n    public void Stop() { }\n}\n",
    ),
    (
        "src/Caller.cs",
        "namespace App;\npublic class Caller\n{\n    public void Go(Service s) { s.Run(); }\n}\n",
    ),
    (
        "src/Other.cs",
        "namespace App;\npublic class Other\n{\n    public void Go(Service s) { s.Stop(); }\n    public void Via(IService i) { i.Run(); }\n}\n",
    ),
];
const CALLER: &str = "src/Caller.cs";

fn mapped(prefix: &str) -> Fixture {
    Fixture::mapped(prefix, FILES).0
}

fn insert_above(fx: &Fixture, rel: &str) {
    let text = fx.read(rel);
    fx.write(rel, &format!("// one\n// two\n// three\n{text}"));
}

fn answer(fx: &Fixture, args: &[&str], code: i32) -> String {
    let out = fx.run(args);
    assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
    stdout_of(&out)
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("not JSON ({e}): {text}"))
}

#[test]
fn rows_after_edit_ac_3_moved_call() {
    crate::test_process::run_test(None, || {
        let fx = mapped("edit-moved");
        let fresh = answer(&fx, &["refs", "Service.Run"], 0);
        assert!(
            fresh.contains("src/Caller.cs:4  uses-member  public void Go"),
            "{fresh}"
        );
        insert_above(&fx, CALLER);

        for verb in ["refs", "read"] {
            let text = answer(&fx, &[verb, "Service.Run"], 0);
            assert!(text.contains("1 inbound (showing 1)"), "{text}");
            assert!(
                text.contains(&format!("src/Caller.cs:4  uses-member  {MARK}")),
                "{text}"
            );
            let compact = answer(&fx, &[verb, "Service.Run", "--compact"], 0);
            assert!(compact.contains("src/Caller.cs:4s"), "{compact}");
            let json = json_of(&answer(&fx, &[verb, "Service.Run", "--json"], 0));
            let row = &json["members"][0]["inbound"]["uses-member"]["rows"][0];
            assert_eq!(row["stale"], true, "{json}");
            assert_eq!(row["line"], 4, "{json}");
            assert!(row.get("source").is_none(), "{json}");
        }
        let raw = answer(&fx, &["refs", "Service.Run", "--json"], 0);
        assert!(raw.contains("\"stale\":true}"), "the key is last: {raw}");

        let map = fx.run(&["map", "."]);
        assert!(map.status.success(), "{map:?}");
        let mapped = answer(&fx, &["refs", "Service.Run"], 0);
        assert!(mapped.contains("src/Caller.cs:7  uses-member  public void Go"));
        assert!(!mapped.contains(MARK), "{mapped}");
    })
}

#[test]
fn rows_after_edit_ac_3_removed_call_and_deleted_file() {
    crate::test_process::run_test(None, || {
        let fx = mapped("edit-removed");
        fx.write(
            CALLER,
            "namespace App;\npublic class Caller\n{\n    public void Go() { }\n}\n",
        );
        let row = format!("src/Caller.cs:4  uses-member  {MARK}");
        let text = answer(&fx, &["refs", "Service.Run"], 0);
        assert!(text.contains(&row), "{text}");
        fx.remove(CALLER);
        let text = answer(&fx, &["refs", "Service.Run"], 0);
        assert!(text.contains(&row), "{text}");
    })
}

#[test]
fn rows_after_edit_ac_3_interface_callers() {
    crate::test_process::run_test(None, || {
        let wiring = "namespace App;\npublic class Registry { }\npublic class Wiring\n{\n    public void Configure(Registry registry) { registry.AddScoped<IService, Service>(); }\n}\n";
        let mut files = FILES.to_vec();
        files.push(("src/Wiring.cs", wiring));
        let (fx, _) = Fixture::mapped("edit-interface", &files);
        insert_above(&fx, "src/Other.cs");
        let text = answer(&fx, &["refs", "Service.Run"], 0);
        assert!(
            text.contains(&format!("src/Other.cs:5  possible uses-member  {MARK}")),
            "{text}"
        );
    })
}

#[test]
fn rows_after_edit_ac_3_picked_candidate() {
    crate::test_process::run_test(None, || {
        let twin = |space: &str| {
            format!("namespace {space};\npublic class Order\n{{\n    public void Close() {{ }}\n}}\npublic class Use\n{{\n    public void Go(Order o) {{ o.Close(); }}\n}}\n")
        };
        let (fx, _) = Fixture::mapped(
            "edit-pick",
            &[("src/P.cs", &twin("P")), ("src/Q.cs", &twin("Q"))],
        );
        insert_above(&fx, "src/P.cs");
        insert_above(&fx, "src/Q.cs");
        let refusal = answer(&fx, &["refs", "Order.Close"], 1);
        assert!(refusal.contains("2 candidates"), "{refusal}");
        for (pick, file) in [("1", "src/P.cs"), ("2", "src/Q.cs")] {
            let text = answer(&fx, &["refs", "Order.Close", "--pick", pick], 0);
            assert!(
                text.contains(&format!("{file}:8  uses-member  {MARK}")),
                "{text}"
            );
        }
        let all = answer(&fx, &["refs", "Order.Close", "--pick", "all"], 0);
        for file in ["src/P.cs", "src/Q.cs"] {
            let site = format!("def: {file}:4  {MARK}\n");
            let row = format!("{file}:8  uses-member  {MARK}");
            assert!(all.contains(&site) && all.contains(&row), "{all}");
        }
        assert_eq!(all.matches(MARK).count(), 6, "{all}");
    })
}

fn batch(fx: &Fixture, lines: &str) -> Vec<Value> {
    let mut child = fx
        .devscout_in(&fx.root)
        .arg("batch")
        .env("SCOUT_EXPERIMENTAL", "batch")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(lines.as_bytes())
        .unwrap();
    let out: Output = child.wait_with_output().unwrap();
    stdout_of(&out).lines().map(json_of).collect()
}

#[test]
fn rows_after_edit_ac_3_every_batch_line() {
    crate::test_process::run_test(None, || {
        let fx = mapped("edit-batch");
        insert_above(&fx, CALLER);
        let line = "[\"refs\",\"Service.Run\"]\n";
        let records = batch(&fx, &line.repeat(3));
        assert_eq!(records.len(), 3);
        let single = answer(&fx, &["refs", "Service.Run"], 0);
        for record in records {
            assert_eq!(record["exit"], 0, "{record}");
            assert_eq!(record["stdout"].as_str().unwrap(), single, "{record}");
        }
    })
}

#[test]
fn rows_after_edit_ac_3_without_git() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::empty("edit-plain");
        std::fs::remove_dir_all(fx.root.join(".git")).unwrap();
        for (rel, body) in FILES {
            fx.write(rel, body);
        }
        let init = fx.run(&["init", "--no-hooks"]);
        assert!(init.status.success(), "{init:?}");
        insert_above(&fx, CALLER);
        let text = answer(&fx, &["refs", "Service.Run"], 0);
        assert!(
            text.contains(&format!("src/Caller.cs:4  uses-member  {MARK}")),
            "{text}"
        );
    })
}

// The name of this filter cannot be restated for Git, so no `status` runs.
#[test]
fn rows_after_edit_ac_3_without_a_git_status() {
    crate::test_process::run_test(None, || {
        let fx = mapped("rows-no-status");
        fixture::git(&fx.root, &["config", "filter.a=b.clean", "run"]);
        insert_above(&fx, CALLER);
        let answer = json_of(&answer(&fx, &["refs", "Service.Run", "--json"], 0));
        assert_eq!(answer["freshness"]["reason"], "git-unavailable");
        let row = &answer["members"][0]["inbound"]["uses-member"]["rows"][0];
        assert_eq!(row["stale"], true, "{answer}");
    })
}

#[test]
fn rows_after_edit_ac_4_type_rows_find_and_read() {
    crate::test_process::run_test(None, || {
        let fx = mapped("edit-text");
        insert_above(&fx, CALLER);
        let refs = answer(&fx, &["refs", "Service"], 0);
        assert!(
            refs.contains(&format!("src/Caller.cs:4  uses-type  {MARK}")),
            "{refs}"
        );
        assert!(
            refs.contains("src/Other.cs:4  uses-type  public void Go"),
            "an unchanged file keeps its text: {refs}"
        );
        let find = answer(&fx, &["find", "Caller"], 0);
        assert!(find.contains(&format!("src/Caller.cs:2  {MARK}")), "{find}");

        let read = answer(&fx, &["read", "Caller"], 0);
        assert!(
            read.contains(&format!("def: src/Caller.cs:2-5  {MARK}\ninbound:")),
            "a moved declaration shows no body: {read}"
        );
        let json = json_of(&answer(&fx, &["read", "Caller", "--json"], 0));
        assert_eq!(json["span"]["source"], "", "{json}");
        assert_eq!(json["span"]["stale"], true, "{json}");
        assert_eq!(json["span"]["endLine"], 5, "{json}");

        fx.write(CALLER, &format!("{}// after\n", FILES[1].1));
        let read = answer(&fx, &["read", "Caller"], 0);
        assert!(
            read.contains(&format!(
                "def: src/Caller.cs:2-5  {MARK}\npublic class Caller\n{{"
            )),
            "a declaration still at its line shows its body: {read}"
        );
    })
}

#[test]
fn rows_after_edit_ac_4_answer_line() {
    crate::test_process::run_test(None, || {
        const LINE: &str = "index is stale: 1 file changed since map; rebuild with devscout map";
        let fx = mapped("edit-line");
        let calls: [&[&str]; 6] = [
            &["find", "Service"],
            &["refs", "Service"],
            &["refs", "Service", "--compact"],
            &["read", "Service"],
            &["impact", "Service"],
            &["tests", "Service"],
        ];
        for args in calls {
            let text = answer(&fx, args, 0);
            assert!(!text.contains("index is stale"), "{args:?}: {text}");
        }
        insert_above(&fx, CALLER);
        for args in calls {
            let text = answer(&fx, args, 0);
            let lines: Vec<&str> = text.lines().collect();
            let at = lines.iter().position(|line| *line == LINE);
            let at = at.unwrap_or_else(|| panic!("{args:?}: {text}"));
            let mut after = lines[at + 1..].iter();
            assert!(
                after.all(|l| l.starts_with("index coverage: ") || l.starts_with("next: ")),
                "{args:?}: {text}"
            );
        }
        let json = json_of(&answer(&fx, &["refs", "Service", "--json"], 0));
        assert_eq!(json["freshness"]["state"], "stale");
        assert_eq!(json["freshness"]["changedFiles"], 1);
    })
}

// A repository, and a folder without Git, over the same files.
fn both(prefix: &str, files: &[(&str, &str)]) -> [Fixture; 2] {
    let (repository, _) = Fixture::mapped(prefix, files);
    let plain = Fixture::empty(&format!("{prefix}-plain"));
    std::fs::remove_dir_all(plain.root.join(".git")).unwrap();
    for (rel, body) in files {
        plain.write(rel, body);
    }
    let init = plain.run(&["init", "--no-hooks"]);
    assert!(init.status.success(), "{init:?}");
    [repository, plain]
}

#[test]
fn rows_after_edit_ac_4_file_rows_of_find() {
    crate::test_process::run_test(None, || {
        for fx in both("edit-find", FILES) {
            let row = "src/Caller.cs:2: ";
            let fresh = answer(&fx, &["find", "Caller"], 0);
            let recorded = fresh.lines().find(|line| line.starts_with(row));
            let recorded = recorded.unwrap_or_else(|| panic!("{fresh}"));
            assert!(!fresh.contains(MARK), "{fresh}");

            insert_above(&fx, CALLER);
            let text = answer(&fx, &["find", "Caller"], 0);
            assert!(text.contains(&format!("\n{recorded}  {MARK}")), "{text}");
            fx.remove(CALLER);
            let text = answer(&fx, &["find", "Caller"], 0);
            assert!(text.contains(&format!("\n{recorded}  {MARK}")), "{text}");
            let other = answer(&fx, &["find", "Other"], 0);
            assert!(!other.contains(MARK), "an unchanged file: {other}");
        }
    })
}

#[test]
fn rows_after_edit_ac_4_declaring_sites() {
    let part = |member: &str| {
        format!("namespace App;\npublic partial class Split\n{{\n    void {member}() {{ }}\n}}\n")
    };
    crate::test_process::run_test(None, || {
        let (one, two) = (part("One"), part("Two"));
        let mut files = FILES.to_vec();
        files.extend([("src/One.cs", one.as_str()), ("src/Two.cs", two.as_str())]);
        for fx in both("edit-sites", &files) {
            for args in [&["read", "Service.Run"][..], &["refs", "Split"]] {
                assert!(!answer(&fx, args, 0).contains(MARK), "{args:?}");
            }
            insert_above(&fx, "src/Service.cs");
            insert_above(&fx, "src/Two.cs");

            let site = format!("def: src/Service.cs:5  {MARK}\n");
            for verb in ["refs", "read"] {
                for args in [
                    &[verb, "Service.Run"][..],
                    &[verb, "Service.Run", "--compact"],
                ] {
                    let text = answer(&fx, args, 0);
                    assert!(text.contains(&site), "{args:?}: {text}");
                }
                let raw = answer(&fx, &[verb, "Service.Run", "--json"], 0);
                assert!(
                    raw.contains(r#""sites":[{"file":"src/Service.cs","line":5,"stale":true}]"#),
                    "{raw}"
                );
                let split = answer(&fx, &[verb, "Split"], 0);
                assert!(
                    split.contains(&format!("src/Two.cs:2  {MARK}\n")),
                    "{split}"
                );
                assert_eq!(split.matches(MARK).count(), 1, "{split}");
            }
        }
    })
}

#[test]
fn rows_after_edit_ac_4_ambiguous_candidates() {
    let twin = |space: &str| {
        format!("namespace {space};\npublic class Order\n{{\n    public void Close() {{ }}\n}}\n")
    };
    crate::test_process::run_test(None, || {
        let (p, q) = (twin("P"), twin("Q"));
        for fx in both("edit-refusal", &[("src/P.cs", &p), ("src/Q.cs", &q)]) {
            let seeds = ["Order", "Order.Close"];
            let fresh = seeds.map(|seed| answer(&fx, &["refs", seed], 1));
            insert_above(&fx, "src/Q.cs");
            for (seed, fresh) in seeds.iter().zip(&fresh) {
                assert!(!fresh.contains(MARK), "{fresh}");
                let row = fresh.lines().find(|line| line.contains("src/Q.cs"));
                let row = format!("{}  {MARK}", row.unwrap());
                for verb in ["refs", "read", "impact", "tests"] {
                    let text = answer(&fx, &[verb, seed], 1);
                    assert!(text.lines().any(|line| line == row), "{verb}: {text}");
                    assert_eq!(text.matches(MARK).count(), 1, "{verb}: {text}");

                    let json = json_of(&answer(&fx, &[verb, seed, "--json"], 1));
                    let rows = json["candidates"].as_array().unwrap();
                    let marks: Vec<_> = rows.iter().map(|row| row.get("stale")).collect();
                    assert_eq!(marks, [None, Some(&Value::Bool(true))], "{verb}: {json}");

                    let all = fx.run(&[verb, seed, "--pick", "all"]);
                    let all = stdout_of(&all);
                    assert!(
                        all.lines()
                            .any(|line| line.contains("src/Q.cs") && line.ends_with(MARK)),
                        "{verb}: {all}"
                    );
                }
            }
        }
    })
}

// A batch that answers one line at a time, so the files can change in between.
struct RunningBatch {
    child: test_process::TestChild,
    input: std::process::ChildStdin,
    records: std::io::Lines<BufReader<std::process::ChildStdout>>,
}

impl RunningBatch {
    fn start(fx: &Fixture) -> RunningBatch {
        let mut child = fx
            .devscout_in(&fx.root)
            .arg("batch")
            .env("SCOUT_EXPERIMENTAL", "batch")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let records = BufReader::new(child.stdout.take().unwrap()).lines();
        RunningBatch {
            child,
            input,
            records,
        }
    }

    fn ask(&mut self, args: &[&str]) -> Value {
        writeln!(self.input, "{}", serde_json::to_string(args).unwrap()).unwrap();
        self.input.flush().unwrap();
        json_of(&self.records.next().unwrap().unwrap())
    }

    fn finish(mut self) {
        drop(self.input);
        assert!(self.child.wait().unwrap().success());
    }
}

// A file changes while the batch runs: the record after the edit has to answer
// like a single call made at that time.
#[test]
fn rows_after_edit_ac_3_an_edit_between_two_batch_records() {
    crate::test_process::run_test(None, || {
        for fx in both("edit-running", FILES) {
            let mut batch = RunningBatch::start(&fx);
            let mut ask = |args: &[&str]| batch.ask(args);
            let site = "def: src/Service.cs:5";
            let before = ask(&["refs", "Service.Run"]);
            let text = before["stdout"].as_str().unwrap();
            assert!(text.contains(site) && !text.contains(MARK), "{text}");

            insert_above(&fx, "src/Service.cs");
            let after = ask(&["refs", "Service.Run"]);
            let text = after["stdout"].as_str().unwrap();
            assert!(text.contains(&format!("{site}  {MARK}")), "{text}");
            assert_eq!(text, answer(&fx, &["refs", "Service.Run"], 0));
            let json = ask(&["refs", "Service.Run", "--json"]);
            let json = json_of(json["stdout"].as_str().unwrap());
            assert_ne!(json["freshness"]["state"], "fresh", "{json}");
            assert_eq!(json["members"][0]["sites"][0]["stale"], true, "{json}");
            batch.finish();
        }
    })
}

// The index is one commit behind but holds no changed file when the batch
// starts, so the first line says stale with a count of 0. Each step then moves
// one shown file, and the later line has to state what a single call states.
#[test]
fn rows_after_edit_ac_3_a_batch_line_states_the_freshness_of_a_single_call() {
    crate::test_process::run_test(None, || {
        let shown: [&[&str]; 9] = [
            &["refs", "Service.Run", "--json"],
            &["refs", "Service"],
            &["refs", "Caller", "--out", "--json"],
            &["refs", "Caller", "--out"],
            &["read", "Service"],
            &["impact", "Service", "--json"],
            &["impact", "Service"],
            &["tests", "Service"],
            &["find", "Service"],
        ];
        for args in shown {
            let fx = mapped("edit-states");
            fx.advance_head();
            let mut batch = RunningBatch::start(&fx);
            let original = fx.read("src/Service.cs");
            let mut states = Vec::new();
            for step in 0..4 {
                match step {
                    1 => insert_above(&fx, "src/Service.cs"),
                    2 => insert_above(&fx, CALLER),
                    3 => fx.write("src/Service.cs", &original),
                    _ => {}
                }
                // These two answers do not name the caller file.
                if step == 2 && ["tests", "find"].contains(&args[0]) {
                    continue;
                }
                let record = batch.ask(args);
                let single = fx.run(args);
                assert_eq!(
                    record["stdout"],
                    stdout_of(&single),
                    "{args:?}, step {step}"
                );
                let stderr = String::from_utf8_lossy(&single.stderr).into_owned();
                assert_eq!(record["stderr"], stderr, "{args:?}, step {step}");
                states.push(stderr);
            }
            states.dedup();
            assert!(states.len() > 1, "{args:?}: the steps change the state");
            batch.finish();
        }
    })
}

// The marks compare bytes and the freshness starts from `git status`. Both have
// to say the same about a file that only one of them could judge differently: a
// folder that the walk skips unless it is named, a file that a content filter
// converts, and a link in place of the file.
#[cfg(unix)]
#[test]
fn rows_after_edit_ac_4_marks_and_freshness_agree() {
    crate::test_process::run_test(None, || {
        for case in ["named folder", "filter", "link"] {
            let fx = Fixture::empty("edit-agree");
            let folder = if case == "named folder" {
                "src/bin"
            } else {
                "src"
            };
            for (rel, body) in FILES {
                fx.write(&rel.replacen("src", folder, 1), body);
            }
            if case == "filter" {
                let clean = "cat > /dev/null; echo pointer";
                fixture::git(&fx.root, &["config", "filter.x.clean", clean]);
                fx.write(".gitattributes", "*.cs filter=x\n");
            }
            fx.commit_all("init");
            let mapped = fx.run(&["init", "--no-hooks", folder]);
            assert!(mapped.status.success(), "{mapped:?}");

            let caller = format!("{folder}/Caller.cs");
            let text = fx.read(&caller);
            let seed = ["refs", "Service.Run", "--json"];
            let mut batch = RunningBatch::start(&fx);
            for changed in [false, true] {
                match (case, changed) {
                    ("link", true) => {
                        fx.remove(&caller);
                        fx.write(".git/copy", &text);
                        let copy = fx.root.join(".git/copy");
                        std::os::unix::fs::symlink(copy, fx.root.join(&caller)).unwrap();
                    }
                    (_, true) => insert_above(&fx, &caller),
                    // The same bytes with a new time.
                    (_, false) => fx.write(&caller, &text),
                }
                let single = answer(&fx, &seed, 0);
                let record = batch.ask(&seed);
                assert_eq!(record["stdout"], single, "{case}, changed: {changed}");
                let json = json_of(&single);
                let state = if changed { "stale" } else { "fresh" };
                assert_eq!(json["freshness"]["state"], state, "{case}: {json}");
                let marked = single.contains("\"stale\":true");
                assert_eq!(marked, changed, "{case}: {json}");
            }
            batch.finish();
        }
    })
}

// A pipe without a writer blocks each reader. Neither the marks nor the
// freshness may open one, whether it replaces the file or a link leads to it.
#[cfg(unix)]
#[test]
fn rows_after_edit_ac_4_a_pipe_in_place_of_a_file_is_not_opened() {
    crate::test_process::run_test(None, || {
        for fx in both("edit-pipe", FILES) {
            let pipe = fx.base.join("pipe");
            let made = test_process::clean_command("mkfifo").arg(&pipe).status();
            assert!(made.unwrap().success());
            let site = "src/Other.cs";
            for link in [true, false] {
                fx.remove(site);
                if link {
                    std::os::unix::fs::symlink(&pipe, fx.root.join(site)).unwrap();
                } else {
                    std::fs::rename(&pipe, fx.root.join(site)).unwrap();
                }
                for args in [
                    &["refs", "Other"][..],
                    &["read", "Other"],
                    &["impact", "Service"],
                    &["tests", "Other", "--json"],
                    &["refs", "Service.Stop"],
                    &["find", "Other"],
                ] {
                    let mut call = fx.devscout_in(&fx.root);
                    call.args(args)
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped());
                    let limit = std::time::Duration::from_secs(20);
                    let out = test_process::wait_with_output_deadline(call.spawn().unwrap(), limit);
                    let text = stdout_of(&out);
                    assert!(out.status.code().is_some(), "{args:?}, link: {link}");
                    if matches!(args[0], "refs" | "read" | "find") {
                        assert!(text.contains(MARK), "{args:?}, link: {link}: {text}");
                    }
                }
            }
        }
    })
}

// Library users call these two with a root; the loaded manifest is internal.
#[test]
fn rows_after_edit_public_calls_keep_their_arguments() {
    crate::test_process::run_test(None, || {
        let fx = mapped("edit-library");
        let counts = std::collections::HashMap::new();
        let found = devscout_rs::manifest::find_in_manifest_detailed(&fx.root, "Caller", &counts);
        assert_eq!(found.unwrap().hits[0].path, CALLER);
        let graph = devscout_rs::graph::read_graph(&fx.root).unwrap();
        let options = devscout_rs::query::IndexOptions::default();
        let index = devscout_rs::query::load_graph_index_with(&graph, &fx.root, options);
        assert!(index.manifest_present);
    })
}
