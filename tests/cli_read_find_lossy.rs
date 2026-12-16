//! Integration tests for `read` and `find` over source files that are not
//! valid UTF-8.
//!
//! Each test maps a small C# repository first, then rewrites one source file
//! with an undecodable byte without remapping, so the graph keeps the
//! declarations it built. The answer must still carry the declaration span and
//! the `find` row, with each bad byte shown as U+FFFD.
//!
//! SAFETY: every spawned process gets HOME, SCOUT_REGISTRY and SCOUT_CONTENT_DB
//! pointed at a fresh temp dir, so the operator's real settings and registry are
//! never read and never written.

mod test_process;

use std::fs;
use std::path::Path;
use std::process::{Output, Stdio};

use serde_json::Value;

const LEDGER: &str = "src/Ledger.cs";

const LEDGER_CS: &[u8] = b"namespace App.Books\n{\n    public class Widget\n    {\n        // note\n        public static void Post(int amount) { }\n    }\n\n    public class WidgetFactory\n    {\n    }\n}\n";

const LOSSY_SPAN: &str = "    public class W\u{fffd}idget\n    {\n        // n\u{fffd}ote\n        public static void Post(int amount) { }\n    }";

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-read-find-lossy-{prefix}")))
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
        let path = repo.join(LEDGER);
        fs::create_dir_all(path.parent().unwrap()).expect("create fixture dir");
        fs::write(&path, LEDGER_CS).expect("write fixture file");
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

    fn stdout(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "devscout {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("stdout is utf-8")
    }

    /// Rewrites the mapped file with raw bytes. Nothing is remapped, so the
    /// graph keeps the declarations it built from the original source.
    fn corrupt(&self) {
        let body: &[u8] = b"namespace App.Books\n{\n    public class W\xffidget\n    {\n        // n\xfeote\n        public static void Post(int amount) { }\n    }\n\n    public class WidgetFactory\n    {\n    }\n}\n";
        fs::write(self.repo.join(LEDGER), body).expect("rewrite fixture file");
        self.forget_content(LEDGER);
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

#[test]
fn read_find_lossy_ac_1_the_span_reaches_both_answers() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("span");
        fx.corrupt();

        let text = fx.stdout(&["read", "Widget"]);
        for line in LOSSY_SPAN.split('\n') {
            assert!(
                text.contains(line),
                "the text answer lost the span line {line:?}:\n{text}"
            );
        }
        assert!(
            text.contains("def: src/Ledger.cs:3-7"),
            "the text answer lost the indexed span: \n{text}"
        );

        let json: Value = serde_json::from_str(&fx.stdout(&["read", "Widget", "--json"]))
            .expect("read prints JSON");
        assert_eq!(json["span"]["file"], Value::String(LEDGER.to_string()));
        assert_eq!(json["span"]["startLine"], Value::from(3));
        assert_eq!(json["span"]["endLine"], Value::from(7));
        assert_eq!(
            json["span"]["source"],
            Value::String(LOSSY_SPAN.to_string())
        );
    })
}

#[test]
fn read_find_lossy_ac_2_a_hit_line_and_its_sibling_keep_their_text() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("find");
        fx.corrupt();

        let text = fx.stdout(&["find", "Widget"]);
        assert!(
            text.contains("src/Ledger.cs:3  public class W\u{fffd}idget"),
            "the hit line lost its text:\n{text}"
        );
        assert!(
            text.contains("src/Ledger.cs:9  public class WidgetFactory"),
            "the valid sibling lost its text:\n{text}"
        );
    })
}
