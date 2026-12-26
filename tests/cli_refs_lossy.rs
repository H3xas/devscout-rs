//! Integration tests for `refs` over source files that are not valid UTF-8.
//!
//! Each test maps a small repository first, asserts the rows the graph already
//! holds, then rewrites one source file with an undecodable byte beside the
//! queried token -- without remapping, so the graph bytes cannot change. The
//! affected file must keep every row it had, and its source column must show
//! the byte as U+FFFD instead of an empty string.
//!
//! SAFETY: every spawned process gets HOME, SCOUT_REGISTRY and SCOUT_CONTENT_DB
//! pointed at a fresh temp dir, so the operator's real settings and registry are
//! never read and never written.

mod test_process;

use std::fs;
use std::path::Path;
use std::process::{Output, Stdio};

use serde_json::Value;

const C_SHARP_LEDGER: &str = "src/Ledger.cs";
const C_SHARP_CONSUMER: &str = "src/Consumer.cs";
const TS_BANNER: &str = "src/banner.ts";
const HTML_MOTTO: &str = "src/motto-banner.component.html";
const TS_MOTTO: &str = "src/motto-banner.component.ts";
const RUST_LIB: &str = "src/lib.rs";
const JS_METER: &str = "src/meter.mjs";
const JS_USE_METER: &str = "src/use-meter.mjs";

const LEDGER_CS: &[u8] = b"namespace App.Books\n{\n    public static class Ledger\n    {\n        public static void Post(int amount) { }\n    }\n}\n";
const CONSUMER_CS: &[u8] = b"using App.Books;\n\nnamespace App.Books\n{\n    public class Consumer\n    {\n        public void Run()\n        {\n            Ledger.Post(1);\n            Ledger.Post(2);\n        }\n    }\n}\n";
const BANNER_TS: &[u8] = b"import { Component } from '@angular/core';\n\n@Component({\n  selector: 'app-banner',\n  template: `\n    <p>{{ caption }}</p>\n    <span>{{ caption }}</span>\n  `,\n})\nexport class Banner {\n  caption = 'hello';\n}\n";
const MOTTO_TS: &[u8] = b"import { Component } from '@angular/core';\n\n@Component({\n  selector: 'app-motto-banner',\n  templateUrl: 'motto-banner.component.html',\n})\nexport class MottoBanner {\n  motto = 'static';\n}\n";
const MOTTO_HTML: &[u8] =
    b"<header>\n  <p>{{ motto }}</p>\n  <span>{{ motto }}</span>\n</header>\n";
const LIB_RS: &[u8] = b"pub struct Widget {\n    pub size: usize,\n}\n\npub fn hold(item: &Widget) -> usize {\n    item.size\n}\n\npub fn weigh(item: &Widget) -> usize {\n    item.size\n}\n";
const METER_MJS: &[u8] = b"export function Meter() {\n  return 1;\n}\n";
const USE_METER_MJS: &[u8] = b"import { Meter } from './meter.mjs';\n\nexport function first() {\n  return Meter();\n}\n\nexport function second() {\n  return read(Meter());\n}\n";

/// The C# fixture with an undecodable sequence on the first `Ledger.Post` line.
const CONSUMER_CS_CORRUPT: &[u8] = b"using App.Books;\n\nnamespace App.Books\n{\n    public class Consumer\n    {\n        public void Run()\n        {\n            Ledger.Post(\xff\xfe1);\n            Ledger.Post(2);\n        }\n    }\n}\n";
/// The TypeScript fixture with an undecodable sequence on the first binding line.
const BANNER_TS_CORRUPT: &[u8] = b"import { Component } from '@angular/core';\n\n@Component({\n  selector: 'app-banner',\n  template: `\n    <p>{{ caption }}</p>\xff\xfe\n    <span>{{ caption }}</span>\n  `,\n})\nexport class Banner {\n  caption = 'hello';\n}\n";
/// The Angular HTML fixture with an undecodable sequence on the first binding line.
const MOTTO_HTML_CORRUPT: &[u8] =
    b"<header>\n  <p>{{ motto }}</p>\xff\xfe\n  <span>{{ motto }}</span>\n</header>\n";
