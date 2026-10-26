//! The `at` verb against the enclosing-declaration fixtures.
//!
//! Every expected row is written out literally here, and none is computed by a
//! second walk of the tree. SAFETY: every spawned process gets `HOME`,
//! `SCOUT_REGISTRY` and `SCOUT_CONTENT_DB` pointed at a fresh temp dir, and
//! `SCOUT_EXPERIMENTAL` is set or removed explicitly, so the operator's
//! settings and shell never reach the run.

#[path = "enclosing_declaration/method_names.rs"]
mod method_names;
mod test_process;

#[path = "enclosing_declaration/decorator_spans.rs"]
mod decorator_spans;

use std::fs;
use std::path::Path;
use std::process::{Output, Stdio};

const FIXTURES: &str = "fixtures/enclosing-declaration";
const AT_USAGE: &str = "usage: devscout at <file>:<line> [--json]";
const OFF_REFUSAL: &str = "error: `at` is Experimental; set SCOUT_EXPERIMENTAL=at to turn it on\n";
const MALFORMED_REFUSAL: &str = "error: SCOUT_EXPERIMENTAL must be a comma-separated list of \
lowercase names, for example SCOUT_EXPERIMENTAL=at\n";

struct Repo {
    root: test_process::TestPath,
    home: test_process::TestPath,
}

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-enclosing-{prefix}")))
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
// operator. The repository only has to exist for root discovery and for the
// ignore query `map` runs.
fn bootstrap_initial_commit(dir: &Path) {
    const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
    let output = test_process::git_command()
        .args(["commit-tree", EMPTY_TREE, "-m", "init"])
        .env("GIT_AUTHOR_NAME", "devscout-test")
        .env("GIT_AUTHOR_EMAIL", "devscout-test@example.com")
        .env("GIT_COMMITTER_NAME", "devscout-test")
        .env("GIT_COMMITTER_EMAIL", "devscout-test@example.com")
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

impl Repo {
    /// Copies the named fixture files into a fresh git repository, keeping
    /// each file's path under the fixture directory.
    fn build(files: &[&str]) -> Repo {
        let base = temp_dir("repo");
        let root = base.join("repo");
        let home = base.join("home");
        fs::create_dir_all(&root).expect("create repo dir");
        fs::create_dir_all(&home).expect("create home dir");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURES);
        for file in files {
            let to = root.join(file);
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).expect("create fixture directory");
            }
            fs::copy(source.join(file), to).expect("copy fixture file");
        }
        run_git(&root, &["init", "-q", "."]);
        bootstrap_initial_commit(&root);
        Repo { root, home }
    }

    fn run_in(&self, cwd: &Path, args: &[&str], experimental: Option<&str>) -> Output {
        let mut command = test_process::devscout_command();
        command
            .args(args)
            .current_dir(cwd)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"));
        match experimental {
            Some(value) => {
                command.env("SCOUT_EXPERIMENTAL", value);
            }
            None => {
                command.env_remove("SCOUT_EXPERIMENTAL");
            }
        }
        command.output().expect("devscout must run")
    }

    fn run(&self, args: &[&str], experimental: Option<&str>) -> Output {
        self.run_in(&self.root, args, experimental)
    }

    /// A run with the switch on.
    fn at(&self, position: &str) -> Output {
        self.run(&["at", position], Some("at"))
    }

    fn map(&self) {
        let init = self.run(&["init", "--no-hooks", "--no-map"], None);
        assert!(init.status.success(), "init failed: {init:?}");
        let map = self.run(&["map", "."], None);
        assert!(map.status.success(), "map failed: {map:?}");
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is utf-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is utf-8")
}

fn expect_rows(output: &Output, rows: &[&str]) {
    assert_eq!(output.status.code(), Some(0), "status: {output:?}");
    assert_eq!(stderr(output), "", "stderr: {output:?}");
    let expected: String = rows.iter().map(|row| format!("{row}\n")).collect();
    assert_eq!(stdout(output), expected);
}

fn expect_empty(output: &Output, position: &str) {
    assert_eq!(output.status.code(), Some(3), "status: {output:?}");
    assert_eq!(stderr(output), "", "stderr: {output:?}");
    assert_eq!(
        stdout(output),
        format!("no declaration encloses {position}\n")
    );
}

fn expect_refusal(output: &Output, text: &str) {
    assert_eq!(output.status.code(), Some(1), "status: {output:?}");
    assert_eq!(stderr(output), "", "stderr: {output:?}");
    assert_eq!(stdout(output), text);
}

