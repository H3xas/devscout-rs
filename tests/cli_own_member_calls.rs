//! Integration tests for calls written without a receiver: the answers of
//! `refs`, `read` and `impact` over C# calls of an own method and Rust calls
//! on `self`.

mod test_process;

use std::fs;
use std::process::{Output, Stdio};

struct Fixture {
    root: test_process::TestPath,
    home: test_process::TestPath,
}

impl Fixture {
    fn new(prefix: &str, files: &[(&str, &str)]) -> Fixture {
        let base = test_process::fresh_dir(&format!("scout-cli-own-member-{prefix}"))
            .canonicalize()
            .expect("canonicalize temp dir");
        let fx = Fixture {
            root: base.join("repo"),
            home: base.join("home"),
        };
        fs::create_dir_all(&fx.home).expect("create home");
        for (rel, body) in files {
            let path = fx.root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).expect("create parent");
            fs::write(path, body).expect("write file");
        }
        let init = fx.run(&["init", "--no-hooks"]);
        assert!(init.status.success(), "init failed: {init:?}");
        fx
    }

    fn run(&self, args: &[&str]) -> Output {
        test_process::devscout_command()
            .args(args)
            .current_dir(&self.root)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .stdin(Stdio::null())
            .output()
            .expect("devscout must run")
    }

    fn stdout(&self, args: &[&str]) -> String {
        String::from_utf8(self.run(args).stdout).expect("utf-8 stdout")
    }

    fn json(&self, args: &[&str]) -> serde_json::Value {
        serde_json::from_str(&self.stdout(args)).expect("json answer")
    }
}

fn member_rows(answer: &serde_json::Value) -> Vec<String> {
    // A C# member answers as one entry of `members`, a Rust function as itself.
    let entry = answer.get("members").map_or(answer, |all| &all[0]);
    entry["inbound"]["uses-member"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| format!("{}:{}", r["file"].as_str().unwrap(), r["line"]))
        .collect()
}

const INVOICE: &str = "namespace Shop;\n\npublic class Invoice\n{\n    public decimal Total { get; set; }\n\n    public void Close()\n    {\n        Total = RoundUp(Total);\n    }\n\n    private static decimal RoundUp(decimal value) => decimal.Ceiling(value);\n}\n";

#[test]
fn own_member_calls_ac_6_refs_and_read_show_a_call_from_the_same_type() {
    test_process::run_test(None, || {
        let fx = Fixture::new("invoice", &[("Invoice.cs", INVOICE)]);
        let refs = fx.json(&["refs", "Invoice.RoundUp", "--json"]);
        assert_eq!(member_rows(&refs), vec!["Invoice.cs:9"], "{refs}");
        let read = fx.stdout(&["read", "Invoice.RoundUp"]);
        assert!(read.contains("1 inbound"), "{read}");
        assert!(read.contains("Invoice.cs:9"), "{read}");
    })
}

#[test]
fn own_member_reads_ac_7_refs_show_a_private_field_read_in_its_own_file() {
    test_process::run_test(None, || {
        let source = "namespace Shop;\n\npublic class Till\n{\n    private const int Limit = 3;\n    private int _count;\n\n    public void Add() { _count++; }\n    public bool Full() => _count >= Limit;\n}\n";
        let fx = Fixture::new("till", &[("Till.cs", source)]);
        for name in ["Till._count", "Till.Limit"] {
            let refs = fx.json(&["refs", name, "--json"]);
            assert_eq!(member_rows(&refs), vec!["Till.cs:9"], "{name}: {refs}");
        }
    })
}

#[test]
fn own_member_calls_ac_6_impact_does_not_list_the_file_itself() {
    test_process::run_test(None, || {
        let fx = Fixture::new(
            "impact",
            &[
                ("Invoice.cs", INVOICE),
                (
                    "Desk.cs",
                    "namespace Shop;\npublic class Desk\n{\n    public void End(Invoice invoice) { invoice.Close(); }\n}\n",
                ),
            ],
        );
        let impact = fx.json(&["impact", "Invoice.cs", "--json"]);
        let files: Vec<&str> = impact["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["file"].as_str().unwrap())
            .collect();
        assert_eq!(files, vec!["Desk.cs"], "{impact}");
    })
}

#[test]
fn own_member_calls_ac_4_refs_show_a_rust_call_on_self_and_no_other_receiver() {
    test_process::run_test(None, || {
        let fx = Fixture::new(
            "self",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"lamp\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
                ),
                (
                    "src/lib.rs",
                    "pub struct Lamp;\nimpl Lamp {\n    pub fn glow(&self) {\n        self.trim();\n        Self::trim(self);\n        self.missing();\n    }\n    fn trim(&self) {}\n}\npub trait Shine {\n    fn beam(&self) { self.flash(); }\n    fn flash(&self) {}\n}\nimpl<T> Shine for T {\n    fn beam(&self) { self.flash(); }\n    fn flash(&self) {}\n}\npub fn use_it(lamp: &Lamp) { lamp.trim(); }\n",
                ),
            ],
        );
        let trim = fx.json(&["refs", "Lamp::trim", "--json"]);
        assert_eq!(member_rows(&trim), vec!["src/lib.rs:4", "src/lib.rs:5"]);
        let flash = fx.json(&["refs", "Shine::flash", "--json"]);
        assert_eq!(member_rows(&flash), Vec::<String>::new(), "{flash}");
    })
}

