//! The read hook's offer under the same rule freshness follows: an offer only
//! when the reading worktree owns the index and the file on disk still hashes
//! to the bytes that index recorded.

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use fixture::{Fixture, BASELINE};

const EDITED: &str = "namespace App.Widgets\n{\n    public interface IWidget\n    {\n        void Render();\n        void Resize();\n    }\n}\n";

fn full_read_payload(file_path: &Path, body: &str, session: &str) -> String {
    let lines = body.matches('\n').count();
    format!(
        r#"{{"session_id":"{session}","tool_name":"Read","tool_input":{{"file_path":{fp}}},"tool_response":{{"type":"text","file":{{"filePath":{fp},"content":{content},"numLines":{lines},"startLine":1,"totalLines":{lines}}}}}}}"#,
        fp = serde_json::to_string(&file_path.to_string_lossy()).unwrap(),
        content = serde_json::to_string(body).unwrap(),
    )
}

/// Feeds one read payload to `devscout hook read` in `dir` and returns stdout.
fn hook_read(fx: &Fixture, dir: &Path, payload: &str) -> String {
    hook_read_with_path(fx, dir, payload, None)
}

fn hook_read_with_path(
    fx: &Fixture,
    dir: &Path,
    payload: &str,
    path_override: Option<String>,
) -> String {
    hook_with_kind(fx, dir, payload, path_override, "read")
}

fn hook_with_kind(
    fx: &Fixture,
    dir: &Path,
    payload: &str,
    path_override: Option<String>,
    kind: &str,
) -> String {
    let mut cmd = test_process::devscout_command();
    cmd.args(["hook", kind])
        .current_dir(dir)
        .env("HOME", &fx.home)
        .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
        .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = path_override {
        cmd.env("PATH", path);
    }
    let mut child = cmd.spawn().expect("spawn devscout hook read");
    child
        .stdin
        .as_mut()
        .expect("open stdin")
        .write_all(payload.as_bytes())
        .expect("write stdin payload");
    let out = child.wait_with_output().expect("hook read must run");
    assert_eq!(out.status.code(), Some(0), "hooks fail open: {out:?}");
    String::from_utf8(out.stdout).expect("stdout is utf-8")
}

fn offers(output: &str) -> bool {
    output.contains("this file is indexed")
}

#[test]
fn index_freshness_ac_9_an_offer_comes_from_the_owning_worktree() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("ac9-offer", BASELINE);
        let file = fx.root.join("src/IWidget.cs");
        let body = fx.read("src/IWidget.cs");

        let out = hook_read(&fx, &fx.root, &full_read_payload(&file, &body, "s1"));
        assert!(
            offers(&out),
            "a fresh read of an indexed file offers: {out:?}"
        );
    })
}

#[test]
fn index_freshness_ac_9_a_sibling_worktree_gets_no_offer() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("ac9-sibling", BASELINE);
        let linked = fx.add_worktree("linked");
        let init = test_process::devscout_command()
            .args(["init", "--no-hooks", "--no-map"])
            .current_dir(&linked)
            .env("HOME", &fx.home)
            .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
            .output()
            .expect("init in the linked worktree");
        assert!(init.status.success(), "{init:?}");

        let file = linked.join("src/IWidget.cs");
        let body = fs::read_to_string(&file).unwrap();
        let out = hook_read(&fx, &linked, &full_read_payload(&file, &body, "s2"));
        assert!(
            !offers(&out),
            "the index belongs to another worktree, so it certifies nothing here: {out:?}"
        );
    })
}

#[test]
fn index_freshness_ac_9_a_second_edit_of_a_dirty_file_gets_no_offer() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("ac9-edit", BASELINE);
        let file = fx.root.join("src/IWidget.cs");
        let body = fx.read("src/IWidget.cs");
        assert!(offers(&hook_read(
            &fx,
            &fx.root,
            &full_read_payload(&file, &body, "s3-1")
        )));

        fx.write("src/IWidget.cs", EDITED);
        let out = hook_read(&fx, &fx.root, &full_read_payload(&file, EDITED, "s3-2"));
        assert!(
            !offers(&out),
            "the file's bytes are no longer the ones the index recorded: {out:?}"
        );
    })
}

#[test]
fn index_freshness_ac_9_a_legacy_record_gets_no_offer() {
    crate::test_process::run_test(None, || {
        let (fx, sha) = Fixture::mapped("ac9-legacy", BASELINE);
        fx.write_legacy_record(&sha);
        let file = fx.root.join("src/IWidget.cs");
        let body = fx.read("src/IWidget.cs");
        let out = hook_read(&fx, &fx.root, &full_read_payload(&file, &body, "s4"));
        assert!(!offers(&out), "{out:?}");
    })
}