#[test]
fn enclosing_declaration_ac_1_a_csharp_chain_names_each_declaration_form() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["csharp/BlockNamespace.cs", "csharp/FileScoped.cs"]);
        let file = "csharp/BlockNamespace.cs";

        expect_rows(
            &repo.at(&format!("{file}:40")),
            &[
                "csharp/BlockNamespace.cs:40-45 method Ns.Outer.Inner.Run",
                "csharp/BlockNamespace.cs:38-46 class Ns.Outer.Inner",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:42")),
            &[
                "csharp/BlockNamespace.cs:42-42 local-function Ns.Outer.Inner.Run.Local",
                "csharp/BlockNamespace.cs:40-45 method Ns.Outer.Inner.Run",
                "csharp/BlockNamespace.cs:38-46 class Ns.Outer.Inner",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:43")),
            &[
                "csharp/BlockNamespace.cs:40-45 method Ns.Outer.Inner.Run",
                "csharp/BlockNamespace.cs:38-46 class Ns.Outer.Inner",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:7")),
            &[
                "csharp/BlockNamespace.cs:7-9 constructor Ns.Outer.Outer",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:11")),
            &[
                "csharp/BlockNamespace.cs:11-13 destructor Ns.Outer.~Outer",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:17")),
            &[
                "csharp/BlockNamespace.cs:15-19 property Ns.Outer.Value",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:21")),
            &[
                "csharp/BlockNamespace.cs:21-21 indexer Ns.Outer.this",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:23")),
            &[
                "csharp/BlockNamespace.cs:23-23 operator Ns.Outer.operator+",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:25")),
            &[
                "csharp/BlockNamespace.cs:25-25 operator Ns.Outer.operator int",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:29")),
            &[
                "csharp/BlockNamespace.cs:27-31 event Ns.Outer.Changed",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:33")),
            &[
                "csharp/BlockNamespace.cs:33-36 method Ns.Outer.Work",
                "csharp/BlockNamespace.cs:5-47 class Ns.Outer",
            ],
        );
        expect_rows(
            &repo.at(&format!("{file}:10")),
            &["csharp/BlockNamespace.cs:5-47 class Ns.Outer"],
        );
        expect_empty(&repo.at(&format!("{file}:1")), &format!("{file}:1"));

        expect_rows(
            &repo.at("csharp/FileScoped.cs:6"),
            &[
                "csharp/FileScoped.cs:5-7 method Ns.Shelf.Box.Put",
                "csharp/FileScoped.cs:3-8 class Ns.Shelf.Box",
            ],
        );
    })
}

#[test]
fn enclosing_declaration_ac_1_a_crlf_file_keeps_the_same_rows() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["csharp/FileScoped.cs"]);
        let source =
            fs::read_to_string(repo.root.join("csharp/FileScoped.cs")).expect("read fixture");
        fs::write(repo.root.join("crlf.cs"), source.replace('\n', "\r\n")).expect("write");
        expect_rows(
            &repo.at("crlf.cs:6"),
            &[
                "crlf.cs:5-7 method Ns.Shelf.Box.Put",
                "crlf.cs:3-8 class Ns.Shelf.Box",
            ],
        );
        expect_refusal(
            &repo.at("crlf.cs:99"),
            "error: crlf.cs: line 99 is past the last line (8)\n",
        );
    })
}

#[test]
fn enclosing_declaration_ac_2_a_typescript_chain_names_each_declaration_form() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&[
            "typescript/widget.ts",
            "typescript/handlers.ts",
            "typescript/anonymous.ts",
            "typescript/shapes.ts",
            "typescript/panel.tsx",
        ]);

        expect_rows(
            &repo.at("typescript/widget.ts:5"),
            &[
                "typescript/widget.ts:4-7 method Widget.render",
                "typescript/widget.ts:1-16 class Widget",
            ],
        );
        expect_rows(
            &repo.at("typescript/widget.ts:2"),
            &[
                "typescript/widget.ts:2-2 constructor Widget.constructor",
                "typescript/widget.ts:1-16 class Widget",
            ],
        );
        expect_rows(
            &repo.at("typescript/widget.ts:9"),
            &[
                "typescript/widget.ts:9-11 method Widget.size",
                "typescript/widget.ts:1-16 class Widget",
            ],
        );
        expect_rows(
            &repo.at("typescript/widget.ts:13"),
            &[
                "typescript/widget.ts:13-15 arrow Widget.handle",
                "typescript/widget.ts:1-16 class Widget",
            ],
        );
        expect_rows(
            &repo.at("typescript/handlers.ts:3"),
            &["typescript/handlers.ts:2-4 method handlers.onSubmit"],
        );
        expect_rows(
            &repo.at("typescript/handlers.ts:6"),
            &["typescript/handlers.ts:5-7 arrow handlers.onCancel"],
        );
        expect_rows(
            &repo.at("typescript/handlers.ts:12"),
            &[
                "typescript/handlers.ts:11-13 arrow outer.inner",
                "typescript/handlers.ts:10-15 function outer",
            ],
        );
        expect_rows(
            &repo.at("typescript/anonymous.ts:3"),
            &["typescript/anonymous.ts:1-5 arrow run"],
        );
        expect_rows(
            &repo.at("typescript/shapes.ts:2"),
            &["typescript/shapes.ts:1-3 namespace Ship"],
        );
        expect_rows(
            &repo.at("typescript/shapes.ts:6"),
            &[
                "typescript/shapes.ts:6-6 method Hull.seal",
                "typescript/shapes.ts:5-7 interface Hull",
            ],
        );
        expect_rows(
            &repo.at("typescript/shapes.ts:10"),
            &["typescript/shapes.ts:9-11 enum Deck"],
        );
        expect_rows(
            &repo.at("typescript/shapes.ts:13"),
            &["typescript/shapes.ts:13-13 type Load"],
        );
        expect_rows(
            &repo.at("typescript/shapes.ts:16"),
            &["typescript/shapes.ts:15-17 function default"],
        );
        expect_rows(
            &repo.at("typescript/panel.tsx:3"),
            &[
                "typescript/panel.tsx:2-4 arrow Panel.handleClick",
                "typescript/panel.tsx:1-6 function Panel",
            ],
        );
    })
}

#[test]
fn enclosing_declaration_ac_2_a_non_ascii_file_keeps_the_same_rows() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&[]);
        fs::write(
        repo.root.join("nonascii.ts"),
        "// \u{da}\u{10d}et z\u{e1}kazn\u{ed}ka\nexport function spo\u{10d}ti(cena: number) {\n  const zaokrouhli = () => Math.round(cena);\n  return zaokrouhli();\n}\n",
    )
    .expect("write the non-ASCII fixture");
        expect_rows(
            &repo.at("nonascii.ts:3"),
            &[
                "nonascii.ts:3-3 arrow spo\u{10d}ti.zaokrouhli",
                "nonascii.ts:2-5 function spo\u{10d}ti",
            ],
        );
    })
}

#[test]
fn enclosing_declaration_ac_2_a_typescript_signature_chain_names_each_form() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["typescript/declarations.ts"]);

        expect_rows(
            &repo.at("typescript/declarations.ts:2"),
            &[
                "typescript/declarations.ts:2-2 method Base.run",
                "typescript/declarations.ts:1-3 class Base",
            ],
        );
        expect_rows(
            &repo.at("typescript/declarations.ts:6"),
            &["typescript/declarations.ts:5-7 function stream"],
        );
        expect_rows(
            &repo.at("typescript/declarations.ts:9"),
            &["typescript/declarations.ts:9-9 function overload"],
        );
        expect_rows(
            &repo.at("typescript/declarations.ts:12"),
            &["typescript/declarations.ts:11-13 function overload"],
        );
        expect_rows(
            &repo.at("typescript/declarations.ts:15"),
            &["typescript/declarations.ts:15-15 function declared"],
        );
        expect_rows(
            &repo.at("typescript/declarations.ts:18"),
            &["typescript/declarations.ts:17-19 namespace Legacy"],
        );
        expect_empty(
            &repo.at("typescript/declarations.ts:22"),
            "typescript/declarations.ts:22",
        );
        expect_rows(
            &repo.at("typescript/declarations.ts:27"),
            &["typescript/declarations.ts:26-28 method go"],
        );
    })
}