/// The Rust fixture with an undecodable sequence on the first signature line.
const LIB_RS_CORRUPT: &[u8] = b"pub struct Widget {\n    pub size: usize,\n}\n\npub fn hold(item: &Widget\xff\xfe) -> usize {\n    item.size\n}\n\npub fn weigh(item: &Widget) -> usize {\n    item.size\n}\n";
/// The JavaScript fixture with an undecodable sequence on the first call line.
const USE_METER_MJS_CORRUPT: &[u8] = b"import { Meter } from './meter.mjs';\n\nexport function first() {\n  return Meter(\xff\xfe);\n}\n\nexport function second() {\n  return read(Meter());\n}\n";

const FILES: &[(&str, &[u8])] = &[
    (C_SHARP_LEDGER, LEDGER_CS),
    (C_SHARP_CONSUMER, CONSUMER_CS),
    (TS_BANNER, BANNER_TS),
    (TS_MOTTO, MOTTO_TS),
    (HTML_MOTTO, MOTTO_HTML),
    (RUST_LIB, LIB_RS),
    (JS_METER, METER_MJS),
    (JS_USE_METER, USE_METER_MJS),
];

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-refs-lossy-{prefix}")))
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

/// An initial commit without ever invoking `git commit` -- repository policy,
/// even for a throwaway temp-dir fixture.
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

struct Fixture {
    base: test_process::TestPath,
    repo: test_process::TestPath,
    home: test_process::TestPath,
}

impl Fixture {
    fn build(prefix: &str) -> Fixture {
        let base = temp_dir(prefix);
        let repo = base.join("repo");
        let home = base.join("home");
        fs::create_dir_all(&home).expect("create home dir");
        for (rel, body) in FILES {
            let path = repo.join(rel);
            fs::create_dir_all(path.parent().unwrap()).expect("create fixture dir");
            fs::write(&path, body).expect("write fixture file");
        }
        run_git(&repo, &["init", "-q", "."]);
        bootstrap_initial_commit(&repo);
        let fx = Fixture { base, repo, home };
        let init = fx.run(&["init", "--no-hooks", "--no-map"]);
        assert!(init.status.success(), "init failed: {init:?}");
        let map = fx.run(&["map", "."]);
        assert!(map.status.success(), "map failed: {map:?}");
        fx
    }

    fn run(&self, args: &[&str]) -> Output {
        test_process::devscout_command()
            .lease(&self.base)
            .args(args)
            .current_dir(&self.repo)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .output()
            .expect("devscout must run")
    }

