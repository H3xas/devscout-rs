//! What `map` and the answers say about files that the index does not cover.

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use fixture::{stdout_of, Fixture, BASELINE};
use serde_json::{json, Value};

const SVC: (&str, &str) = (
    "src/Svc.cs",
    "namespace App\n{\n    public class Svc { public static void Run() { } public static void Idle() { } }\n}\n",
);
const CALLER: (&str, &str) = (
    "tests/Caller.cs",
    "namespace App\n{\n    public class Caller { public void Go() { Svc.Run(); } }\n}\n",
);
const NOTE: &str =
    "index coverage: not read: 1 .ascx, 1 .aspx, 2 .cshtml, 1 .master, 1 .razor, 1 .vb";

fn pages() -> Fixture {
    let page = "<p>Svc.Idle()</p>\n";
    let files = [
        SVC,
        CALLER,
        ("web/Index.cshtml", page),
        ("web/UPPER.CSHTML", page),
        ("web/Part.razor", page),
        ("web/Old.aspx", page),
        ("web/Old.ascx", page),
        ("web/Site.master", page),
        ("web/Module.vb", page),
        ("web/notes.vbx", page),
        ("ignored/Gone.cshtml", page),
        (".gitignore", "ignored/\n"),
    ];
    Fixture::mapped("coverage-pages", &files).0
}

fn json_of(fx: &Fixture, args: &[&str]) -> Value {
    let out = fx.run(args);
    serde_json::from_str(&stdout_of(&out)).unwrap_or_else(|e| panic!("{e}: {out:?}"))
}

fn text_of(fx: &Fixture, args: &[&str]) -> String {
    stdout_of(&fx.run(args))
}

// An empty answer also lists the uses that the index does not record, after
// what the map left out.
fn notes_starting(out: &str, note: &str) -> usize {
    out.lines()
        .filter_map(|line| line.strip_prefix(note))
        .filter(|rest| rest.is_empty() || rest.starts_with("; not indexed: "))
        .count()
}

fn left_out(answer: &Value) -> Value {
    let mut coverage = answer["indexCoverage"].clone();
    if let Some(coverage) = coverage.as_object_mut() {
        coverage.remove("unindexedCallShapes");
    }
    coverage
}

#[test]
fn index_coverage_ac_3_map_counts_by_type() {
    crate::test_process::run_test(None, || {
        let fx = pages();
        let map = text_of(&fx, &["map", "."]);
        let lines: Vec<&str> = map.lines().collect();
        assert!(lines[0].starts_with("mapped "), "{map}");
        assert_eq!(
            lines[1],
            NOTE.strip_prefix("index coverage: ").unwrap(),
            "{map}"
        );
    })
}

#[test]
fn index_coverage_ac_3_empty_answer_carries_the_note() {
    crate::test_process::run_test(None, || {
        let fx = pages();
        for args in [
            &["refs", "Svc.Idle"][..],
            &["refs", "Svc.Idle", "--compact"],
            &["read", "Svc.Idle"],
            &["tests", "Svc.Idle"],
            &["refs", "NoSuchName"],
            &["read", "NoSuchName"],
            &["impact", "NoSuchName"],
            &["tests", "NoSuchName"],
            &["find", "NoSuchName"],
        ] {
            let out = text_of(&fx, args);
            assert_eq!(notes_starting(&out, NOTE), 1, "{args:?}: {out}");
            let after = out
                .lines()
                .skip_while(|line| !line.starts_with(NOTE))
                .nth(1);
            assert!(after.is_none_or(|l| l.starts_with("next: ")), "{out}");
        }
        // An answer with rows is not in doubt, so it stays as it was.
        for args in [&["refs", "Svc.Run"][..], &["find", "Svc"]] {
            let out = text_of(&fx, args);
            assert!(!out.contains("index coverage"), "{args:?}: {out}");
        }
    })
}

/// The markup file is the first of the two files that declare the type.
#[test]
fn index_coverage_ac_3_a_type_with_markup_carries_the_note() {
    crate::test_process::run_test(None, || {
        let files = [
            ("src/A.xaml", "<Page x:Class=\"App.PageA\" />\n"),
            (
                "src/A.xaml.cs",
                "namespace App\n{\n    public partial class PageA { }\n}\n",
            ),
            ("src/View.razor", "<p>PageA</p>\n"),
        ];
        let (fx, _) = Fixture::mapped("coverage-markup", &files);
        for args in [
            &["refs", "PageA"][..],
            &["refs", "PageA", "--compact"],
            &["read", "PageA"],
            &["tests", "PageA"],
        ] {
            let out = text_of(&fx, args);
            assert!(
                out.contains("index coverage: not read: 1 .razor"),
                "{args:?}: {out}"
            );
        }
    })
}