#[test]
fn enclosing_declaration_ac_3_every_javascript_extension_parses_with_its_grammar() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&[
            "javascript/module.js",
            "javascript/module.jsx",
            "javascript/module.mjs",
            "javascript/module.cjs",
        ]);
        for file in [
            "javascript/module.js",
            "javascript/module.jsx",
            "javascript/module.mjs",
            "javascript/module.cjs",
        ] {
            let cases = [
                (
                    "3",
                    vec![
                        format!("{file}:2-4 method Shelf.open"),
                        format!("{file}:1-5 class Shelf"),
                    ],
                ),
                (
                    "9",
                    vec![
                        format!("{file}:8-10 arrow stock.count"),
                        format!("{file}:7-12 function stock"),
                    ],
                ),
                ("16", vec![format!("{file}:15-17 method ledger.record")]),
            ];
            for (line, rows) in cases {
                let expected: Vec<&str> = rows.iter().map(String::as_str).collect();
                expect_rows(&repo.at(&format!("{file}:{line}")), &expected);
            }
        }
    })
}

#[test]
fn enclosing_declaration_ac_4_a_rust_chain_names_each_item_form() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["rust/lib.rs"]);

        expect_rows(
            &repo.at("rust/lib.rs:8"),
            &[
                "rust/lib.rs:7-9 fn shelf::Widget::new",
                "rust/lib.rs:6-10 impl shelf::Widget",
                "rust/lib.rs:1-17 mod shelf",
            ],
        );
        expect_rows(
            &repo.at("rust/lib.rs:14"),
            &[
                "rust/lib.rs:13-15 fn shelf::Widget::default",
                "rust/lib.rs:12-16 impl shelf::Widget",
                "rust/lib.rs:1-17 mod shelf",
            ],
        );
        expect_rows(
            &repo.at("rust/lib.rs:20"),
            &[
                "rust/lib.rs:20-20 fn Store::get",
                "rust/lib.rs:19-24 trait Store",
            ],
        );
        expect_rows(
            &repo.at("rust/lib.rs:22"),
            &[
                "rust/lib.rs:21-23 fn Store::put",
                "rust/lib.rs:19-24 trait Store",
            ],
        );
        expect_rows(
            &repo.at("rust/lib.rs:28"),
            &[
                "rust/lib.rs:27-30 fn outer::inner",
                "rust/lib.rs:26-32 fn outer",
            ],
        );
        expect_rows(
            &repo.at("rust/lib.rs:29"),
            &[
                "rust/lib.rs:27-30 fn outer::inner",
                "rust/lib.rs:26-32 fn outer",
            ],
        );
        expect_rows(
            &repo.at("rust/lib.rs:34"),
            &["rust/lib.rs:34-36 macro pick"],
        );
        expect_rows(
            &repo.at("rust/lib.rs:38"),
            &["rust/lib.rs:38-40 enum Level"],
        );
        expect_rows(
            &repo.at("rust/lib.rs:43"),
            &["rust/lib.rs:43-48 struct Marked"],
        );
        expect_rows(
            &repo.at("rust/lib.rs:44"),
            &["rust/lib.rs:43-48 struct Marked"],
        );
        expect_empty(&repo.at("rust/lib.rs:42"), "rust/lib.rs:42");
        expect_rows(
            &repo.at("rust/lib.rs:52"),
            &["rust/lib.rs:50-52 struct Boxed"],
        );
        expect_rows(
            &repo.at("rust/lib.rs:55"),
            &[
                "rust/lib.rs:55-57 fn Boxed::clone",
                "rust/lib.rs:54-58 impl Boxed",
            ],
        );
        expect_rows(
            &repo.at("rust/lib.rs:61"),
            &[
                "rust/lib.rs:61-63 fn (u32, u32)::total",
                "rust/lib.rs:60-64 impl (u32, u32)",
            ],
        );
        expect_empty(&repo.at("rust/lib.rs:66"), "rust/lib.rs:66");
    })
}

#[test]
fn enclosing_declaration_ac_5_rows_are_innermost_first_and_keep_source_order() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["typescript/siblings.ts"]);

        expect_rows(
            &repo.at("typescript/siblings.ts:2"),
            &[
                "typescript/siblings.ts:2-2 arrow pair.left",
                "typescript/siblings.ts:2-2 arrow pair.right",
                "typescript/siblings.ts:1-4 function pair",
            ],
        );
        expect_rows(
            &repo.at("typescript/siblings.ts:8"),
            &[
                "typescript/siblings.ts:8-8 arrow level.middle.deep",
                "typescript/siblings.ts:7-10 arrow level.middle",
                "typescript/siblings.ts:6-12 function level",
            ],
        );
        let json = repo.run(&["at", "typescript/siblings.ts:2", "--json"], Some("at"));
        let answer: serde_json::Value = serde_json::from_str(&stdout(&json)).expect("json answer");
        let chain = answer["chain"].as_array().expect("chain array");
        assert_eq!(chain[0]["depth"], 1);
        assert_eq!(chain[1]["depth"], 1);
        assert_eq!(chain[2]["depth"], 0);
    })
}

