//! Deeply nested C# files: read up to the limit, skipped and named above it.

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use devscout_rs::freshness::record::ArtifactIdentity;
use fixture::{stdout_of, Fixture};
use serde_json::{json, Value};

struct Shape {
    name: &'static str,
    /// A count below the limit, which maps.
    maps: usize,
    source: fn(usize) -> String,
}

fn method(body: &str) -> String {
    format!("class A {{ object M(object x) {{ {body} }} }}\n")
}

fn wrapped(open: &str, close: &str, count: usize) -> String {
    let (open, close) = (open.repeat(count), close.repeat(count));
    method(&format!("return {open}x{close};"))
}

const EXPRESSIONS: &[Shape] = &[
    Shape {
        name: "Parentheses",
        maps: 2_600,
        source: |n| wrapped("(", ")", n),
    },
    Shape {
        name: "Plus",
        maps: 2_600,
        source: |n| wrapped("", " + x", n),
    },
    Shape {
        name: "Coalesce",
        maps: 2_600,
        source: |n| wrapped("x ?? ", "", n),
    },
    Shape {
        name: "Unary",
        maps: 2_600,
        source: |n| wrapped("!", "", n),
    },
    Shape {
        name: "Casts",
        maps: 2_600,
        source: |n| wrapped("(object)", "", n),
    },
    Shape {
        name: "Conditional",
        maps: 2_600,
        source: |n| wrapped("x == null ? x : ", "", n),
    },
];

const CALLS: &[Shape] = &[
    Shape {
        name: "Members",
        maps: 1_750,
        source: |n| wrapped("", ".P", n),
    },
    Shape {
        name: "Calls",
        maps: 870,
        source: |n| wrapped("", ".F()", n),
    },
    Shape {
        name: "Arguments",
        maps: 870,
        source: |n| wrapped("F(", ")", n),
    },
    Shape {
        name: "New",
        maps: 870,
        source: |n| wrapped("new B(", ")", n),
    },
    Shape {
        name: "Initializers",
        maps: 870,
        source: |n| wrapped("new B { P = ", " }", n),
    },
    Shape {
        name: "Index",
        maps: 870,
        source: |n| wrapped("x[", "]", n),
    },
    Shape {
        name: "Lambdas",
        maps: 650,
        source: |n| {
            method(&format!(
                "return F({}x{});",
                "() => F(".repeat(n),
                ")".repeat(n)
            ))
        },
    },
];

const DECLARATIONS: &[Shape] = &[
    Shape {
        name: "Switch",
        maps: 1_300,
        source: |n| wrapped("x switch { _ => ", " }", n),
    },
    Shape {
        name: "Blocks",
        maps: 2_600,
        source: |n| method(&("{".repeat(n) + &"}".repeat(n))),
    },
    Shape {
        name: "ElseIf",
        maps: 2_600,
        source: |n| {
            method(&("if (x == null) { } ".to_string() + &"else if (x == null) { } ".repeat(n)))
        },
    },
    Shape {
        name: "Generics",
        maps: 1_300,
        source: |n| format!("class A {{ {}int{} f; }}\n", "L<".repeat(n), ">".repeat(n)),
    },
    Shape {
        name: "Classes",
        maps: 1_300,
        source: |n| "class A { ".repeat(n) + &"}".repeat(n) + "\n",
    },
    Shape {
        name: "Namespaces",
        maps: 1_300,
        source: |n| "namespace N { ".repeat(n) + &"}".repeat(n) + "\n",
    },
];

/// Conditions of a directive, which are evaluated before there is a tree.
const CONDITIONS: &[Shape] = &[
    Shape {
        name: "ConditionGroups",
        maps: 3_900,
        source: |n| format!("#if {}A{}\n#endif\n", "(".repeat(n), ")".repeat(n)),
    },
    Shape {
        name: "ConditionNegations",
        maps: 3_900,
        source: |n| format!("#if A\n#elif {}A\n#endif\n", "! ".repeat(n)),
    },
];

/// Shapes that add no level for each repetition, so no count is refused.
const FLAT: &[Shape] = &[
    Shape {
        name: "Conditions",
        maps: 6_000,
        source: |n| "#if A\n".repeat(n) + &"#endif\n".repeat(n),
    },
    Shape {
        name: "ConditionTerms",
        maps: 6_000,
        source: |n| {
            format!(
                "#if {}(A) // {}\n#endif\n",
                "(A) || ".repeat(n),
                "(".repeat(n)
            )
        },
    },
    Shape {
        name: "ConditionInComment",
        maps: 6_000,
        source: |n| format!("/*\n#if {}\n*/\n", "(".repeat(n)),
    },
    Shape {
        name: "ConditionNotReached",
        maps: 6_000,
        source: |n| format!("#if !A\n#elif {}\n#endif\n", "(".repeat(n)),
    },
    Shape {
        name: "Interpolation",
        maps: 6_000,
        source: |n| {
            let (open, close) = ("$\"{".repeat(n), "}\"".repeat(n));
            method(&format!("return {open}x{close};"))
        },
    },
];

