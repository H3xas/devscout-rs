use std::path::Path;

use crate::cli::batch;
use crate::cli::call::query_call;
use crate::cli::session;

const WIDGET_CS: &str =
    "namespace Gadgets;\n\npublic class Widget\n{\n\tpublic int Run() { return 0; }\n}\n";
const CALLER_CS: &str = "namespace Gadgets;\n\npublic class Caller\n{\n\tprivate readonly Widget _widget = new Widget();\n\n\tpublic int Go() { return _widget.Run(); }\n}\n";

// A mapped root with no Git repository: the graph and the manifest a `map`
// would write for two files, built through the real resolver.
fn mapped_root(prefix: &str) -> crate::test_process::TestPath {
    let root = crate::test_process::fresh_dir(&format!("scout-cli-{prefix}"));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src").join("Widget.cs"), WIDGET_CS).unwrap();
    std::fs::write(root.join("src").join("Caller.cs"), CALLER_CS).unwrap();
    std::fs::create_dir_all(root.join(".scout").join("graph")).unwrap();
    std::fs::write(
        root.join(".scout").join("manifest.json"),
        r#"{ "path_encoding": "unix-hex-v1", "entries": {} }"#,
    )
    .unwrap();
    let fragments = [("src/Widget.cs", WIDGET_CS), ("src/Caller.cs", CALLER_CS)]
        .iter()
        .map(|(path, source)| {
            (
                (*path).to_string(),
                crate::graph::fragment_from_extraction(&crate::extract::extract(source)),
            )
        })
        .collect::<Vec<_>>();
    let g = crate::resolve::resolve_graph(&root, &fragments);
    std::fs::write(
        root.join(".scout").join("graph").join("graph.json"),
        serde_json::to_string(&g).unwrap(),
    )
    .unwrap();
    root
}

fn line(args: &[&str]) -> String {
    format!(
        "{}\n",
        serde_json::to_string(&args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>()).unwrap()
    )
}

fn run_batch(start: &Path, input: &str) -> Vec<serde_json::Value> {
    let mut output = Vec::new();
    batch::run(start, &mut input.as_bytes(), &mut output).expect("the batch reads every line");
    String::from_utf8_lossy(&output)
        .lines()
        .map(|record| serde_json::from_str(record).unwrap())
        .collect()
}

#[test]
fn batch_verb_ac_5_each_root_reads_its_graph_once_and_builds_each_option_set_once() {
    crate::test_process::run_test(None, || {
        let first = mapped_root("batch-loads-first");
        let second = mapped_root("batch-loads-second");
        let second_dir = second.to_str().unwrap();
        let mut input = String::new();
        for args in [
            &["refs", "Widget"][..],
            &["refs", "Widget", "--no-guess"],
            &["read", "Widget"],
            &["impact", "Widget"],
            &["tests", "Widget"],
            &["find", "Widget"],
            &["refs", "Widgte"],
            &["find", "Zzqx"],
            &["-C", second_dir, "refs", "Widget"],
            &["-C", second_dir, "refs", "Widget", "--no-guess"],
            &["-C", second_dir, "refs", "Widgte"],
        ] {
            input.push_str(&line(args));
        }

        session::reset_loads();
        let records = run_batch(&first, &input);
        let loads = session::loads();

        let exits: Vec<i64> = records
            .iter()
            .map(|r| r["exit"].as_i64().unwrap())
            .collect();
        assert_eq!(exits, [0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 3]);
        assert!(records[6]["stderr"]
            .as_str()
            .unwrap()
            .contains("did you mean:"));
        assert_eq!(
            loads,
            session::Loads {
                graph_reads: 2,
                index_builds: 4,
                validations: 2,
            }
        );
    })
}

#[test]
fn batch_verb_ac_5_a_single_call_keeps_its_own_reads() {
    crate::test_process::run_test(None, || {
        let root = mapped_root("batch-loads-single");
        session::reset_loads();
        let call = query_call(&root, &["refs".to_string(), "Widgte".to_string()]);
        assert_eq!(call.code, crate::exit::EXIT_NO_RESULT);
        assert_eq!(session::loads().graph_reads, 1);
        assert_eq!(session::loads().validations, 1);

        // The batch caches leave nothing behind for the next single call.
        run_batch(&root, &line(&["refs", "Widget"]));
        session::reset_loads();
        let call = query_call(&root, &["refs".to_string(), "Widget".to_string()]);
        assert_eq!(call.code, crate::exit::EXIT_OK);
        assert_eq!(session::loads().graph_reads, 1);
        assert_eq!(session::loads().index_builds, 1);
    })
}

struct FailingRead;

impl std::io::Read for FailingRead {
    fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("stdin went away"))
    }
}

struct ClosedWrite;

impl std::io::Write for ClosedWrite {
    fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

// A read error ends the batch as a failure, and the records already written
// stay written, so the caller keeps every answer it got.
#[test]
fn batch_verb_ac_1_a_stdin_read_error_stops_after_the_records_written() {
    crate::test_process::run_test(None, || {
        use std::io::Read;

        let root = mapped_root("batch-read-error");
        let first = line(&["refs", "Widget"]);
        let mut input = std::io::BufReader::new(first.as_bytes().chain(FailingRead));
        let mut output = Vec::new();

        let stopped = batch::run(&root, &mut input, &mut output);

        assert!(matches!(stopped, Err(batch::Stop::Read(_))), "{stopped:?}");
        let records: Vec<serde_json::Value> = String::from_utf8_lossy(&output)
            .lines()
            .map(|record| serde_json::from_str(record).unwrap())
            .collect();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["line"], 1);
        assert_eq!(records[0]["exit"], 0);
    })
}