#[test]
fn enclosing_declaration_ac_6_the_two_answer_shapes_agree() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["csharp/FileScoped.cs"]);

        let hit = repo.run(&["at", "csharp/FileScoped.cs:6", "--json"], Some("at"));
        assert_eq!(hit.status.code(), Some(0));
        assert_eq!(stderr(&hit), "");
        assert_eq!(
            stdout(&hit),
            "{\"schema_version\":1,\"file\":\"csharp/FileScoped.cs\",\"line\":6,\"chain\":[\
         {\"kind\":\"method\",\"name\":\"Ns.Shelf.Box.Put\",\"startLine\":5,\"endLine\":7,\
         \"depth\":1},{\"kind\":\"class\",\"name\":\"Ns.Shelf.Box\",\"startLine\":3,\
         \"endLine\":8,\"depth\":0}],\"parseErrors\":false,\"outcome\":\"hit\"}\n"
        );

        let zero = repo.run(&["at", "csharp/FileScoped.cs:1", "--json"], Some("at"));
        assert_eq!(zero.status.code(), Some(3));
        assert_eq!(stderr(&zero), "");
        assert_eq!(
            stdout(&zero),
            "{\"schema_version\":1,\"file\":\"csharp/FileScoped.cs\",\"line\":1,\
         \"chain\":[],\"parseErrors\":false,\"outcome\":\"zero-hit\"}\n"
        );

        expect_rows(
            &repo.at("csharp/FileScoped.cs:6"),
            &[
                "csharp/FileScoped.cs:5-7 method Ns.Shelf.Box.Put",
                "csharp/FileScoped.cs:3-8 class Ns.Shelf.Box",
            ],
        );
        expect_empty(&repo.at("csharp/FileScoped.cs:1"), "csharp/FileScoped.cs:1");
    })
}

#[test]
fn enclosing_declaration_ac_7_a_syntax_error_is_marked_and_explained() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&[
            "errors/broken.cs",
            "errors/broken.ts",
            "csharp/FileScoped.cs",
        ]);

        let text = repo.at("errors/broken.cs:3");
        assert_eq!(text.status.code(), Some(0), "{text:?}");
        assert_eq!(
        stderr(&text),
        "note: errors/broken.cs has a syntax error, and the spans come from the recovered parse tree\n"
    );
        assert!(!stdout(&text).is_empty());

        let json = repo.run(&["at", "errors/broken.cs:3", "--json"], Some("at"));
        let answer: serde_json::Value = serde_json::from_str(&stdout(&json)).expect("json answer");
        assert_eq!(answer["parseErrors"], true);
        assert_eq!(stderr(&json), "");

        let broken_ts = repo.at("errors/broken.ts:1");
        assert_eq!(broken_ts.status.code(), Some(3), "{broken_ts:?}");
        assert_eq!(
        stderr(&broken_ts),
        "note: errors/broken.ts has a syntax error, and the spans come from the recovered parse tree\n"
    );

        let clean = repo.at("csharp/FileScoped.cs:6");
        assert_eq!(clean.status.code(), Some(0), "{clean:?}");
        assert_eq!(stderr(&clean), "");
        let clean_json = repo.run(&["at", "csharp/FileScoped.cs:6", "--json"], Some("at"));
        let answer: serde_json::Value = serde_json::from_str(&stdout(&clean_json)).expect("json");
        assert_eq!(answer["parseErrors"], false);
        assert_eq!(stderr(&clean_json), "");
    })
}

#[test]
fn enclosing_declaration_ac_8_the_position_argument_has_one_refusal() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["csharp/FileScoped.cs"]);
        let usage = format!("{AT_USAGE}\n");
        for position in [
            "csharp/FileScoped.cs",
            ":12",
            "csharp/FileScoped.cs:",
            "csharp/FileScoped.cs:0",
            "csharp/FileScoped.cs:-1",
            "csharp/FileScoped.cs:+1",
            "csharp/FileScoped.cs:01",
            "csharp/FileScoped.cs:1.5",
            "csharp/FileScoped.cs:12a",
            "csharp/FileScoped.cs:4294967296",
        ] {
            let output = repo.at(position);
            assert_eq!(output.status.code(), Some(2), "{position}: {output:?}");
            assert_eq!(stderr(&output), "", "{position}");
            assert_eq!(stdout(&output), usage, "{position}");
        }
        for args in [
            vec!["at"],
            vec!["at", "csharp/FileScoped.cs:6", "csharp/FileScoped.cs:1"],
        ] {
            let output = repo.run(&args, Some("at"));
            assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
            assert_eq!(stdout(&output), usage, "{args:?}");
        }
        let unknown = repo.run(&["at", "csharp/FileScoped.cs:6", "--bogus"], Some("at"));
        assert_eq!(unknown.status.code(), Some(2));
        assert_eq!(stderr(&unknown), "");
        assert!(stdout(&unknown).contains("unrecognized argument '--bogus'"));
        assert!(stdout(&unknown).contains(AT_USAGE));
    })
}

#[test]
fn enclosing_declaration_ac_9_each_file_refusal_names_the_file() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["csharp/FileScoped.cs"]);
        let sub = repo.root.join("sub");
        fs::create_dir_all(&sub).expect("create subdirectory");
        fs::copy(repo.root.join("csharp/FileScoped.cs"), sub.join("Copy.cs"))
            .expect("copy fixture");
        fs::write(sub.join("bad.cs"), [0x6e, 0xff, 0x0a]).expect("write bad bytes");
        fs::write(sub.join("script.py"), "x = 1\n").expect("write python file");
        fs::write(sub.join("NoExt"), "x\n").expect("write extensionless file");
        fs::write(sub.join("UPPER.MJS"), "x\n").expect("write upper-case extension file");

        let cases = [
            ("sub/Missing.cs:1", "error: sub/Missing.cs: no such file\n"),
            ("sub:1", "error: sub: not a regular file\n"),
            (
                "../outside.cs:1",
                "error: ../outside.cs is outside the repository\n",
            ),
            (
                "/etc/hosts:1",
                "error: /etc/hosts is outside the repository\n",
            ),
            ("sub/bad.cs:1", "error: sub/bad.cs: not UTF-8\n"),
            (
                "sub/script.py:1",
                "error: sub/script.py: unsupported file extension\n",
            ),
            (
                "sub/UPPER.MJS:1",
                "error: sub/UPPER.MJS: unsupported file extension\n",
            ),
            (
                "sub/NoExt:1",
                "error: sub/NoExt: unsupported file extension\n",
            ),
            (
                "sub/Copy.cs:99",
                "error: sub/Copy.cs: line 99 is past the last line (8)\n",
            ),
        ];
        for (position, expected) in cases {
            expect_refusal(&repo.at(position), expected);
        }

        let from_root = stdout(&repo.at("sub/Copy.cs:6"));
        let from_subdir =
            stdout(&repo.run_in(&repo.root.join("sub"), &["at", "Copy.cs:6"], Some("at")));
        let absolute = stdout(&repo.at(&format!("{}:6", repo.root.join("sub/Copy.cs").display())));
        let changed_dir = stdout(&repo.run(&["-C", "sub", "at", "Copy.cs:6"], Some("at")));
        for answer in [&from_subdir, &absolute, &changed_dir] {
            assert_eq!(*answer, from_root);
        }
        assert!(from_root.starts_with("sub/Copy.cs:5-7 method Ns.Shelf.Box.Put\n"));
    })
}