#[test]
fn index_freshness_ac_9_an_in_progress_marker_gets_no_offer() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("ac9-marker", BASELINE);
        let owner = fx.owner();
        fx.write_marker(&owner);
        let file = fx.root.join("src/IWidget.cs");
        let body = fx.read("src/IWidget.cs");
        let out = hook_read(&fx, &fx.root, &full_read_payload(&file, &body, "s5"));
        assert!(!offers(&out), "{out:?}");
    })
}

#[test]
fn index_freshness_ac_9_the_head_moved_note_and_the_repeat_read_stub_are_unchanged() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("ac9-note", BASELINE);
        let file = fx.root.join("src/IWidget.cs");
        let body = fx.read("src/IWidget.cs");

        let first = hook_read(&fx, &fx.root, &full_read_payload(&file, &body, "s6"));
        assert!(offers(&first), "{first:?}");

        let repeat = hook_read(&fx, &fx.root, &full_read_payload(&file, &body, "s6"));
        assert!(
            repeat.contains("unchanged since first read this session"),
            "a repeat read still stubs: {repeat:?}"
        );

        // A different body, so the repeat-read stub cannot answer first.
        fx.advance_head();
        fx.write("src/IWidget.cs", EDITED);
        let after = hook_read(&fx, &fx.root, &full_read_payload(&file, EDITED, "s6"));
        assert!(
            after.contains("manifest stale — HEAD moved since last map"),
            "the HEAD-moved note is unchanged: {after:?}"
        );
    })
}

#[cfg(unix)]
#[test]
fn index_freshness_ac_9_the_hook_runs_no_git_status_per_read() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::PermissionsExt;

        let (fx, _sha) = Fixture::mapped("ac9-nospawn", BASELINE);
        let real = Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .expect("locate git");
        let real = String::from_utf8(real.stdout).unwrap().trim().to_string();

        let shim_dir = fx.base.join("hook-shim");
        fs::create_dir_all(&shim_dir).unwrap();
        let tally = shim_dir.join("status-count");
        let shim = shim_dir.join("git");
        fs::write(
        &shim,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do\n  if [ \"$a\" = \"status\" ]; then\n    echo s >> {tally}\n  fi\ndone\nexec {real} \"$@\"\n",
            tally = tally.display()
        ),
    )
    .unwrap();
        fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();

        let file = fx.root.join("src/IWidget.cs");
        let body = fx.read("src/IWidget.cs");
        let out = hook_read_with_path(
            &fx,
            &fx.root,
            &full_read_payload(&file, &body, "s7"),
            Some(format!(
                "{}:{}",
                shim_dir.display(),
                std::env::var("PATH").unwrap_or_default()
            )),
        );
        assert!(offers(&out), "{out:?}");
        assert!(
            !tally.exists(),
            "the hook decides from the record and the file's own digest, never from git status"
        );
    })
}

#[test]
fn nested_worktree_root_ac_4_read_and_bash_use_nested_cache_identities() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("nested-hook", BASELINE);
        let nested = fx.root.join("worktrees/nested");
        fixture::git(
            &fx.root,
            &[
                "worktree",
                "add",
                "--detach",
                nested.to_str().unwrap(),
                "HEAD",
            ],
        );
        let file = nested.join("src/NestedOnly.cs");
        let body = "public class NestedOnly {}\n";
        fs::write(&file, body).unwrap();
        let payload = full_read_payload(&file, body, "before-nested-map");
        assert!(!offers(&hook_read(&fx, &fx.root, &payload)));
        assert!(fx.run_in(&nested, &["map", "."]).status.success());
        let payload = full_read_payload(&file, body, "nested-read");
        let first = hook_read(&fx, &fx.root, &payload);
        assert!(offers(&first), "{first}");
        assert!(first.contains("NestedOnly"), "{first}");
        let repeat = hook_read(&fx, &fx.root, &payload);
        assert!(
            repeat.contains("unchanged since first read this session"),
            "{repeat}"
        );
        let inner = devscout_rs::store::open_store(&nested).unwrap();
        assert!(
            devscout_rs::store::lookup_read(&inner, "nested-read", "src/NestedOnly.cs", "")
                .unwrap()
                .is_some()
        );
        let outer = devscout_rs::store::open_store(&fx.root).unwrap();
        assert!(devscout_rs::store::lookup_read(
            &outer,
            "nested-read",
            "worktrees/nested/src/NestedOnly.cs",
            ""
        )
        .unwrap()
        .is_none());
        let stdout = "a long output line for the hook\n".repeat(100);
        let mut bash = serde_json::json!({
            "tool_name": "Bash", "session_id": "nested-bash",
            "cwd": nested.as_path(),
            "tool_input": {"command": "cat src/NestedOnly.cs"},
            "tool_response": {"stdout": stdout, "stderr": "", "exitCode": 0}
        });
        let nested_bash = bash.to_string();
        assert!(hook_with_kind(&fx, &fx.root, &nested_bash, None, "bash").is_empty());
        let repeat = hook_with_kind(&fx, &fx.root, &nested_bash, None, "bash");
        assert!(
            repeat.contains("identical output already in context"),
            "{repeat}"
        );
        assert!(devscout_rs::store::lookup_bash(
            &inner,
            "nested-bash",
            "cat src/NestedOnly.cs",
            ""
        )
        .unwrap()
        .is_some());
        assert!(devscout_rs::store::lookup_bash(
            &outer,
            "nested-bash",
            "cat src/NestedOnly.cs",
            ""
        )
        .unwrap()
        .is_none());
        bash["cwd"] = serde_json::json!(fx.root.as_path());
        let main_bash = bash.to_string();
        assert!(hook_with_kind(&fx, &nested, &main_bash, None, "bash").is_empty());
        let repeat = hook_with_kind(&fx, &nested, &main_bash, None, "bash");
        assert!(
            repeat.contains("identical output already in context"),
            "{repeat}"
        );
    })
}