const RECURSIVE: [&[Shape]; 4] = [EXPRESSIONS, CALLS, DECLARATIONS, CONDITIONS];

/// Above the limit for every recursive shape.
const REFUSED: usize = 4_500;

impl Shape {
    fn path(&self) -> String {
        format!("src/{}.cs", self.name)
    }

    /// The nested text between two plain classes, which must both be indexed.
    fn file(&self, count: usize) -> String {
        let nested = (self.source)(count);
        format!(
            "class First{0} {{ }}\n{nested}class Last{0} {{ }}\n",
            self.name
        )
    }

    fn is_indexed(&self, graph: &str) -> bool {
        // The parser recovers this shape as one error up to the end of the file.
        let last = (self.name != "Interpolation").then_some("Last");
        std::iter::once("First")
            .chain(last)
            .all(|part| graph.contains(&format!("\"{part}{}\"", self.name)))
    }
}

fn repository(files: &[(String, String)]) -> Fixture {
    let fx = Fixture::empty("deep-csharp");
    for (path, text) in files {
        fx.write(path, text);
    }
    fx.commit_all("init");
    let init = fx.run(&["init", "--no-hooks", "--no-map"]);
    assert!(init.status.success(), "{init:?}");
    fx
}

fn neighbours() -> Vec<(String, String)> {
    (0..50)
        .map(|n| (format!("src/N{n}.cs"), format!("class Near{n} {{ }}\n")))
        .collect()
}

fn map(fx: &Fixture) -> String {
    let out = fx.run(&["map", "."]);
    assert!(out.status.success(), "{out:?}");
    stdout_of(&out)
}

fn graph(fx: &Fixture) -> String {
    fx.read_abs(&fx.graph_path())
}

fn each_maps_alone(shapes: &[Shape]) {
    for shape in shapes {
        let fx = repository(&[(shape.path(), shape.file(shape.maps))]);
        let out = map(&fx);
        assert!(!out.contains("skipped"), "{}: {out}", shape.name);
        assert!(shape.is_indexed(&graph(&fx)), "{}", shape.name);
    }
}

#[test]
fn deep_csharp_ac_5_files_below_the_limit_map_expressions() {
    crate::test_process::run_test(None, || each_maps_alone(EXPRESSIONS))
}

#[test]
fn deep_csharp_ac_5_files_below_the_limit_map_calls() {
    crate::test_process::run_test(None, || each_maps_alone(CALLS))
}

#[test]
fn deep_csharp_ac_5_files_below_the_limit_map_declarations() {
    crate::test_process::run_test(None, || each_maps_alone(DECLARATIONS))
}

#[test]
fn deep_csharp_ac_5_files_below_the_limit_map_conditions() {
    crate::test_process::run_test(None, || each_maps_alone(CONDITIONS))
}

#[test]
fn deep_csharp_ac_5_files_below_the_limit_map_flat_shapes() {
    crate::test_process::run_test(None, || each_maps_alone(FLAT))
}

#[test]
fn deep_csharp_ac_5_files_below_the_limit_map_beside_neighbours() {
    crate::test_process::run_test(None, || {
        let shapes = || RECURSIVE.into_iter().flatten().chain(FLAT);
        let mut files = neighbours();
        files.extend(shapes().map(|shape| (shape.path(), shape.file(shape.maps))));
        let fx = repository(&files);
        let out = map(&fx);
        assert!(!out.contains("skipped"), "{out}");
        let graph = graph(&fx);
        for shape in shapes() {
            assert!(shape.is_indexed(&graph), "{}", shape.name);
        }
        assert!((0..50).all(|n| graph.contains(&format!("\"Near{n}\""))));
    })
}

#[test]
fn deep_csharp_ac_5_over_the_limit_is_skipped() {
    crate::test_process::run_test(None, || {
        let mut files = neighbours();
        let shapes = || RECURSIVE.into_iter().flatten();
        files.extend(shapes().map(|shape| (shape.path(), shape.file(REFUSED))));
        let fx = repository(&files);
        let out = map(&fx);
        let skipped = out.lines().find(|line| line.starts_with("skipped: "));
        let start = format!("skipped: {} files nested too deeply (", shapes().count());
        assert!(
            skipped.is_some_and(|line| line.starts_with(&start)),
            "{out}"
        );
        let graph = graph(&fx);
        for shape in shapes() {
            assert!(!shape.is_indexed(&graph), "{}", shape.name);
        }
        assert!((0..50).all(|n| graph.contains(&format!("\"Near{n}\""))));
        assert_eq!(
            map(&fx).lines().nth(1),
            skipped,
            "a second map says it again"
        );
    })
}

/// One skipped file, one plain neighbour.
fn one_skipped() -> Fixture {
    let deep = &EXPRESSIONS[0];
    let fx = repository(&[
        (deep.path(), deep.file(REFUSED)),
        ("src/Near.cs".to_string(), "class Near { }\n".to_string()),
    ]);
    map(&fx);
    fx
}