    /// Runs `refs` and pins exit status 0, so every run of every case covers
    /// the exit-status acceptance clause.
    fn refs(&self, args: &[&str]) -> Output {
        let mut full = vec!["refs"];
        full.extend_from_slice(args);
        let out = self.run(&full);
        assert_eq!(
            out.status.code(),
            Some(0),
            "refs {args:?} must exit 0, stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }

    fn refs_json(&self, seed: &str) -> Value {
        let out = self.refs(&[seed, "--json"]);
        serde_json::from_slice(&out.stdout).expect("refs --json prints JSON")
    }

    fn refs_text(&self, seed: &str) -> String {
        let out = self.refs(&[seed]);
        String::from_utf8(out.stdout).expect("stdout is utf-8")
    }

    fn refs_json_out(&self, seed: &str) -> Value {
        let out = self.refs(&[seed, "--out", "--json"]);
        serde_json::from_slice(&out.stdout).expect("refs --out --json prints JSON")
    }

    fn refs_text_out(&self, seed: &str) -> String {
        let out = self.refs(&[seed, "--out"]);
        String::from_utf8(out.stdout).expect("stdout is utf-8")
    }

    fn graph_bytes(&self) -> Vec<u8> {
        fs::read(self.repo.join(".git/scout/index/graph/graph.json")).expect("read graph.json")
    }

    /// Rewrites one mapped file with raw bytes. Nothing is remapped, so the
    /// graph keeps the rows it built from the original source.
    fn corrupt(&self, rel: &str, body: &[u8]) {
        fs::write(self.repo.join(rel), body).expect("corrupt fixture file");
        self.forget_content(rel);
    }

    /// Clears the content key of `rel`, so the index makes no claim about the
    /// rewritten bytes and the answers quote them.
    fn forget_content(&self, rel: &str) {
        let path = self.repo.join(".git/scout/index/manifest.json");
        let mut manifest: Value =
            serde_json::from_slice(&fs::read(&path).expect("read manifest")).expect("JSON");
        manifest["entries"][rel]["mtime"] = Value::from(0);
        fs::write(&path, manifest.to_string()).expect("write manifest");
    }
}

/// `(file, line, source)` of one inbound table of a member answer.
fn member_rows(answer: &Value, table: &str) -> Vec<(String, u64, String)> {
    rows_of(&answer["members"][0]["inbound"][table])
}

/// `(file, line, source)` of one inbound table of an answer that carries
/// `inbound` at the top level, such as a type, a function or another seed
/// that is not a member.
fn top_level_rows(answer: &Value, table: &str) -> Vec<(String, u64, String)> {
    rows_of(&answer["inbound"][table])
}

/// `(file, line, toFile, source)` of the outbound member table of a class
/// answer.
fn outbound_member_rows(answer: &Value) -> Vec<(String, u64, String, String)> {
    answer["outbound"]["uses-member"]["rows"]
        .as_array()
        .expect("rows array")
        .iter()
        .map(|r| {
            (
                r["file"].as_str().unwrap().to_string(),
                r["line"].as_u64().unwrap(),
                r["toFile"].as_str().unwrap().to_string(),
                r["source"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

fn rows_of(table: &Value) -> Vec<(String, u64, String)> {
    table["rows"]
        .as_array()
        .expect("rows array")
        .iter()
        .map(|r| {
            (
                r["file"].as_str().unwrap().to_string(),
                r["line"].as_u64().unwrap(),
                r["source"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

fn in_file(rows: &[(String, u64, String)], file: &str) -> Vec<(u64, String)> {
    rows.iter()
        .filter(|r| r.0 == file)
        .map(|r| (r.1, r.2.clone()))
        .collect()
}

/// The whole text row of an inbound answer.
fn inbound_line(file: &str, line: u64, kind: &str, snippet: &str) -> String {
    format!("{file}:{line}  {kind}  {snippet}")
}

/// The whole text row of an outbound answer.
fn outbound_line(file: &str, line: u64, kind: &str, target: &str, snippet: &str) -> String {
    format!("{file}:{line}  {kind}  -> {target}  {snippet}")
}

/// A text assertion on the snippet alone would accept a different row that
/// carries the same snippet, so the whole row line is compared instead.
fn assert_text_row(text: &str, expected: &str) {
    let found = text.lines().filter(|line| line.trim() == expected).count();
    assert_eq!(
        found, 1,
        "text output holds the whole row {expected:?} once: {text}"
    );
}

#[test]
fn refs_lossy_ac_2_csharp_member_row_survives_an_undecodable_line() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("csharp");
        let before = fx.refs_json("Post");
        assert_eq!(
            in_file(&member_rows(&before, "uses-member"), C_SHARP_CONSUMER),
            vec![
                (9, "Ledger.Post(1);".to_string()),
                (10, "Ledger.Post(2);".to_string()),
            ]
        );
        let graph_before = fx.graph_bytes();

        fx.corrupt(C_SHARP_CONSUMER, CONSUMER_CS_CORRUPT);

        let after = fx.refs_json("Post");
        assert_eq!(
        in_file(&member_rows(&after, "uses-member"), C_SHARP_CONSUMER),
        vec![
            (9, "Ledger.Post(\u{fffd}\u{fffd}1);".to_string()),
            (10, "Ledger.Post(2);".to_string()),
        ],
        "the row keeps its file and line, its snippet decodes lossily, and its clean sibling is unchanged"
    );
        let text = fx.refs_text("Post");
        assert_text_row(
            &text,
            &inbound_line(
                C_SHARP_CONSUMER,
                9,
                "uses-member",
                "Ledger.Post(\u{fffd}\u{fffd}1);",
            ),
        );
        assert_text_row(
            &text,
            &inbound_line(C_SHARP_CONSUMER, 10, "uses-member", "Ledger.Post(2);"),
        );
        assert_eq!(fx.graph_bytes(), graph_before, "queries rewrite no graph");
    })
}

#[test]
fn refs_lossy_ac_2_typescript_inline_template_row_survives_an_undecodable_line() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("typescript");
        let before = fx.refs_json("caption");
        assert_eq!(
            in_file(&member_rows(&before, "uses-member"), TS_BANNER),
            vec![
                (6, "<p>{{ caption }}</p>".to_string()),
                (7, "<span>{{ caption }}</span>".to_string()),
            ]
        );
        let graph_before = fx.graph_bytes();

        fx.corrupt(TS_BANNER, BANNER_TS_CORRUPT);

        let after = fx.refs_json("caption");
        assert_eq!(
        in_file(&member_rows(&after, "uses-member"), TS_BANNER),
        vec![
            (6, "<p>{{ caption }}</p>\u{fffd}\u{fffd}".to_string()),
            (7, "<span>{{ caption }}</span>".to_string()),
        ],
        "the row keeps its file and line, its snippet decodes lossily, and its clean sibling is unchanged"
    );
        let text = fx.refs_text("caption");
        assert_text_row(
            &text,
            &inbound_line(
                TS_BANNER,
                6,
                "uses-member",
                "<p>{{ caption }}</p>\u{fffd}\u{fffd}",
            ),
        );
        assert_text_row(
            &text,
            &inbound_line(TS_BANNER, 7, "uses-member", "<span>{{ caption }}</span>"),
        );
        assert_eq!(fx.graph_bytes(), graph_before, "queries rewrite no graph");
    })
}

#[test]
fn refs_lossy_ac_2_angular_html_row_survives_an_undecodable_line() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("angular");
        let before = fx.refs_json("motto");
        assert_eq!(
            in_file(&member_rows(&before, "uses-member"), HTML_MOTTO),
            vec![
                (2, "<p>{{ motto }}</p>".to_string()),
                (3, "<span>{{ motto }}</span>".to_string()),
            ]
        );
        let graph_before = fx.graph_bytes();

        fx.corrupt(HTML_MOTTO, MOTTO_HTML_CORRUPT);

        let after = fx.refs_json("motto");
        assert_eq!(
        in_file(&member_rows(&after, "uses-member"), HTML_MOTTO),
        vec![
            (2, "<p>{{ motto }}</p>\u{fffd}\u{fffd}".to_string()),
            (3, "<span>{{ motto }}</span>".to_string()),
        ],
        "the row keeps its file and line, its snippet decodes lossily, and its clean sibling is unchanged"
    );
        let text = fx.refs_text("motto");
        assert_text_row(
            &text,
            &inbound_line(
                HTML_MOTTO,
                2,
                "uses-member",
                "<p>{{ motto }}</p>\u{fffd}\u{fffd}",
            ),
        );
        assert_text_row(
            &text,
            &inbound_line(HTML_MOTTO, 3, "uses-member", "<span>{{ motto }}</span>"),
        );
        assert_eq!(fx.graph_bytes(), graph_before, "queries rewrite no graph");
    })
}

#[test]
fn refs_lossy_ac_2_rust_type_row_keeps_its_lossy_snippet() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("rust");
        let before = fx.refs_json("Widget");
        assert_eq!(
            in_file(&top_level_rows(&before, "uses-type"), RUST_LIB),
            vec![
                (5, "pub fn hold(item: &Widget) -> usize {".to_string()),
                (9, "pub fn weigh(item: &Widget) -> usize {".to_string()),
            ]
        );
        let graph_before = fx.graph_bytes();

        fx.corrupt(RUST_LIB, LIB_RS_CORRUPT);

        let after = fx.refs_json("Widget");
        assert_eq!(
        in_file(&top_level_rows(&after, "uses-type"), RUST_LIB),
        vec![
            (
                5,
                "pub fn hold(item: &Widget\u{fffd}\u{fffd}) -> usize {".to_string()
            ),
            (9, "pub fn weigh(item: &Widget) -> usize {".to_string()),
        ],
        "the row keeps its file and line, its snippet decodes lossily, and its clean sibling is unchanged"
    );
        let text = fx.refs_text("Widget");
        assert_text_row(
            &text,
            &inbound_line(
                RUST_LIB,
                5,
                "uses-type",
                "pub fn hold(item: &Widget\u{fffd}\u{fffd}) -> usize {",
            ),
        );
        assert_text_row(
            &text,
            &inbound_line(
                RUST_LIB,
                9,
                "uses-type",
                "pub fn weigh(item: &Widget) -> usize {",
            ),
        );
        assert_eq!(fx.graph_bytes(), graph_before, "queries rewrite no graph");
    })
}