// A closed stdout stops the batch before it reads another line: no later line
// runs for a caller that can no longer see its answer.
#[test]
fn batch_verb_ac_3_a_closed_stdout_stops_before_the_next_line() {
    crate::test_process::run_test(None, || {
        let root = mapped_root("batch-closed-stdout");
        let second = line(&["refs", "Widget", "--json"]);
        let both = format!("{}{second}", line(&["refs", "Widget"]));
        let mut input = both.as_bytes();

        let stopped = batch::run(&root, &mut input, &mut ClosedWrite);

        assert!(matches!(stopped, Err(batch::Stop::Write)), "{stopped:?}");
        assert_eq!(input, second.as_bytes());
    })
}

#[test]
fn batch_verb_ac_3_a_batch_record_holds_the_single_call_capture() {
    crate::test_process::run_test(None, || {
        let root = mapped_root("batch-capture");
        let args = ["refs", "Widget", "--json"];
        let records = run_batch(&root, &line(&args));
        let single = query_call(&root, &args.map(str::to_string));
        assert_eq!(records[0]["exit"], single.code);
        assert_eq!(records[0]["stdout"], single.stdout);
        assert_eq!(records[0]["stderr"], single.stderr);
    })
}

fn fresh_git_mapped_root() -> crate::test_process::TestPath {
    let root = crate::test_process::fresh_dir("fresh-find-decodes")
        .canonicalize()
        .unwrap();
    std::fs::write(root.join("Widget.cs"), WIDGET_CS).unwrap();
    for args in [
        &["init", "-q"][..],
        &["add", "Widget.cs"],
        &["-c", "core.hooksPath=/dev/null", "commit", "-qm", "fixture"],
    ] {
        let output = crate::test_process::git_command()
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }
    crate::mapcmd::map_repo(&root, &[".".into()], Default::default()).unwrap();
    root
}

#[test]
fn query_graph_parse_ac2_fresh_find_decodes_once() {
    crate::test_process::run_test(None, || {
        let root = fresh_git_mapped_root();
        let args = ["find", "Widget"];
        let mut decodes = Vec::new();
        for _ in 0..2 {
            crate::graph::take_graph_decodes();
            session::reset_loads();
            let call = query_call(&root, &args.map(str::to_string));
            assert_eq!(call.code, crate::exit::EXIT_OK, "{call:?}");
            assert!(call.stdout.contains("Widget.cs:"), "{call:?}");
            assert!(call.stderr.is_empty(), "{call:?}");
            assert_eq!(
                session::validation_for(&root).unwrap().state,
                crate::freshness::FreshnessState::Fresh,
            );
            decodes.push((
                crate::graph::take_graph_decodes(),
                session::loads().graph_reads,
            ));
        }
        assert_eq!(decodes, [(1, 1); 2], "graph decodes (total, session)");

        crate::graph::take_graph_decodes();
        let records = run_batch(&root, &line(&args).repeat(2));
        for record in records {
            assert_eq!(record["exit"], crate::exit::EXIT_OK);
            assert_eq!(record["stderr"], "");
            assert!(record["stdout"].as_str().unwrap().contains("Widget.cs:"));
        }
        assert_eq!(crate::graph::take_graph_decodes(), 1);
    })
}

#[cfg(unix)]
#[test]
fn query_graph_parse_ac2_transient_replacement_cannot_certify_the_wrong_graph() {
    crate::test_process::run_test(None, || {
        let root = fresh_git_mapped_root();
        let path = crate::graph::graph_json_path(&root).unwrap();
        let original = path.with_extension("original");
        let mut replacement = crate::graph::read_graph(&root).unwrap();
        replacement.names.clear();

        session::start_call();
        session::begin_validation(&root, &root);
        std::fs::rename(&path, &original).unwrap();
        crate::graph::write_graph(&root, &replacement).unwrap();
        assert!(session::graph(&root).unwrap().names.is_empty());
        std::fs::rename(original, &path).unwrap();

        let verdict = session::validation_for(&root).unwrap();
        assert_eq!(
            verdict.state,
            crate::freshness::FreshnessState::Unknown {
                reason: crate::freshness::UnknownReason::IndexChanged,
            },
        );
    })
}

// One check covers a batch while nothing moves. A line that shows a changed file
// repeats it once, and so states the freshness that a single call would state.
#[test]
fn batch_verb_ac_5_a_changed_file_opens_the_validation_again() {
    crate::test_process::run_test(None, || {
        let edited = "// above\n";
        for args in [
            &["refs", "Widget", "--json"][..],
            &["read", "Widget", "--json"],
            &["impact", "Widget", "--json"],
            &["tests", "Widget", "--json"],
            &["find", "Widget"],
        ] {
            let root = fresh_git_mapped_root();
            session::reset_loads();
            let mode = session::enter_batch();
            let call = || {
                query_call(
                    &root,
                    &args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>(),
                )
            };
            let first = call();
            assert_eq!(call(), first, "{args:?}");
            assert_eq!(session::loads().validations, 1, "{args:?}");

            std::fs::write(root.join("Widget.cs"), format!("{edited}{WIDGET_CS}")).unwrap();
            let after = call();
            assert_eq!(call(), after, "{args:?}");
            assert_eq!(session::loads().validations, 2, "{args:?}");
            assert_eq!(session::loads().graph_reads, 1, "{args:?}");
            drop(mode);
            assert_eq!(after, call(), "{args:?}: the single call");
            assert!(after.stderr.contains("is stale"), "{args:?}: {after:?}");
        }
    })
}
