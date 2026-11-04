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

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

static COUNTER: AtomicU64 = AtomicU64::new(0);

const C_SHARP_LEDGER: &str = "src/Ledger.cs";
const C_SHARP_CONSUMER: &str = "src/Consumer.cs";
const TS_BANNER: &str = "src/banner.ts";
const HTML_MOTTO: &str = "src/motto-banner.component.html";
const TS_MOTTO: &str = "src/motto-banner.component.ts";
const RUST_LIB: &str = "src/lib.rs";

const LEDGER_CS: &[u8] = b"namespace App.Books\n{\n    public static class Ledger\n    {\n        public static void Post(int amount) { }\n    }\n}\n";
const CONSUMER_CS: &[u8] = b"using App.Books;\n\nnamespace App.Books\n{\n    public class Consumer\n    {\n        public void Run()\n        {\n            Ledger.Post(1);\n        }\n    }\n}\n";
const BANNER_TS: &[u8] = b"import { Component } from '@angular/core';\n\n@Component({\n  selector: 'app-banner',\n  template: '<p>{{ caption }}</p>',\n})\nexport class Banner {\n  caption = 'hello';\n}\n";
const MOTTO_TS: &[u8] = b"import { Component } from '@angular/core';\n\n@Component({\n  selector: 'app-motto-banner',\n  templateUrl: 'motto-banner.component.html',\n})\nexport class MottoBanner {\n  motto = 'static';\n}\n";
const MOTTO_HTML: &[u8] = b"<header>\n  <p>{{ motto }}</p>\n</header>\n";
const LIB_RS: &[u8] = b"pub struct Widget {\n    pub size: usize,\n}\n\npub fn hold(item: &Widget) -> usize {\n    item.size\n}\n";

const FILES: &[(&str, &[u8])] = &[
    (C_SHARP_LEDGER, LEDGER_CS),
    (C_SHARP_CONSUMER, CONSUMER_CS),
    (TS_BANNER, BANNER_TS),
    (TS_MOTTO, MOTTO_TS),
    (HTML_MOTTO, MOTTO_HTML),
    (RUST_LIB, LIB_RS),
];