#[test]
fn refs_lossy_ac_2_javascript_call_row_survives_an_undecodable_line() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("javascript");
        let before = fx.refs_json("Meter");
        assert_eq!(
            in_file(&top_level_rows(&before, "call"), JS_USE_METER),
            vec![
                (4, "return Meter();".to_string()),
                (8, "return read(Meter());".to_string()),
            ]
        );
        let graph_before = fx.graph_bytes();

        fx.corrupt(JS_USE_METER, USE_METER_MJS_CORRUPT);

        let after = fx.refs_json("Meter");
        assert_eq!(
        in_file(&top_level_rows(&after, "call"), JS_USE_METER),
        vec![
            (4, "return Meter(\u{fffd}\u{fffd});".to_string()),
            (8, "return read(Meter());".to_string()),
        ],
        "the row keeps its file and line, its snippet decodes lossily, and its clean sibling is unchanged"
    );
        let text = fx.refs_text("Meter");
        assert_text_row(
            &text,
            &inbound_line(JS_USE_METER, 4, "call", "return Meter(\u{fffd}\u{fffd});"),
        );
        assert_text_row(
            &text,
            &inbound_line(JS_USE_METER, 8, "call", "return read(Meter());"),
        );
        assert_eq!(fx.graph_bytes(), graph_before, "queries rewrite no graph");
    })
}