#[test]
fn own_member_calls_ac_6_find_counts_inherited_calls_from_other_files_only() {
    test_process::run_test(None, || {
        let first = "namespace Shop;\n\npublic class First\n{\n    protected int _total;\n\n    protected void Post() { }\n\n    public void Run()\n    {\n        Post();\n        Post();\n        var copy = _total;\n    }\n}\n";
        let second =
            "namespace Shop;\n\npublic class Second\n{\n    protected void Post() { }\n}\n";
        let quiet = "namespace Shop;\n\npublic class Quiet : First\n{\n}\n";
        let desk = "namespace Shop;\n\npublic class Desk : Second\n{\n    public void Open()\n    {\n        Post();\n    }\n}\n";
        let fx = Fixture::new(
            "find-order",
            &[
                ("ledger/First.cs", first),
                ("ledger/Second.cs", second),
                ("app/Quiet.cs", quiet),
                ("app/Desk.cs", desk),
            ],
        );
        let answer = fx.stdout(&["find", "ledger"]);
        let files: Vec<&str> = answer
            .lines()
            .filter_map(|line| line.split(':').next())
            .filter(|file| file.starts_with("ledger/"))
            .collect();
        assert_eq!(
            files,
            vec!["ledger/Second.cs", "ledger/First.cs"],
            "{answer}"
        );
    })
}

#[test]
fn own_member_calls_ac_6_a_bare_member_name_lists_the_types_with_a_use() {
    test_process::run_test(None, || {
        let fx = Fixture::new(
            "bare-name-list",
            &[
                (
                    "IFinder.cs",
                    "namespace Shop;\n\npublic interface IFinder\n{\n    int Find(int id);\n}\n",
                ),
                (
                    "Finder.cs",
                    "namespace Shop;\n\npublic class Finder : IFinder\n{\n    public int Find(int id) => id;\n    public int First() => Find(1);\n}\n",
                ),
                (
                    "Desk.cs",
                    "namespace Shop;\n\npublic class Desk\n{\n    public int Open(IFinder finder) => finder.Find(2);\n}\n",
                ),
            ],
        );
        for verb in ["refs", "read"] {
            let bare = fx.run(&[verb, "Find"]);
            let text = String::from_utf8(bare.stdout).expect("utf-8 stdout");
            assert_eq!(bare.status.code(), Some(1), "{verb}: {text}");
            assert!(text.contains("2 candidates"), "{verb}: {text}");
            assert!(text.contains("Shop.Finder.Find"), "{verb}: {text}");
            assert!(text.contains("Shop.IFinder.Find"), "{verb}: {text}");
        }
        for (name, row) in [
            ("IFinder.Find", "Desk.cs:5"),
            ("Finder.Find", "Finder.cs:6"),
        ] {
            let picked = fx.json(&["refs", name, "--json"]);
            assert_eq!(member_rows(&picked), vec![row], "{name}: {picked}");
        }
        let all = fx.run(&["refs", "Find", "--pick", "all"]);
        let text = String::from_utf8(all.stdout).expect("utf-8 stdout");
        assert_eq!(all.status.code(), Some(0), "{text}");
        for part in [
            "candidate 1 of 2",
            "candidate 2 of 2",
            "Desk.cs:5",
            "Finder.cs:6",
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
    })
}

#[test]
fn own_member_calls_ac_6_a_bare_member_name_answers_for_the_only_type_with_a_use() {
    test_process::run_test(None, || {
        let fx = Fixture::new(
            "bare-name-one",
            &[
                (
                    "Used.cs",
                    "namespace Shop;\n\npublic class Used\n{\n    private void Seal() { }\n    public void Go() { Seal(); }\n}\n",
                ),
                (
                    "Idle.cs",
                    "namespace Shop;\n\npublic class Idle\n{\n    public void Seal() { }\n}\n",
                ),
            ],
        );
        for verb in ["refs", "read"] {
            let bare = fx.run(&[verb, "Seal"]);
            let text = String::from_utf8(bare.stdout).expect("utf-8 stdout");
            assert_eq!(bare.status.code(), Some(0), "{verb}: {text}");
            assert!(text.contains("Shop.Used.Seal"), "{verb}: {text}");
            assert!(text.contains("1 inbound"), "{verb}: {text}");
            assert!(text.contains("Used.cs:6"), "{verb}: {text}");
        }
    })
}
