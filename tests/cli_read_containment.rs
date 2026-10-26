//! Integration tests for which inbound rows `read` hides as references
//! inside the declaration it prints.

// `read` hides a reference only when it lies inside the target's own
// declaration, decided from the parser points `map` records. A reference from
// a sibling declaration or from top-level code on the first or last line of
// the declaration is listed, as `refs` lists it.
//
// Every test runs the compiled binary with HOME, SCOUT_REGISTRY and
// SCOUT_CONTENT_DB in a fresh temp dir.

mod test_process;

use std::fs;
use std::process::{Output, Stdio};

use serde_json::Value;

const CARGO_TOML: &str = "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";

struct Fixture {
    root: test_process::TestPath,
    home: test_process::TestPath,
}

impl Fixture {
    fn new(prefix: &str, files: &[(&str, &str)]) -> Fixture {
        let base = test_process::fresh_dir(&format!("scout-cli-read-containment-{prefix}"));
        let root = base.join("repo");
        let home = base.join("home");
        fs::create_dir_all(&root).expect("create root");
        fs::create_dir_all(&home).expect("create home");
        let fx = Fixture {
            root: root.canonicalize().expect("canonicalize root"),
            home,
        };
        for (rel, body) in files {
            let path = fx.root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).expect("create parent");
            fs::write(path, body).expect("write file");
        }
        let init = fx.run(&["init", "--no-hooks"]);
        assert!(init.status.success(), "init failed: {init:?}");
        fx.map();
        fx
    }

    fn map(&self) {
        let map = self.run(&["map", "."]);
        assert!(map.status.success(), "map failed: {map:?}");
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
        let out = self.run(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).expect("utf-8 stdout")
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(self.stdout(args).trim()).expect("json answer")
    }

    fn graph_dir(&self) -> test_process::TestPath {
        self.root.join(".scout/graph")
    }

    fn graph_text(&self) -> String {
        fs::read_to_string(self.graph_dir().join("graph.json")).expect("read graph")
    }

    fn graph(&self) -> Value {
        serde_json::from_str(&self.graph_text()).expect("graph json")
    }
}

/// Every inbound row of an answer as `kind file:line`, tables in key order.
fn rows(answer: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for (kind, table) in answer["inbound"].as_object().expect("inbound tables") {
        for row in table["rows"].as_array().expect("rows") {
            out.push(format!(
                "{kind} {}:{}",
                row["file"].as_str().unwrap(),
                row["line"]
            ));
        }
    }
    out
}

fn total(answer: &Value) -> u64 {
    answer["inbound"]
        .as_object()
        .expect("inbound tables")
        .values()
        .map(|t| t["total"].as_u64().expect("total"))
        .sum()
}

/// The text and compact headers both state the count the JSON rows give.
fn assert_headers(fx: &Fixture, symbol: &str, count: u64) {
    let header = format!("{count} inbound (showing {count})");
    for args in [vec!["read", symbol], vec!["read", symbol, "--compact"]] {
        let out = fx.stdout(&args);
        let first = out.lines().next().unwrap_or_default();
        assert!(first.ends_with(&header), "{args:?}: {out}");
    }
}

/// `read` lists the same inbound tables as `refs`, row for row and total for
/// total, and every header agrees.
fn assert_read_matches_refs(fx: &Fixture, symbol: &str, count: u64) {
    let read = fx.json(&["read", symbol, "--json"]);
    let refs = fx.json(&["refs", symbol, "--json"]);
    assert_eq!(read["inbound"], refs["inbound"], "{symbol}");
    assert_eq!(total(&read), count, "{symbol}: {read}");
    assert_headers(fx, symbol, count);
}

/// `read` lists exactly `expected` and counts them, while `refs` still lists
/// `refs_count` rows.
fn assert_read_rows(fx: &Fixture, symbol: &str, expected: &[&str], refs_count: u64) {
    let read = fx.json(&["read", symbol, "--json"]);
    assert_eq!(rows(&read), expected, "{symbol}: {read}");
    assert_eq!(total(&read), expected.len() as u64, "{symbol}: {read}");
    assert_headers(fx, symbol, expected.len() as u64);
    let refs = fx.json(&["refs", symbol, "--json"]);
    assert_eq!(total(&refs), refs_count, "{symbol}: {refs}");
}