#[cfg(target_os = "macos")]
#[test]
fn enclosing_declaration_ac_9_a_second_root_spelling_gives_the_same_file() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["csharp/FileScoped.cs"]);
        let sub = repo.root.join("sub");
        fs::create_dir_all(&sub).expect("create subdirectory");
        fs::copy(repo.root.join("csharp/FileScoped.cs"), sub.join("Copy.cs"))
            .expect("copy fixture");
        let resolved = repo.root.display().to_string();
        let Some(spelling) = resolved.strip_prefix("/private") else {
            return;
        };
        let output = repo.at(&format!("{spelling}/sub/Copy.cs:6"));
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(stdout(&output).starts_with("sub/Copy.cs:5-7 method Ns.Shelf.Box.Put\n"));
    })
}

#[test]
fn enclosing_declaration_ac_10_the_switch_value_grammar_holds() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["csharp/FileScoped.cs"]);
        let position = "csharp/FileScoped.cs:6";

        for value in [None, Some(""), Some("x"), Some("future-name")] {
            let output = repo.run(&["at", position], value);
            expect_refusal(&output, OFF_REFUSAL);
        }
        for value in ["at", "x,at", "at,future-name"] {
            let output = repo.run(&["at", position], Some(value));
            assert_eq!(output.status.code(), Some(0), "{value}: {output:?}");
        }
        for value in ["at,", ",at", "AT", "at x", "at,,x", " at"] {
            let output = repo.run(&["at", position], Some(value));
            expect_refusal(&output, MALFORMED_REFUSAL);
        }
        // The switch is read before the file, so a refusal never depends on a
        // file that could not be read.
        expect_refusal(&repo.run(&["at", "missing.cs:1"], None), OFF_REFUSAL);
        let help = repo.run(&["at", "--help"], None);
        assert_eq!(help.status.code(), Some(0));
        assert_eq!(stdout(&help), format!("{AT_USAGE}\n"));
    })
}

#[test]
fn enclosing_declaration_ac_10_a_malformed_value_leaves_the_other_verbs_alone() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["csharp/FileScoped.cs"]);
        repo.map();
        for args in [
            vec!["refs", "Box"],
            vec!["read", "Box"],
            vec!["impact", "Box"],
            vec!["tests", "Box"],
            vec!["find", "Box"],
        ] {
            let with_value = repo.run(&args, Some("at,,x"));
            let without_value = repo.run(&args, None);
            assert_eq!(
                stdout(&with_value),
                stdout(&without_value),
                "{args:?} stdout"
            );
            assert_eq!(
                stderr(&with_value),
                stderr(&without_value),
                "{args:?} stderr"
            );
            assert_eq!(
                with_value.status.code(),
                without_value.status.code(),
                "{args:?} status"
            );
        }
    })
}

#[test]
fn enclosing_declaration_ac_11_the_answer_follows_the_current_bytes() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["csharp/FileScoped.cs", "typescript/widget.ts"]);
        let before = repo.at("typescript/widget.ts:5");
        expect_rows(
            &before,
            &[
                "typescript/widget.ts:4-7 method Widget.render",
                "typescript/widget.ts:1-16 class Widget",
            ],
        );
        assert!(
            !repo.root.join(".scout").exists(),
            "a run in a git repository with no index writes no .scout"
        );

        repo.map();
        let snapshot = snapshot_dir(&repo.root.join(".scout"));
        let mapped = repo.at("typescript/widget.ts:5");
        assert_eq!(
            stderr(&mapped),
            "",
            "a mapped repository prints no freshness line"
        );
        assert_eq!(stdout(&mapped), stdout(&before));
        assert_eq!(snapshot, snapshot_dir(&repo.root.join(".scout")));

        let path = repo.root.join("typescript/widget.ts");
        let text = fs::read_to_string(&path).expect("read fixture");
        fs::write(&path, format!("// an edited header line\n{text}")).expect("edit fixture");
        expect_rows(
            &repo.at("typescript/widget.ts:6"),
            &[
                "typescript/widget.ts:5-8 method Widget.render",
                "typescript/widget.ts:2-17 class Widget",
            ],
        );
    })
}

fn snapshot_dir(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    collect(dir, dir, &mut out);
    out.sort();
    out
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, out);
        } else {
            let relative = path
                .strip_prefix(root)
                .expect("path under the snapshot root")
                .display()
                .to_string();
            out.push((relative, fs::read(&path).expect("read snapshot file")));
        }
    }
}

const PARENTHESIZED_FILES: &[&str] = &[
    "parenthesized.ts",
    "parenthesized.mts",
    "parenthesized.cts",
    "parenthesized.tsx",
    "parenthesized.js",
    "parenthesized.jsx",
    "parenthesized.mjs",
    "parenthesized.cjs",
];

#[test]
fn parenthesized_arrows_ac_1_variable_bindings_keep_their_names() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(PARENTHESIZED_FILES);
        for file in PARENTHESIZED_FILES {
            for (line, rows) in [
                (1, vec!["1-1 arrow single"]),
                (2, vec!["2-2 arrow nested"]),
                (8, vec!["4-11 arrow outer.inner", "3-12 function outer"]),
                (
                    7,
                    vec![
                        "7-7 arrow outer.inner.leaf",
                        "4-11 arrow outer.inner",
                        "3-12 function outer",
                    ],
                ),
            ] {
                let expected: Vec<String> =
                    rows.iter().map(|row| format!("{file}:{row}")).collect();
                let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
                expect_rows(&repo.at(&format!("{file}:{line}")), &expected);
            }
        }
    })
}

