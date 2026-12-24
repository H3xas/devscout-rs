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
            let notes = out.lines().filter(|line| *line == NOTE).count();
            assert_eq!(notes, 1, "{args:?}: {out}");
            let after = out.lines().skip_while(|line| *line != NOTE).nth(1);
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
                    answer["indexCoverage"],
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
            &["refs", "WidgetImpl"][..],
            &["refs", "WidgetImpl", "--json"],
            &["refs", "NoSuchName"],
            &["refs", "NoSuchName", "--json"],
            &["find", "NoSuchName"],
            &["impact", "WidgetImpl"],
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
        assert!(!text_of(&fx, &["refs", "Card"]).contains("index coverage"));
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