const JS_SHAPES: &[(&str, &str)] = &[
    (
        "src/one.js",
        "export function one(){ return 1 } export function two(){ return one() }\n",
    ),
    (
        "src/three.js",
        "export function three() {\n  return 3\n} export function four() { return three() }\n",
    ),
    (
        "src/five.js",
        "export function four5() { return five() } export function five() {\n  return 5\n}\n",
    ),
    ("src/six.js", "export function six() { return 6 } six()\n"),
];

fn ts_shapes() -> Vec<(String, String)> {
    JS_SHAPES
        .iter()
        .map(|(rel, body)| (rel.replace(".js", ".ts"), (*body).to_string()))
        .collect()
}

#[test]
fn read_containment_ac_1_javascript_lists_outside_references_on_shared_lines() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new("ac1-js", JS_SHAPES);
        for symbol in [
            "src/one.js#one",
            "src/three.js#three",
            "src/five.js#five",
            "src/six.js#six",
        ] {
            assert_read_matches_refs(&fx, symbol, 1);
        }
        assert_read_rows(&fx, "src/one.js#one", &["call src/one.js:1"], 1);
        assert_read_rows(&fx, "src/three.js#three", &["call src/three.js:3"], 1);
    })
}

#[test]
fn read_containment_ac_1_typescript_lists_outside_references_on_shared_lines() {
    crate::test_process::run_test(None, || {
        let shapes = ts_shapes();
        let files: Vec<(&str, &str)> = shapes
            .iter()
            .map(|(rel, body)| (rel.as_str(), body.as_str()))
            .collect();
        let fx = Fixture::new("ac1-ts", &files);
        for symbol in [
            "src/one.ts#one",
            "src/three.ts#three",
            "src/five.ts#five",
            "src/six.ts#six",
        ] {
            assert_read_matches_refs(&fx, symbol, 1);
        }
        assert_read_rows(&fx, "src/five.ts#five", &["call src/five.ts:1"], 1);
    })
}

#[test]
fn read_containment_ac_1_csharp_lists_outside_references_on_shared_lines() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new(
        "ac1-cs",
        &[
            (
                "src/Alpha.cs",
                "namespace N { public class Alpha { } public class Beta : Alpha { } }\n",
            ),
            (
                "src/First.cs",
                "namespace N {\npublic class Holder { Opener f; } public class Opener\n{\n}\n}\n",
            ),
            (
                "src/Gamma.cs",
                "namespace N {\npublic class Gamma\n{\n} public class Delta : Gamma { }\n}\n",
            ),
            (
                "src/Solo.cs",
                "System.Console.WriteLine(new Solo()); class Solo { }\n",
            ),
        ],
    );
        for symbol in ["N.Alpha", "N.Opener", "N.Gamma", "Solo"] {
            assert_read_matches_refs(&fx, symbol, 1);
        }
        assert_read_rows(&fx, "N.Alpha", &["inherits src/Alpha.cs:1"], 1);
        assert_read_rows(&fx, "N.Opener", &["uses-type src/First.cs:2"], 1);
        assert_read_rows(&fx, "N.Gamma", &["inherits src/Gamma.cs:4"], 1);
        assert_read_rows(&fx, "Solo", &["uses-type src/Solo.cs:1"], 1);
    })
}

#[test]
fn read_containment_ac_1_rust_lists_outside_references_on_shared_lines() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new(
        "ac1-rs",
        &[
            ("Cargo.toml", CARGO_TOML),
            (
                "src/lib.rs",
                "pub fn one() {} pub fn two() { one() }\npub fn three() {\n} pub fn four() { three() }\npub fn six() { five() } pub fn five() {\n}\n",
            ),
        ],
    );
        for symbol in ["src/lib.rs#one", "src/lib.rs#three", "src/lib.rs#five"] {
            assert_read_matches_refs(&fx, symbol, 1);
        }
        assert_read_rows(&fx, "src/lib.rs#three", &["uses-member src/lib.rs:3"], 1);
        assert_read_rows(&fx, "src/lib.rs#five", &["uses-member src/lib.rs:4"], 1);
    })
}

const RECURSION_JS: &str = "export function seven(){ return seven() }\nexport function eight() {\n  return eight()\n}\nexport function nine(){ return nine() } export function ten(){ return nine() }\n";

const RECURSION_RS: &str = "pub fn r1() { r1() }\npub fn r2() {\n    r2()\n}\n";

const NODE_CS: &str =
    "namespace N { public class Node : System.IComparable<Node> { public int CompareTo(Node o) => 0; } }\n";