#[test]
fn parenthesized_arrows_ac_2_member_bindings_keep_their_names() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(PARENTHESIZED_FILES);
        for file in PARENTHESIZED_FILES {
            for (line, rows) in [
                (16, vec!["14-18 arrow Widget.handle", "13-20 class Widget"]),
                (19, vec!["19-19 arrow Widget.cancel", "13-20 class Widget"]),
                (22, vec!["22-22 arrow handlers.onSave"]),
                (26, vec!["23-29 arrow handlers.onCancel"]),
            ] {
                let expected: Vec<String> =
                    rows.iter().map(|row| format!("{file}:{row}")).collect();
                let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
                expect_rows(&repo.at(&format!("{file}:{line}")), &expected);
            }
        }
    })
}

#[test]
fn parenthesized_arrows_ac_3_spans_shapes_and_non_arrow_controls_agree() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(PARENTHESIZED_FILES);
        for file in PARENTHESIZED_FILES {
            for (lines, chain) in [
                (
                    vec![4, 5, 6, 8, 9, 10, 11],
                    serde_json::json!([
                        {"kind":"arrow","name":"outer.inner","startLine":4,"endLine":11,"depth":1},
                        {"kind":"function","name":"outer","startLine":3,"endLine":12,"depth":0}
                    ]),
                ),
                (
                    vec![7],
                    serde_json::json!([
                        {"kind":"arrow","name":"outer.inner.leaf","startLine":7,"endLine":7,"depth":2},
                        {"kind":"arrow","name":"outer.inner","startLine":4,"endLine":11,"depth":1},
                        {"kind":"function","name":"outer","startLine":3,"endLine":12,"depth":0}
                    ]),
                ),
                (
                    vec![14, 15, 16, 17, 18],
                    serde_json::json!([
                        {"kind":"arrow","name":"Widget.handle","startLine":14,"endLine":18,"depth":1},
                        {"kind":"class","name":"Widget","startLine":13,"endLine":20,"depth":0}
                    ]),
                ),
                (
                    vec![23, 24, 25, 26, 27, 28, 29],
                    serde_json::json!([
                        {"kind":"arrow","name":"handlers.onCancel","startLine":23,"endLine":29,"depth":0}
                    ]),
                ),
                (
                    vec![31],
                    serde_json::json!([
                        {"kind":"arrow","name":"plain","startLine":31,"endLine":31,"depth":0}
                    ]),
                ),
                (
                    vec![35],
                    serde_json::json!([
                        {"kind":"arrow","name":"controls.plain","startLine":35,"endLine":35,"depth":0}
                    ]),
                ),
                (vec![32, 33, 34], serde_json::json!([])),
            ] {
                for line in lines {
                    let position = format!("{file}:{line}");
                    let output = repo.run(&["at", &position, "--json"], Some("at"));
                    assert_eq!(
                        output.status.code(),
                        Some(if chain.as_array().unwrap().is_empty() {
                            3
                        } else {
                            0
                        })
                    );
                    assert_eq!(stderr(&output), "");
                    let answer: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
                    assert_eq!(
                        answer,
                        serde_json::json!({
                            "schema_version":1,"file":file,"line":line,"chain":chain,
                            "parseErrors":false,"outcome":if chain.as_array().unwrap().is_empty() { "zero-hit" } else { "hit" }
                        })
                    );
                    let text = repo.at(&position);
                    if chain.as_array().unwrap().is_empty() {
                        expect_empty(&text, &position);
                    } else {
                        let rows: Vec<String> = chain
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|row| {
                                format!(
                                    "{file}:{}-{} {} {}",
                                    row["startLine"],
                                    row["endLine"],
                                    row["kind"].as_str().unwrap(),
                                    row["name"].as_str().unwrap()
                                )
                            })
                            .collect();
                        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
                        expect_rows(&text, &rows);
                    }
                }
            }
        }
    })
}

const CLASS_FIELD_FILES: &[&str] = &[
    "class-field-bindings.js",
    "class-field-bindings.jsx",
    "class-field-bindings.mjs",
    "class-field-bindings.cjs",
];

fn expect_chain(repo: &Repo, file: &str, line: u32, chain: serde_json::Value) {
    let position = format!("{file}:{line}");
    let output = repo.run(&["at", &position, "--json"], Some("at"));
    assert_eq!(output.status.code(), Some(0), "{position}: {output:?}");
    assert_eq!(stderr(&output), "");
    let answer: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("json answer");
    assert_eq!(
        answer,
        serde_json::json!({
            "schema_version": 1, "file": file, "line": line, "chain": chain,
            "parseErrors": false, "outcome": "hit"
        }),
        "{position}"
    );
    let rows: Vec<String> = chain
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "{file}:{}-{} {} {}",
                row["startLine"],
                row["endLine"],
                row["kind"].as_str().unwrap(),
                row["name"].as_str().unwrap()
            )
        })
        .collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    expect_rows(&repo.at(&position), &rows);
}

#[test]
fn class_field_bindings_ac_5_plain_arrows_have_named_rows() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(CLASS_FIELD_FILES);
        for file in CLASS_FIELD_FILES {
            for line in [2, 3, 4] {
                expect_chain(
                    &repo,
                    file,
                    line,
                    serde_json::json!([
                        {"kind":"arrow","name":"C.f","startLine":2,"endLine":4,"depth":1},
                        {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                    ]),
                );
            }
            expect_chain(
                &repo,
                file,
                5,
                serde_json::json!([
                    {"kind":"arrow","name":"C.plain","startLine":5,"endLine":5,"depth":1},
                    {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                ]),
            );
        }
    })
}

#[test]
fn class_field_bindings_ac_5_parenthesized_arrows_have_named_rows() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(CLASS_FIELD_FILES);
        for file in CLASS_FIELD_FILES {
            let path = repo.root.join(file);
            let source = fs::read_to_string(&path).expect("read fixture");
            assert_eq!(source.matches("f = () => {").count(), 1);
            fs::write(
                &path,
                source.replacen(
                    "f = () => {\n        return 1;\n    };",
                    "f = (() => {\n        return 1;\n    });",
                    1,
                ),
            )
            .expect("parenthesize field arrow");
            for line in [2, 3, 4] {
                expect_chain(
                    &repo,
                    file,
                    line,
                    serde_json::json!([
                        {"kind":"arrow","name":"C.f","startLine":2,"endLine":4,"depth":1},
                        {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                    ]),
                );
            }
            for line in [6, 7, 8, 9, 10] {
                expect_chain(
                    &repo,
                    file,
                    line,
                    serde_json::json!([
                        {"kind":"arrow","name":"C.wrapped","startLine":6,"endLine":10,"depth":1},
                        {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                    ]),
                );
            }
            for line in [11, 12, 13, 14, 15] {
                expect_chain(
                    &repo,
                    file,
                    line,
                    serde_json::json!([
                        {"kind":"arrow","name":"C.nested","startLine":11,"endLine":15,"depth":1},
                        {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                    ]),
                );
            }
        }
    })
}