#[test]
fn index_coverage_ac_3_json_counts() {
    crate::test_process::run_test(None, || {
        let fx = pages();
        let counts = json!({
            ".ascx": 1, ".aspx": 1, ".cshtml": 2, ".master": 1, ".razor": 1, ".vb": 1,
        });
        for verb in ["refs", "read", "impact", "tests"] {
            for seed in ["Svc.Run", "Svc.Idle", "NoSuchName"] {
                let text = text_of(&fx, &[verb, seed, "--json"]);
                let answer: Value = serde_json::from_str(&text).unwrap();
                assert_eq!(
                    left_out(&answer),
                    json!({ "unreadFiles": counts }),
                    "{verb} {seed}: {text}"
                );
                let freshness = text.find(",\"freshness\":").unwrap();
                assert!(freshness < text.find(",\"indexCoverage\":").unwrap());
            }
        }
    })
}

#[test]
fn index_coverage_ac_3_pages_do_not_enter_the_index() {
    crate::test_process::run_test(None, || {
        let fx = pages();
        let manifest: Value =
            serde_json::from_str(&fx.read(".git/scout/index/manifest.json")).unwrap();
        let entries = manifest["entries"].as_object().unwrap();
        assert!(entries.keys().all(|path| !path.starts_with("web/")));
        assert_eq!(manifest["coverage"]["unread"][".cshtml"], 2);
        // The counts describe the last map: a page edit does not make it stale.
        fx.write("web/Index.cshtml", "<p>edited</p>\n");
        let answer = json_of(&fx, &["refs", "Svc.Run", "--json"]);
        assert_eq!(answer["freshness"]["state"], "fresh");
    })
}

#[test]
fn index_coverage_ac_3_plain_repository_is_unchanged() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("coverage-plain", BASELINE);
        assert_eq!(text_of(&fx, &["map", "."]).trim_end().lines().count(), 1);
        assert!(!fx
            .read(".git/scout/index/manifest.json")
            .contains("\"coverage\""));
        for args in [
            &["refs", "IWidget"][..],
            &["refs", "IWidget", "--json"],
            &["refs", "NoSuchName"],
            &["refs", "NoSuchName", "--json"],
            &["find", "NoSuchName"],
            &["impact", "IWidget"],
        ] {
            let out = text_of(&fx, args);
            assert!(!out.contains("index coverage"), "{args:?}: {out}");
            assert!(!out.contains("indexCoverage"), "{args:?}: {out}");
        }
    })
}

#[test]
fn index_coverage_ac_3_partial_marker_is_separate() {
    crate::test_process::run_test(None, || {
        let files = [
            ("src/card.ts", "export class Card { open() { } }\n"),
            ("web/Index.cshtml", "<p>card</p>\n"),
        ];
        let (fx, _) = Fixture::mapped("coverage-partial", &files);
        let answer = json_of(&fx, &["refs", "NoSuchName", "--json"]);
        assert_eq!(
            answer["indexCoverage"],
            json!({ "unreadFiles": { ".cshtml": 1 } })
        );
        let card = json_of(&fx, &["refs", "Card", "--json"]);
        assert!(card.get("referenceCoverage").is_some(), "{card}");
        assert!(card.get("indexCoverage").is_some(), "{card}");
        // A page can call C# code and no TypeScript class.
        assert!(!text_of(&fx, &["refs", "Card"]).contains(".cshtml"));
    })
}

#[test]
fn index_coverage_ac_3_limitations_name_the_types() {
    let page = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/limitations.md");
    let text = std::fs::read_to_string(page).unwrap();
    for ext in [".cshtml", ".razor", ".aspx", ".ascx", ".master", ".vb"] {
        assert!(text.contains(&format!("`{ext}`")), "{ext} is not named");
    }
}

const ONLY_SRC: &str = "index coverage: only src";

fn scoped() -> Fixture {
    let extra = ("docs/notes.md", "# Notes\n");
    let (fx, _) = Fixture::mapped("coverage-scope", &[SVC, CALLER, extra]);
    fx
}