#[test]
fn read_containment_ac_2_references_inside_the_declaration_stay_hidden() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new(
            "ac2",
            &[
                ("src/rec.js", RECURSION_JS),
                ("Cargo.toml", CARGO_TOML),
                ("src/lib.rs", RECURSION_RS),
                ("src/Node.cs", NODE_CS),
            ],
        );
        assert_read_rows(&fx, "src/rec.js#seven", &[], 1);
        assert_read_rows(&fx, "src/rec.js#eight", &[], 1);
        assert_read_rows(&fx, "src/lib.rs#r1", &[], 1);
        assert_read_rows(&fx, "src/lib.rs#r2", &[], 1);
        assert_read_rows(&fx, "N.Node", &[], 2);
    })
}

#[test]
fn read_containment_ac_3_one_line_with_an_inside_and_an_outside_reference() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new(
        "ac3",
        &[
            ("src/rec.js", RECURSION_JS),
            (
                "src/foo.ts",
                "export class Foo { make() { return new Foo() } } export function bar() { return new Foo() }\n",
            ),
        ],
    );
        assert_read_rows(&fx, "src/rec.js#nine", &["call src/rec.js:5"], 2);
        assert_read_rows(&fx, "src/foo.ts#Foo", &["call src/foo.ts:1"], 2);
        let read = fx.json(&["read", "src/rec.js#nine", "--json"]);
        let row = &read["inbound"]["call"]["rows"][0];
        assert!(row.get("occurrenceIndex").is_none(), "{row}");
    })
}

#[test]
fn read_containment_ac_4_enum_members_on_a_shared_line() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new(
        "ac4",
        &[
            (
                "src/Color.cs",
                "namespace N { public enum Color { Red, Green } public class Paint { Color c = Color.Red; } }\n",
            ),
            (
                "src/Size.cs",
                "namespace N { public enum Size\n{ Small,\n Big } public class Box { Size s = Size.Big; } }\n",
            ),
        ],
    );
        assert_read_matches_refs(&fx, "N.Color", 2);
        assert_read_rows(
            &fx,
            "N.Color",
            &["uses-member src/Color.cs:1", "uses-type src/Color.cs:1"],
            2,
        );
        assert_read_rows(&fx, "N.Color.Red", &["uses-member src/Color.cs:1"], 1);
        assert_read_rows(
            &fx,
            "N.Size",
            &["uses-member src/Size.cs:3", "uses-type src/Size.cs:3"],
            2,
        );
        assert_read_rows(&fx, "N.Size.Big", &["uses-member src/Size.cs:3"], 1);
    })
}

/// `(kind, from_file, from_line, to)` of each marked edge, with its value.
fn marked_edges(graph: &Value) -> Vec<String> {
    graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| {
            e.get("inside").map(|v| {
                format!(
                    "{} {}:{} {} {}",
                    e["kind"].as_str().unwrap(),
                    e["from_file"].as_str().unwrap(),
                    e["from_line"],
                    e["to"].as_str().unwrap(),
                    v.as_str().unwrap()
                )
            })
        })
        .collect()
}