#[test]
fn class_field_bindings_ac_5_function_values_have_named_rows() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(CLASS_FIELD_FILES);
        for file in CLASS_FIELD_FILES {
            for line in [16, 17, 18] {
                expect_chain(
                    &repo,
                    file,
                    line,
                    serde_json::json!([
                        {"kind":"function","name":"C.g","startLine":16,"endLine":18,"depth":1},
                        {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                    ]),
                );
            }
            for line in [19, 20, 21] {
                expect_chain(
                    &repo,
                    file,
                    line,
                    serde_json::json!([
                        {"kind":"function","name":"C.named","startLine":19,"endLine":21,"depth":1},
                        {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                    ]),
                );
            }
        }
    })
}

#[test]
fn class_field_bindings_ac_5_object_qualifiers_add_names_without_rows() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(CLASS_FIELD_FILES);
        for file in CLASS_FIELD_FILES {
            for line in [22, 28, 29, 33] {
                expect_chain(
                    &repo,
                    file,
                    line,
                    serde_json::json!([
                        {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                    ]),
                );
            }
            for line in [23, 25, 26] {
                expect_chain(
                    &repo,
                    file,
                    line,
                    serde_json::json!([
                        {"kind":"arrow","name":"C.handlers.onCancel","startLine":23,"endLine":26,"depth":1},
                        {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                    ]),
                );
            }
            expect_chain(
                &repo,
                file,
                24,
                serde_json::json!([
                    {"kind":"arrow","name":"C.handlers.onCancel.inner","startLine":24,"endLine":24,"depth":2},
                    {"kind":"arrow","name":"C.handlers.onCancel","startLine":23,"endLine":26,"depth":1},
                    {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                ]),
            );
            expect_chain(
                &repo,
                file,
                27,
                serde_json::json!([
                    {"kind":"arrow","name":"C.handlers.onSave","startLine":27,"endLine":27,"depth":1},
                    {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                ]),
            );
            for line in [30, 31, 32] {
                expect_chain(
                    &repo,
                    file,
                    line,
                    serde_json::json!([
                        {"kind":"function","name":"C.actions.onRun","startLine":30,"endLine":32,"depth":1},
                        {"kind":"class","name":"C","startLine":1,"endLine":34,"depth":0}
                    ]),
                );
            }
        }
    })
}

#[test]
fn parenthesized_arrows_ac_3_decorated_fields_keep_arrow_rows_and_attached_spans() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&["decorated-parenthesized.ts"]);
        let source = fs::read_to_string(repo.root.join("decorated-parenthesized.ts")).unwrap();
        for ext in ["ts", "mts", "cts", "tsx", "js", "jsx", "mjs", "cjs"] {
            let file = format!("decorated-parenthesized.{ext}");
            for nested in [false, true] {
                let source = if nested {
                    source
                        .replace("handle = (", "handle = ((")
                        .replace("    );", "    ));")
                } else {
                    source.clone()
                };
                for crlf in [false, true] {
                    let source = if crlf {
                        source.replace('\n', "\r\n")
                    } else {
                        source.clone()
                    };
                    fs::write(repo.root.join(&file), source).unwrap();
                    let outer = serde_json::json!([
                        {"kind":"arrow","name":"Widget.handle","startLine":2,"endLine":10,"depth":1},
                        {"kind":"class","name":"Widget","startLine":1,"endLine":11,"depth":0}
                    ]);
                    for line in [2, 3, 4, 5, 6, 8, 9, 10] {
                        expect_chain(&repo, &file, line, outer.clone());
                    }
                    expect_chain(
                        &repo,
                        &file,
                        7,
                        serde_json::json!([
                            {"kind":"arrow","name":"Widget.handle.inner","startLine":7,"endLine":7,"depth":2},
                            {"kind":"arrow","name":"Widget.handle","startLine":2,"endLine":10,"depth":1},
                            {"kind":"class","name":"Widget","startLine":1,"endLine":11,"depth":0}
                        ]),
                    );
                }
            }
        }
    })
}

#[derive(serde::Deserialize)]
struct KindAuditCase {
    group: String,
    file: String,
    line: usize,
    status: i32,
    text: String,
    json: String,
    #[serde(default)]
    stderr: String,
    #[serde(default)]
    crlf: bool,
}

fn expect_kind_audit(group: &str) {
    let cases: Vec<KindAuditCase> =
        serde_json::from_str(include_str!("enclosing_declaration/kind_audit.json")).unwrap();
    let cases: Vec<_> = cases.iter().filter(|case| case.group == group).collect();
    assert!(!cases.is_empty(), "missing kind audit group {group}");
    let files: Vec<_> = cases.iter().map(|case| case.file.as_str()).collect();
    let repo = Repo::build(&files);
    for case in cases.iter().filter(|case| case.crlf) {
        let path = repo.root.join(&case.file);
        let source = fs::read_to_string(&path).unwrap();
        fs::write(path, source.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap();
    }
    for case in cases {
        let position = format!("{}:{}", case.file, case.line);
        for (json, expected) in [(false, &case.text), (true, &case.json)] {
            let home = temp_dir("kind-invocation");
            let mut command = test_process::devscout_command();
            command
                .current_dir(&repo.root)
                .args(["at", &position])
                .env("SCOUT_EXPERIMENTAL", "at")
                .env("HOME", &home)
                .env("SCOUT_REGISTRY", home.join("repos.json"))
                .env("SCOUT_CONTENT_DB", home.join("content.db"));
            if json {
                command.arg("--json");
            }
            let output = command.output().unwrap();
            assert_eq!(
                output.status.code(),
                Some(case.status),
                "{position}: {output:?}"
            );
            assert_eq!(
                stderr(&output),
                if json { "" } else { &case.stderr },
                "{position}"
            );
            assert_eq!(stdout(&output), *expected, "{position}");
        }
    }
}

#[test]
fn at_kind_audit_ac_4_csharp_types() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_4_csharp_types");
    })
}