#[test]
fn refs_lossy_ac_2_outbound_member_row_survives_an_undecodable_line() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("outbound");
        let before = fx.refs_json_out("Consumer");
        assert_eq!(
            outbound_member_rows(&before),
            vec![
                (
                    C_SHARP_CONSUMER.to_string(),
                    9,
                    C_SHARP_LEDGER.to_string(),
                    "Ledger.Post(1);".to_string(),
                ),
                (
                    C_SHARP_CONSUMER.to_string(),
                    10,
                    C_SHARP_LEDGER.to_string(),
                    "Ledger.Post(2);".to_string(),
                ),
            ]
        );
        let graph_before = fx.graph_bytes();

        fx.corrupt(C_SHARP_CONSUMER, CONSUMER_CS_CORRUPT);

        let after = fx.refs_json_out("Consumer");
        assert_eq!(
        outbound_member_rows(&after),
        vec![
            (
                C_SHARP_CONSUMER.to_string(),
                9,
                C_SHARP_LEDGER.to_string(),
                "Ledger.Post(\u{fffd}\u{fffd}1);".to_string(),
            ),
            (
                C_SHARP_CONSUMER.to_string(),
                10,
                C_SHARP_LEDGER.to_string(),
                "Ledger.Post(2);".to_string(),
            ),
        ],
        "the row keeps its file, line and target, its snippet decodes lossily, and its clean sibling is unchanged"
    );
        let text = fx.refs_text_out("Consumer");
        assert_text_row(
            &text,
            &outbound_line(
                C_SHARP_CONSUMER,
                9,
                "uses-member",
                C_SHARP_LEDGER,
                "Ledger.Post(\u{fffd}\u{fffd}1);",
            ),
        );
        assert_text_row(
            &text,
            &outbound_line(
                C_SHARP_CONSUMER,
                10,
                "uses-member",
                C_SHARP_LEDGER,
                "Ledger.Post(2);",
            ),
        );
        assert_eq!(fx.graph_bytes(), graph_before, "queries rewrite no graph");
    })
}