#[test]
fn read_containment_ac_5_the_graph_marks_exactly_the_inside_edges() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new(
            "ac5",
            &[
                ("src/rec.js", RECURSION_JS),
                ("src/Node.cs", NODE_CS),
                (
                    "src/Alpha.cs",
                    "namespace N { public class Alpha { } public class Beta : Alpha { } }\n",
                ),
            ],
        );
        let text = fx.graph_text();
        assert!(text.starts_with(r#"{"schema_version":5,"#), "{text}");
        let mut marked = marked_edges(&fx.graph());
        marked.sort();
        assert_eq!(
            marked,
            vec![
                "call src/rec.js:1 src/rec.js#seven target",
                "call src/rec.js:3 src/rec.js#eight target",
                "call src/rec.js:5 src/rec.js#nine target",
                "uses-type src/Node.cs:1 N.Node target",
                "uses-type src/Node.cs:1 N.Node target",
            ]
        );
        assert_eq!(
            text.matches(r#","inside":"target"}"#).count(),
            5,
            "the key is the last key of its edge: {text}"
        );
        assert!(!text.contains(r#""inside":"enum""#), "{text}");
    })
}

fn cache(fx: &Fixture) -> Value {
    let text = fs::read_to_string(fx.graph_dir().join("fragments-v65.json")).expect("read cache");
    serde_json::from_str(&text).expect("cache json")
}

fn is_point(v: &Value) -> bool {
    v.as_array()
        .is_some_and(|p| p.len() == 2 && p.iter().all(Value::is_u64))
}

#[test]
fn read_containment_ac_6_every_record_carries_its_parser_points() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new(
            "ac6",
            &[
                ("src/rec.js", RECURSION_JS),
                (
                    "src/foo.ts",
                    "export class Foo {}\nexport const f = () => new Foo();\n",
                ),
                ("Cargo.toml", CARGO_TOML),
                ("src/lib.rs", RECURSION_RS),
                ("src/Node.cs", NODE_CS),
            ],
        );
        let cache = cache(&fx);
        let entries = cache["entries"].as_object().expect("entries");
        let mut seen = 0;
        for (file, entry) in entries {
            let fragment = &entry["fragment"];
            let (defs, refs) = if fragment.get("rs").is_some() {
                ("items", "sites")
            } else {
                ("defs", "refs")
            };
            for def in fragment[defs].as_array().expect("defs") {
                assert!(
                    is_point(&def["startAt"]) && is_point(&def["endAt"]),
                    "{file}: {def}"
                );
                seen += 1;
            }
            for r in fragment[refs].as_array().expect("refs") {
                assert!(is_point(&r["at"]), "{file}: {r}");
                assert_eq!(
                    r["at"][0].as_u64().unwrap() + 1,
                    r["line"].as_u64().unwrap(),
                    "{file}: the point sits on the record's line: {r}"
                );
                seen += 1;
            }
        }
        assert!(seen >= 10, "{cache}");
    })
}

#[test]
fn read_containment_ac_6_a_previous_generation_gains_the_marker_on_the_next_map() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new("ac6-prior", &[("src/rec.js", RECURSION_JS)]);
        let dir = fx.graph_dir();
        fs::rename(
            dir.join("fragments-v65.json"),
            dir.join("fragments-v53.json"),
        )
        .unwrap();
        fs::rename(
            dir.join("fragments-index-v65.json"),
            dir.join("fragments-index-v53.json"),
        )
        .unwrap();
        write_schema_3(&fx);
        fx.map();
        assert!(dir.join("fragments-v65.json").exists());
        assert!(dir.join("fragments-index-v65.json").exists());
        assert!(!dir.join("fragments-v53.json").exists());
        assert!(!dir.join("fragments-index-v53.json").exists());
        assert!(fx.graph_text().starts_with(r#"{"schema_version":5,"#));
        assert_eq!(marked_edges(&fx.graph()).len(), 3);
        assert_read_rows(&fx, "src/rec.js#nine", &["call src/rec.js:5"], 2);
    })
}

/// Rewrites `graph.json` into the shape an earlier build writes: schema 3
/// and no `inside` key.
fn write_schema_3(fx: &Fixture) {
    let path = fx.graph_dir().join("graph.json");
    let text = fx.graph_text();
    let old = text
        .replacen(r#"{"schema_version":5,"#, r#"{"schema_version":3,"#, 1)
        .replace(r#","inside":"target""#, "")
        .replace(r#","inside":"enum""#, "");
    assert!(old.starts_with(r#"{"schema_version":3,"#));
    assert!(!old.contains(r#""inside""#));
    fs::write(path, old).unwrap();
}

#[test]
fn read_containment_ac_7_an_older_graph_requires_a_rebuild() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new(
            "ac7",
            &[("src/rec.js", RECURSION_JS), ("src/Node.cs", NODE_CS)],
        );
        write_schema_3(&fx);
        let refused = fx.run(&["read", "src/rec.js#nine"]);
        assert_ne!(refused.status.code(), Some(0), "{refused:?}");

        fx.map();
        assert!(fx.graph_text().starts_with(r#"{"schema_version":5,"#));
        assert_read_rows(&fx, "src/rec.js#nine", &["call src/rec.js:5"], 2);
        assert_read_rows(&fx, "src/rec.js#seven", &[], 1);
    })
}

#[test]
fn read_containment_ac_7_an_unparseable_marker_stops_read_like_any_malformed_graph() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new("ac7-bad", &[("src/rec.js", RECURSION_JS)]);
        let path = fx.graph_dir().join("graph.json");
        let text = fx
            .graph_text()
            .replacen(r#""inside":"target""#, r#""inside":"outer""#, 1);
        fs::write(&path, text).unwrap();
        let out = fx.run(&["read", "src/rec.js#nine"]);
        assert_ne!(out.status.code(), Some(0), "{out:?}");
    })
}
