use super::fixtures::Fixture;
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Output, Stdio};

fn hook(f: &Fixture, kind: &str, payload: &Value, content: Option<&Path>) -> Output {
    let mut command = f.command();
    if let Some(path) = content {
        command.env("SCOUT_CONTENT_DB", path);
    }
    let mut child = command
        .args(["hook", kind])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn read(f: &Fixture, file: &str) -> Value {
    json!({"session_id":"session", "tool_input":{"file_path":f.root.as_path().join(file)},
        "tool_response":{"text":"shared content\n"}})
}

fn diagnostic(out: &Output, hook: bool) {
    assert_eq!(out.status.code(), Some(if hook { 0 } else { 1 }), "{out:?}");
    let text = String::from_utf8_lossy(if hook { &out.stderr } else { &out.stdout });
    assert!(
        text.contains("repository-tracked")
            && text.contains("not opened")
            && text.contains("regenerate"),
        "{out:?}"
    );
    if hook {
        assert!(out.stdout.is_empty(), "{out:?}");
    }
}

#[test]
fn tracked_sqlite_store_ac_3_cache_cli_and_hook_openers() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new(true);
        fs::write(f.db(), b"invalid").unwrap();
        fs::write(f.root.join("file.txt"), "shared content\n").unwrap();
        f.stage(&f.db());
        let before = f.snapshot(&f.db());
        for args in [
            vec!["stats"],
            vec!["clear", "--older-than", "1d"],
            vec!["clear", "--session", "session"],
        ] {
            diagnostic(&f.command().args(args).output().unwrap(), false);
        }
        let full = read(&f, "file.txt");
        let mut partial = full.clone();
        partial["tool_input"]["offset"] = json!(1);
        partial["tool_input"]["limit"] = json!(1);
        for payload in [full, partial] {
            diagnostic(&hook(&f, "read", &payload, None), true);
        }
        let payload = json!({"session_id":"session", "cwd": f.root.as_path(), "tool_input":{"command":"cat file.txt"},
            "tool_response":{"stdout":"a".repeat(300),"stderr":""}});
        diagnostic(&hook(&f, "bash", &payload, None), true);
        f.assert_unchanged(&before);
    })
}

#[test]
fn tracked_sqlite_store_ac_3_content_refusal_skips_only_cross_root_dedup() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new(true);
        let other = Fixture::new(false);
        for root in [&f.root, &other.root] {
            fs::write(root.join("file.txt"), "shared content\n").unwrap();
        }
        let content = f.root.join("content.db");
        let seed = hook(&other, "read", &read(&other, "file.txt"), Some(&content));
        assert!(seed.status.success() && seed.stderr.is_empty(), "{seed:?}");
        assert!(seed.stdout.is_empty(), "{seed:?}");
        let conn = rusqlite::Connection::open(&content).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM content", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        drop(conn);
        f.stage(&content);
        let before = f.snapshot(&content);
        let output = hook(&f, "read", &read(&f, "file.txt"), Some(&content));
        diagnostic(&output, true);
        f.assert_unchanged(&before);
        let db = devscout_rs::store::open_store(&f.root).unwrap();
        let delivered: i64 = db
            .query_row(
                "SELECT bytes_delivered FROM reads WHERE rel_path='file.txt'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(delivered > 0);
        let stats = f
            .command()
            .args(["stats"])
            .env("SCOUT_CONTENT_DB", &content)
            .output()
            .unwrap();
        diagnostic(&stats, false);
        f.assert_unchanged(&before);
    })
}

#[test]
fn tracked_sqlite_store_ac_3_ordinary_content_failure_keeps_fallback() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new(false);
        fs::write(f.root.join("file.txt"), "shared content\n").unwrap();
        let path = f.root.join("missing-parent/content.db");
        let output = hook(&f, "read", &read(&f, "file.txt"), Some(&path));
        assert!(
            output.status.success() && output.stdout.is_empty() && output.stderr.is_empty(),
            "{output:?}"
        );
        let stats = f
            .command()
            .args(["stats"])
            .env("SCOUT_CONTENT_DB", &path)
            .output()
            .unwrap();
        assert!(stats.status.success(), "{stats:?}");
    })
}

#[test]
fn tracked_sqlite_store_ac_4_inherited_git_redirections_cannot_select_decoy() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new(true);
        let decoy = Fixture::new(true);
        fs::write(f.db(), b"invalid").unwrap();
        f.stage(&f.db());
        let out = f
            .command()
            .args(["stats"])
            .env("GIT_DIR", decoy.root.join(".git"))
            .env("GIT_WORK_TREE", &decoy.root)
            .env("GIT_INDEX_FILE", decoy.root.join(".git/index"))
            .env("GIT_COMMON_DIR", decoy.root.join(".git"))
            .env("GIT_LITERAL_PATHSPECS", "0")
            .env("GIT_GLOB_PATHSPECS", "1")
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "core.worktree")
            .env("GIT_CONFIG_VALUE_0", &decoy.root)
            .output()
            .unwrap();
        diagnostic(&out, false);
    })
}