#[test]
fn at_kind_audit_ac_4_csharp_abstract_members() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_4_csharp_abstract_members");
    })
}

#[test]
fn at_kind_audit_ac_4_csharp_methods() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_4_csharp_methods");
    })
}

#[test]
fn at_kind_audit_ac_4_csharp_constructors() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_4_csharp_constructors");
    })
}

#[test]
fn at_kind_audit_ac_4_csharp_destructor() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_4_csharp_destructor");
    })
}

#[test]
fn at_kind_audit_ac_4_csharp_operators() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_4_csharp_operators");
    })
}

#[test]
fn at_kind_audit_ac_4_csharp_accessors() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_4_csharp_accessors");
    })
}

#[test]
fn at_kind_audit_ac_4_csharp_local_function() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_4_csharp_local_function");
    })
}

#[test]
fn at_kind_audit_ac_4_csharp_no_rows() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_4_csharp_no_rows");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_types() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_types");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_default_exports() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_default_exports");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_functions() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_functions");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_bindings() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_bindings");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_methods() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_methods");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_accessors() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_accessors");
    })
}

#[test]
fn constructor_kind_ac_1_class_declaration_and_body() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("constructor_kind_ac_1_class_declaration_and_body");
    })
}

#[test]
fn constructor_kind_ac_1_nested_classes() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("constructor_kind_ac_1_nested_classes");
    })
}

#[test]
fn constructor_kind_ac_2_syntax_boundaries() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("constructor_kind_ac_2_syntax_boundaries");
    })
}

#[test]
fn constructor_kind_ac_1_quoted_class_constructor() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("constructor_kind_ac_1_quoted_class_constructor");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_static_blocks() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_static_blocks");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_object_qualifiers() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_object_qualifiers");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_no_rows() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_no_rows");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_abstract_members() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_abstract_members");
    })
}

#[test]
fn at_kind_audit_ac_5_typescript_signatures() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_typescript_signatures");
    })
}

#[test]
fn constructor_kind_ac_1_typescript_signatures() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("constructor_kind_ac_1_typescript_signatures");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_types() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_types");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_default_exports() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_default_exports");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_functions() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_functions");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_bindings() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_bindings");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_methods() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_methods");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_accessors() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_accessors");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_static_blocks() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_static_blocks");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_object_qualifiers() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_object_qualifiers");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_no_rows() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_no_rows");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_abstract_members() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_abstract_members");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_signatures() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_signatures");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_types() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_types");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_default_exports() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_default_exports");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_functions() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_functions");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_bindings() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_bindings");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_field_function_values() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_field_function_values");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_field_plain_arrows() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_field_plain_arrows");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_methods() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_methods");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_accessors() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_accessors");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_static_blocks() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_static_blocks");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_object_qualifiers() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_object_qualifiers");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_no_rows() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_no_rows");
    })
}

#[test]
fn at_kind_audit_ac_5_tsx_jsx() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_tsx_jsx");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_jsx() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_jsx");
    })
}

#[test]
fn constructor_kind_ac_1_extension_routing() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("constructor_kind_ac_1_extension_routing");
    })
}

#[test]
fn at_kind_audit_ac_6_rust_items() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_6_rust_items");
    })
}

#[test]
fn at_kind_audit_ac_6_rust_impls() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_6_rust_impls");
    })
}

#[test]
fn at_kind_audit_ac_6_rust_functions() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_6_rust_functions");
    })
}

#[test]
fn at_kind_audit_ac_6_rust_macro() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_6_rust_macro");
    })
}

#[test]
fn at_kind_audit_ac_6_rust_no_rows() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_6_rust_no_rows");
    })
}

#[test]
fn at_kind_audit_ac_6_rust_nesting() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_6_rust_nesting");
    })
}

#[test]
fn at_kind_audit_ac_5_javascript_field_parenthesized_arrows() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("at_kind_audit_ac_5_javascript_field_parenthesized_arrows");
    })
}

#[test]
fn constructor_kind_ac_3_output_contract() {
    crate::test_process::run_test(None, || {
        expect_kind_audit("constructor_kind_ac_1_nested_classes");
        expect_kind_audit("at_kind_audit_ac_5_javascript_field_parenthesized_arrows");
    })
}

#[test]
fn line_broken_static_ac_1_suffixes() {
    test_process::run_test(None, || {
        expect_kind_audit("line_broken_static_ac_1_suffixes");
    })
}

#[test]
fn line_broken_static_ac_2_spans() {
    test_process::run_test(None, || {
        expect_kind_audit("line_broken_static_ac_2_spans");
    })
}

#[test]
fn line_broken_static_ac_3_boundaries() {
    test_process::run_test(None, || {
        expect_kind_audit("line_broken_static_ac_3_boundaries");
    })
}

#[test]
fn line_broken_static_ac_4_output() {
    test_process::run_test(None, || {
        expect_kind_audit("line_broken_static_ac_4_output");
        expect_kind_audit("line_broken_static_ac_1_suffixes");
        expect_kind_audit("line_broken_static_ac_2_spans");
        expect_kind_audit("line_broken_static_ac_3_boundaries");
    })
}

#[test]
fn line_broken_static_ac_3_current_bytes() {
    test_process::run_test(None, || {
        let repo = Repo::build(&[]);
        for ext in ["js", "ts", "tsx"] {
            let file = format!("current.{ext}");
            for (modifier, kind, start) in [
                ("static", "method", 2),
                ("static;", "constructor", 3),
                ("static = 1", "constructor", 3),
                ("static", "method", 2),
            ] {
                fs::write(
                    repo.root.join(&file),
                    format!("class C {{\n {modifier}\n constructor() {{}}\n}}\n"),
                )
                .unwrap();
                expect_chain(
                    &repo,
                    &file,
                    3,
                    serde_json::json!([
                        {"kind": kind, "name": "C.constructor", "startLine": start, "endLine": 3, "depth": 1},
                        {"kind": "class", "name": "C", "startLine": 1, "endLine": 4, "depth": 0}
                    ]),
                );
            }
        }
        assert!(!repo.root.join(".scout").exists());
    })
}