#[test]
fn nested_worktree_root_ac_5_submodule_hooks_keep_initialized_root_policy() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("submodule-hook", BASELINE);
        let source = Fixture::empty("hook-submodule-source");
        source.write("src/SubmoduleOnly.cs", "public class SubmoduleOnly {}\n");
        source.commit_all("initial source");
        fixture::git(
            &fx.root,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                source.root.to_str().unwrap(),
                "modules/sub",
            ],
        );
        fx.commit_all("add submodule");
        assert!(fx.run(&["map", "."]).status.success());
        let sub = fx.root.join("modules/sub");
        let file = sub.join("src/SubmoduleOnly.cs");
        let body = fs::read_to_string(&file).unwrap();
        let payload = full_read_payload(&file, &body, "submodule-outer");
        hook_read(&fx, &sub, &payload);
        let outer = devscout_rs::store::open_store(&fx.root).unwrap();
        assert!(devscout_rs::store::lookup_read(
            &outer,
            "submodule-outer",
            "modules/sub/src/SubmoduleOnly.cs",
            ""
        )
        .unwrap()
        .is_some());
        fs::create_dir_all(sub.join(".scout")).unwrap();
        assert!(fx.run_in(&sub, &["map", "."]).status.success());
        let payload = full_read_payload(&file, &body, "submodule-inner");
        let out = hook_read(&fx, &sub, &payload);
        assert!(offers(&out), "{out}");
        let inner = devscout_rs::store::open_store(&sub).unwrap();
        assert!(devscout_rs::store::lookup_read(
            &inner,
            "submodule-inner",
            "src/SubmoduleOnly.cs",
            ""
        )
        .unwrap()
        .is_some());
    })
}

#[test]
fn nested_worktree_root_ac_4_uninitialized_git_roots_leave_hooks_inactive() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::empty("uninitialized-hooks");
        let file = fx.root.join("File.cs");
        let body = "public class Uninitialized {}\n";
        fs::write(&file, body).unwrap();
        let payload = full_read_payload(&file, body, "inactive-read");
        assert!(hook_read(&fx, &fx.root, &payload).is_empty());
        let payload = serde_json::json!({
            "tool_name": "Bash", "session_id": "inactive-bash", "cwd": fx.root.as_path(),
            "tool_input": {"command": "cat File.cs"},
            "tool_response": {"stdout": "line of long output\n".repeat(100), "stderr": "", "exitCode": 0}
        }).to_string();
        assert!(hook_with_kind(&fx, &fx.root, &payload, None, "bash").is_empty());
        assert!(!fx.root.join(".scout").exists());
    })
}