const LINE: &str = "skipped: 1 file nested too deeply (src/Parentheses.cs)";

#[test]
fn deep_csharp_ac_5_empty_answer_carries_the_note() {
    crate::test_process::run_test(None, || {
        let fx = one_skipped();
        for args in [
            ["refs", "Near"],
            ["refs", "LastParentheses"],
            ["tests", "Near"],
            ["find", "LastParentheses"],
        ] {
            let out = stdout_of(&fx.run(&args));
            assert!(
                out.contains(&format!("index coverage: {LINE}")),
                "{args:?}: {out}"
            );
        }
        let out = stdout_of(&fx.run(&["refs", "Near", "--json"]));
        let answer: Value = serde_json::from_str(&out).unwrap();
        let coverage = &answer["indexCoverage"];
        assert_eq!(coverage["skippedFiles"], json!(["src/Parentheses.cs"]));
        assert_eq!(coverage["skippedFileCount"], 1);
    })
}

#[test]
fn deep_csharp_ac_5_agent_purpose_keeps_the_line() {
    crate::test_process::run_test(None, || {
        let fx = one_skipped();
        let path = ".git/scout/index/manifest.json";
        let mut manifest: Value = serde_json::from_str(&fx.read(path)).unwrap();
        let entry = &mut manifest["entries"]["src/Parentheses.cs"];
        entry["source"] = json!("agent");
        entry["purpose"] = json!("a generated table");
        fx.write(path, &manifest.to_string());
        // The record certifies the manifest file, so it follows the edit.
        let mut record = fx.record();
        record["artifacts"]["manifest"] = json!(ArtifactIdentity::of(&fx.root.join(path)));
        std::fs::write(fx.record_path(), record.to_string()).unwrap();
        for _ in 0..2 {
            let out = map(&fx);
            assert!(out.lines().any(|line| line == LINE), "{out}");
        }
        assert!(fx.read(path).contains("a generated table"));
    })
}

#[test]
fn deep_csharp_ac_5_a_repaired_file_is_indexed() {
    crate::test_process::run_test(None, || {
        let fx = one_skipped();
        let deep = &EXPRESSIONS[0];
        fx.write(&deep.path(), &deep.file(3));
        assert!(!map(&fx).contains("skipped"));
        assert!(deep.is_indexed(&graph(&fx)));
        let out = stdout_of(&fx.run(&["refs", "Near"]));
        assert!(!out.contains("skipped"), "{out}");
    })
}

fn single_file(fx: &Fixture, args: &[&str]) -> std::process::Output {
    fx.devscout_in(&fx.root)
        .args(args)
        .env("SCOUT_EXPERIMENTAL", "at")
        .output()
        .unwrap()
}

#[test]
fn deep_csharp_ac_5_single_file_verbs_name_the_limit() {
    crate::test_process::run_test(None, || {
        let fx = one_skipped();
        for args in [
            &["at", "src/Parentheses.cs:1"][..],
            &["spans", "src/Parentheses.cs"],
            &["parse", "src/Parentheses.cs"],
            &["extract-dump", "src/Parentheses.cs"],
        ] {
            let out = single_file(&fx, args);
            let text = stdout_of(&out) + &String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(1), "{args:?}: {text}");
            assert!(
                text.contains("the limit is 4000 levels"),
                "{args:?}: {text}"
            );
        }
        let deep = &EXPRESSIONS[0];
        fx.write(&deep.path(), &deep.file(deep.maps));
        for args in [
            &["at", "src/Parentheses.cs:2"][..],
            &["spans", "src/Parentheses.cs"],
            &["extract-dump", "src/Parentheses.cs"],
        ] {
            let out = single_file(&fx, args);
            assert!(out.status.success(), "{args:?}: {:?}", out.status);
            assert!(stdout_of(&out).contains("Parentheses"), "{args:?}");
        }
    })
}

#[test]
fn deep_csharp_ac_5_rust_and_typescript_map() {
    crate::test_process::run_test(None, || {
        let n = 20_000;
        let nested = |open: &str, close: &str| open.repeat(n) + "1" + &close.repeat(n);
        let files = [
            (
                "src/deep.rs",
                format!("fn deep_rust() -> i32 {{ {} }}\n", nested("(", ")")),
            ),
            (
                "src/blocks.rs",
                format!(
                    "fn rust_blocks() {{ {}{} }}\n",
                    "{".repeat(n),
                    "}".repeat(n)
                ),
            ),
            (
                "src/deep.ts",
                format!("export const deepScript = {};\n", nested("(", ")")),
            ),
            (
                "src/arrays.ts",
                format!("export const deepArrays = {};\n", nested("[", "]")),
            ),
        ]
        .map(|(path, text)| (path.to_string(), text));
        let fx = repository(&files);
        let out = map(&fx);
        assert!(!out.contains("skipped"), "{out}");
        let graph = graph(&fx);
        for name in ["deep_rust", "rust_blocks", "deepScript", "deepArrays"] {
            assert!(graph.contains(name), "{name}");
        }
    })
}