fn temp_dir(prefix: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = env::temp_dir().join(format!(
        "scout-refs-lossy-{prefix}-{}-{n}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    fs::canonicalize(&dir).expect("canonicalize temp dir")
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
    base: PathBuf,
    repo: PathBuf,
    home: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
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
            .args(args)
            .current_dir(&self.repo)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .output()
            .expect("devscout must run")
    }

    fn refs_json(&self, seed: &str) -> Value {
        let out = self.run(&["refs", seed, "--json"]);
        serde_json::from_slice(&out.stdout).expect("refs --json prints JSON")
    }

    fn refs_text(&self, seed: &str) -> String {
        let out = self.run(&["refs", seed]);
        String::from_utf8(out.stdout).expect("stdout is utf-8")
    }

    fn graph_bytes(&self) -> Vec<u8> {
        fs::read(self.repo.join(".git/scout/graph/graph.json")).expect("read graph.json")
    }

    /// Rewrites one mapped file with raw bytes. Nothing is remapped, so the
    /// graph keeps the rows it built from the original source.
    fn corrupt(&self, rel: &str, body: &[u8]) {
        fs::write(self.repo.join(rel), body).expect("corrupt fixture file");
    }
}

/// `(file, line, source)` of one inbound table of a member answer.
fn member_rows(answer: &Value, table: &str) -> Vec<(String, u64, String)> {
    rows_of(&answer["members"][0]["inbound"][table])
}

/// `(file, line, source)` of one inbound table of a resolved type answer.
fn type_rows(answer: &Value, table: &str) -> Vec<(String, u64, String)> {
    rows_of(&answer["inbound"][table])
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

#[test]
fn refs_lossy_ac_2_csharp_member_row_survives_an_undecodable_line() {
    let fx = Fixture::build("csharp");
    let before = fx.refs_json("Post");
    assert_eq!(
        in_file(&member_rows(&before, "uses-member"), C_SHARP_CONSUMER),
        vec![(9, "Ledger.Post(1);".to_string())]
    );
    let graph_before = fx.graph_bytes();

    fx.corrupt(
        C_SHARP_CONSUMER,
        b"using App.Books;\n\nnamespace App.Books\n{\n    public class Consumer\n    {\n        public void Run()\n        {\n            Ledger.Post(\xff\xfe1);\n        }\n    }\n}\n",
    );

    let after = fx.refs_json("Post");
    assert_eq!(
        in_file(&member_rows(&after, "uses-member"), C_SHARP_CONSUMER),
        vec![(9, "Ledger.Post(\u{fffd}\u{fffd}1);".to_string())],
        "the row keeps its file and line, and its snippet decodes lossily"
    );
    let text = fx.refs_text("Post");
    assert!(
        text.contains(&format!("{C_SHARP_CONSUMER}:9")),
        "text output keeps the row: {text}"
    );
    assert!(
        text.contains("Ledger.Post(\u{fffd}\u{fffd}1);"),
        "text output shows the lossy snippet: {text}"
    );
    assert_eq!(fx.graph_bytes(), graph_before, "queries rewrite no graph");
}

#[test]
fn refs_lossy_ac_2_typescript_inline_template_row_survives_an_undecodable_line() {
    let fx = Fixture::build("typescript");
    let before = fx.refs_json("caption");
    assert_eq!(
        in_file(&member_rows(&before, "uses-member"), TS_BANNER),
        vec![(5, "template: '<p>{{ caption }}</p>',".to_string())]
    );
    let graph_before = fx.graph_bytes();

    fx.corrupt(
        TS_BANNER,
        b"import { Component } from '@angular/core';\n\n@Component({\n  selector: 'app-banner',\n  template: '<p>{{ caption }}</p>\xff\xfe',\n})\nexport class Banner {\n  caption = 'hello';\n}\n",
    );

    let after = fx.refs_json("caption");
    assert_eq!(
        in_file(&member_rows(&after, "uses-member"), TS_BANNER),
        vec![(
            5,
            "template: '<p>{{ caption }}</p>\u{fffd}\u{fffd}',".to_string()
        )]
    );
    let text = fx.refs_text("caption");
    assert!(
        text.contains(&format!("{TS_BANNER}:5")),
        "text output keeps the row: {text}"
    );
    assert_eq!(fx.graph_bytes(), graph_before, "queries rewrite no graph");
}

#[test]
fn refs_lossy_ac_2_angular_html_row_survives_an_undecodable_line() {
    let fx = Fixture::build("angular");
    let before = fx.refs_json("motto");
    assert_eq!(
        in_file(&member_rows(&before, "uses-member"), HTML_MOTTO),
        vec![(2, "<p>{{ motto }}</p>".to_string())]
    );
    let graph_before = fx.graph_bytes();

    fx.corrupt(
        HTML_MOTTO,
        b"<header>\n  <p>{{ motto }}</p>\xff\xfe\n</header>\n",
    );

    let after = fx.refs_json("motto");
    assert_eq!(
        in_file(&member_rows(&after, "uses-member"), HTML_MOTTO),
        vec![(2, "<p>{{ motto }}</p>\u{fffd}\u{fffd}".to_string())]
    );
    let text = fx.refs_text("motto");
    assert!(
        text.contains(&format!("{HTML_MOTTO}:2")),
        "text output keeps the row: {text}"
    );
    assert_eq!(fx.graph_bytes(), graph_before, "queries rewrite no graph");
}

#[test]
fn refs_lossy_ac_2_rust_type_row_keeps_its_lossy_snippet() {
    let fx = Fixture::build("rust");
    let before = fx.refs_json("Widget");
    let before_rows = in_file(&type_rows(&before, "uses-type"), RUST_LIB);
    assert!(
        before_rows.iter().any(|(_, s)| s.contains("&Widget")),
        "the signature line is a row: {before_rows:?}"
    );
    let graph_before = fx.graph_bytes();

    fx.corrupt(
        RUST_LIB,
        b"pub struct Widget {\n    pub size: usize,\n}\n\npub fn hold(item: &Widget\xff\xfe) -> usize {\n    item.size\n}\n",
    );

    let after = fx.refs_json("Widget");
    let after_rows = in_file(&type_rows(&after, "uses-type"), RUST_LIB);
    let lines_before: Vec<u64> = before_rows.iter().map(|r| r.0).collect();
    let lines_after: Vec<u64> = after_rows.iter().map(|r| r.0).collect();
    assert_eq!(
        lines_after, lines_before,
        "no row of the affected file is lost"
    );
    assert!(
        after_rows
            .iter()
            .any(|(_, s)| s.contains("&Widget\u{fffd}\u{fffd})")),
        "the signature row renders the bad bytes lossily: {after_rows:?}"
    );
    let text = fx.refs_text("Widget");
    assert!(text.contains(RUST_LIB), "text output keeps the row: {text}");
    assert_eq!(fx.graph_bytes(), graph_before, "queries rewrite no graph");
}