fn concurrent_first_reads(cohort: usize) {
    let (fx, _) = Fixture::mapped("nested root Ω", BASELINE);
    let nested = fx.root.join("worktrees/nested");
    fixture::git(
        &fx.root,
        &[
            "worktree",
            "add",
            "--detach",
            nested.to_str().unwrap(),
            "HEAD",
        ],
    );
    let file = nested.join("src/NestedOnly.cs");
    let body = "public class NestedOnly {}\n";
    fs::write(&file, body).unwrap();
    assert!(fx.run_in(&nested, &["map", "."]).status.success());
    assert!(!nested.join(".scout").exists());
    let sessions = ["concurrent-a", "concurrent-b"];
    let mut children = Vec::new();
    let mut inputs = Vec::new();
    for session in sessions {
        let mut child = test_process::devscout_command()
            .args(["hook", "read"])
            .lease(&fx.base)
            .current_dir(&fx.root)
            .env("HOME", &fx.home)
            .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        input
            .write_all(full_read_payload(&file, body, session).as_bytes())
            .unwrap();
        inputs.push(input);
        children.push(child);
    }
    assert!(!nested.join(".scout/cache.db").exists());
    assert!(!nested.join(".scout").exists());
    drop(inputs);
    let mut diagnostics = format!("cohort {cohort}, sessions {sessions:?}, nested {nested:?}\n");
    let mut failures = Vec::new();
    std::thread::scope(|scope| {
        let reads = children
            .into_iter()
            .map(|child| {
                let test_scope = test_process::TestScope::current();
                scope.spawn(move || {
                    test_scope.attach(|| {
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            test_process::wait_with_output_deadline(
                                child,
                                std::time::Duration::from_secs(30),
                            )
                        }))
                    })
                })
            })
            .collect::<Vec<_>>();
        for (session, read) in sessions.into_iter().zip(reads) {
            match read.join().unwrap() {
                Ok(output) => {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    diagnostics.push_str(&format!(
                        "{session}: status {}, stdout {stdout}, stderr {}\n",
                        output.status,
                        String::from_utf8_lossy(&output.stderr)
                    ));
                    if !output.status.success() || !offers(&stdout) {
                        failures.push(format!("{session}: missing offer or failed child"));
                    }
                }
                Err(_) => failures.push(format!("{session}: child deadline or collector failure")),
            }
        }
    });
    let cache = devscout_rs::store::open_store(&nested);
    let parent = devscout_rs::store::open_store(&fx.root);
    for session in sessions {
        let inner = cache.as_ref().map_err(|e| e.to_string()).and_then(|conn| {
            devscout_rs::store::lookup_read(conn, session, "src/NestedOnly.cs", "")
                .map_err(|e| e.to_string())
        });
        let outer = parent.as_ref().map_err(|e| e.to_string()).and_then(|conn| {
            devscout_rs::store::lookup_read(conn, session, "worktrees/nested/src/NestedOnly.cs", "")
                .map_err(|e| e.to_string())
        });
        diagnostics.push_str(&format!(
            "{session}: nested record {inner:?}, parent record {outer:?}\n"
        ));
        if !matches!(inner, Ok(Some(_))) || !matches!(outer, Ok(None)) {
            failures.push(format!("{session}: wrong read record location"));
        }
    }
    fs::write(
        fx.base.join("concurrent-read-diagnostics.txt"),
        &diagnostics,
    )
    .unwrap();
    assert!(failures.is_empty(), "{failures:?}\n{diagnostics}");
}

#[test]
fn nested_worktree_root_ac_4_concurrent_first_reads_prepare_nested_cache() {
    crate::test_process::run_test(None, || concurrent_first_reads(0))
}

#[test]
fn cache_open_ac_3_both_first_reads_offer_in_forty_fresh_nested_worktrees() {
    crate::test_process::run_test(None, || {
        for cohort in 0..40 {
            concurrent_first_reads(cohort);
        }
        eprintln!(
            "completed 40 fresh nested-worktree cohorts, 80 offers and read records, zero failures"
        );
    })
}

#[test]
fn worktree_index_ac_4_read_offers_remain_distinct_after_sibling_maps() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("local-hook-offers", BASELINE);
        let linked = fx.add_worktree("linked");
        let body = BASELINE[0].1.replace("IWidget", "ISibling");
        fs::write(linked.join("src/IWidget.cs"), &body).unwrap();
        assert!(fx
            .run_in(&linked, &["init", "--no-hooks", "--no-map"])
            .status
            .success());
        assert!(fx.run_in(&linked, &["map", "."]).status.success());
        let linked_offer = hook_read(
            &fx,
            &linked,
            &full_read_payload(&linked.join("src/IWidget.cs"), &body, "linked-local-offer"),
        );
        assert!(
            offers(&linked_offer) && linked_offer.contains("ISibling"),
            "{linked_offer}"
        );
        let main_offer = hook_read(
            &fx,
            &fx.root,
            &full_read_payload(
                &fx.root.join("src/IWidget.cs"),
                BASELINE[0].1,
                "main-local-offer",
            ),
        );
        assert!(
            offers(&main_offer) && main_offer.contains("IWidget"),
            "{main_offer}"
        );
        assert!(!main_offer.contains("ISibling"));
    });
}