#[test]
fn index_coverage_ac_4_map_counts_removed_files() {
    crate::test_process::run_test(None, || {
        let fx = scoped();
        let left = |out: &str| {
            let line = out.lines().find(|l| l.starts_with("left the index: "));
            line.map(str::to_string)
        };
        // The Markdown file has no facts to lose, so it is not counted.
        assert_eq!(
            left(&text_of(&fx, &["map", "src"])).as_deref(),
            Some("left the index: 1 source file outside src")
        );
        assert_eq!(left(&text_of(&fx, &["map", "src"])), None);
        assert_eq!(left(&text_of(&fx, &["map", "."])), None);
    })
}

#[test]
fn index_coverage_ac_4_scoped_answer_names_folders() {
    crate::test_process::run_test(None, || {
        let fx = scoped();
        assert!(text_of(&fx, &["refs", "Svc.Run"]).contains("tests/Caller.cs"));
        text_of(&fx, &["map", "src"]);
        for args in [
            &["refs", "Svc.Run"][..],
            &["refs", "Svc.Run", "--compact"],
            &["read", "Svc.Run"],
            &["impact", "Svc.Run"],
            &["tests", "Svc.Run"],
            &["find", "Svc"],
            &["find", "NoSuchName"],
            &["find", " "],
            &["refs", "NoSuchName"],
        ] {
            let out = text_of(&fx, args);
            assert_eq!(notes_starting(&out, ONLY_SRC), 1, "{args:?}: {out}");
        }
        text_of(&fx, &["map", "."]);
        let out = text_of(&fx, &["refs", "Svc.Run"]);
        assert!(out.contains("tests/Caller.cs"), "{out}");
        assert!(!out.contains("index coverage"), "{out}");
    })
}

#[cfg(unix)]
#[test]
fn index_coverage_ac_4_a_line_break_in_a_name_stays_in_its_line() {
    crate::test_process::run_test(None, || {
        let folder = ("one\ntwo/Svc.cs", SVC.1);
        let (fx, _) = Fixture::mapped("coverage-line-break", &[folder, CALLER]);
        let map = text_of(&fx, &["map", "one\ntwo"]);
        assert!(map.contains("outside one\\ntwo"), "{map}");
        let first = map.lines().next().unwrap();
        assert!(
            first.starts_with("mapped 1 files under one\\ntwo (pre"),
            "{map}"
        );
        assert!(first.contains("; graph "), "{map}");
        let out = text_of(&fx, &["refs", "Svc.Idle"]);
        assert!(out.contains("index coverage: only one\\ntwo"), "{out}");
        let answer = json_of(&fx, &["refs", "Svc.Idle", "--json"]);
        assert_eq!(answer["indexCoverage"]["scope"], json!(["one\ntwo"]));
    })
}

/// The walk skips `bin`, unless it is a scope of its own.
#[test]
fn index_coverage_ac_4_an_edit_in_a_named_folder_is_stale() {
    crate::test_process::run_test(None, || {
        let tool = ("src/bin/Tool.cs", "public class Tool { }\n");
        let (fx, _) = Fixture::mapped("coverage-named-folder", &[SVC, tool]);
        for (scope, state) in [("src", "fresh"), ("src/bin", "stale")] {
            fx.write(tool.0, tool.1);
            text_of(&fx, &["map", scope]);
            fx.write(tool.0, "public class Edited { }\n");
            let answer = json_of(&fx, &["refs", "NoSuchName", "--json"]);
            assert_eq!(answer["freshness"]["state"], state, "{scope}: {answer}");
        }
    })
}

#[test]
fn index_coverage_ac_4_json_scope() {
    crate::test_process::run_test(None, || {
        let fx = scoped();
        text_of(&fx, &["map", "src", "docs"]);
        for verb in ["refs", "read", "impact", "tests"] {
            for seed in ["Svc", "NoSuchName"] {
                let answer = json_of(&fx, &[verb, seed, "--json"]);
                assert_eq!(
                    left_out(&answer),
                    json!({ "scope": ["src", "docs"] }),
                    "{verb} {seed}"
                );
            }
        }
    })
}

#[test]
fn index_coverage_ac_4_an_older_scoped_index_says_so() {
    crate::test_process::run_test(None, || {
        let fx = scoped();
        text_of(&fx, &["map", "src"]);
        // The scope note needs only the key that earlier releases wrote.
        let manifest: Value =
            serde_json::from_str(&fx.read(".git/scout/index/manifest.json")).unwrap();
        assert!(manifest.get("coverage").is_none());
        assert_eq!(manifest["scoped_dirs"], json!(["src"]));
        assert!(text_of(&fx, &["refs", "Svc.Run"]).contains(ONLY_SRC));
    })
}
