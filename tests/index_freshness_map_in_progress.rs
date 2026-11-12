//! What other processes see while a `map` runs: from the moment the mapper
//! holds its lock until it publishes its record, a query, the read hook and
//! `export` all see a map in progress. A run that fails before its first
//! artifact write puts the prior record back; a killed run leaves its marker.

#![cfg(unix)]

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Output, Stdio};

use fixture::paused_map::{map_lock_is_held, AfterRelease, PausedMap};
use fixture::{freshness_of, state_of, stderr_of, stdout_of, Fixture, BASELINE};

fn refs_json(fx: &Fixture) -> Output {
    fx.run(&["refs", "IWidget", "--json"])
}

fn assert_index_changed(out: &Output) {
    assert_eq!(state_of(out), "unknown", "{out:?}");
    assert_eq!(
        freshness_of(out)["reason"].as_str().unwrap(),
        "index-changed",
        "{out:?}"
    );
}

fn read_payload(file_path: &Path, body: &str, session: &str) -> String {
    let lines = body.matches('\n').count();
    format!(
        r#"{{"session_id":"{session}","tool_name":"Read","tool_input":{{"file_path":{fp}}},"tool_response":{{"type":"text","file":{{"filePath":{fp},"content":{content},"numLines":{lines},"startLine":1,"totalLines":{lines}}}}}}}"#,
        fp = serde_json::to_string(&file_path.to_string_lossy()).unwrap(),
        content = serde_json::to_string(body).unwrap(),
    )
}

/// Whether a full read of `src/IWidget.cs` in a new hook session gets the
/// first-read offer.
fn hook_offers(fx: &Fixture, session: &str) -> bool {
    let file = fx.root.join("src/IWidget.cs");
    let payload = read_payload(&file, &fx.read("src/IWidget.cs"), session);
    let mut child = fx
        .devscout_in(&fx.root)
        .args(["hook", "read"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn devscout hook read");
    child
        .stdin
        .take()
        .expect("open stdin")
        .write_all(payload.as_bytes())
        .expect("write the payload");
    let out = child.wait_with_output().expect("hook read must run");
    assert_eq!(out.status.code(), Some(0), "hooks fail open: {out:?}");
    stdout_of(&out).contains("this file is indexed")
}

#[test]
fn map_in_progress_ac_1_a_query_during_the_first_git_status_reports_the_running_map() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("mip-ac1", BASELINE);
        let before = refs_json(&fx);
        assert_eq!(state_of(&before), "fresh", "{before:?}");

        let mut map = PausedMap::start(&fx, "status", AfterRelease::RunGit);
        map.wait_until_held();
        assert!(map_lock_is_held(&fx), "the held mapper owns the map lock");

        let during = refs_json(&fx);
        assert_index_changed(&during);
        assert_eq!(
            stderr_of(&during).trim_end(),
            devscout_rs::freshness::index_changed_line("repo"),
            "{during:?}"
        );
        assert!(map.is_running(), "the mapper still runs after the query");

        map.release();
        let status = map.wait();
        assert!(status.success(), "the map completes: {}", map.stderr());
        let after = refs_json(&fx);
        assert_eq!(state_of(&after), "fresh", "{after:?}");
        assert_eq!(stdout_of(&after), stdout_of(&before));
    })
}

#[test]
fn map_in_progress_ac_2_the_hook_and_export_see_the_running_map() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("mip-ac2", BASELINE);
        assert!(hook_offers(&fx, "a"), "a mapped, unchanged file is offered");

        let mut map = PausedMap::start(&fx, "status", AfterRelease::RunGit);
        map.wait_until_held();

        assert!(!hook_offers(&fx, "b"), "no offer while a map runs");
        let export = fx.run(&["export"]);
        assert_eq!(export.status.code(), Some(1), "{export:?}");
        assert!(export.stdout.is_empty(), "a refusal writes no stream");
        let stderr = stderr_of(&export);
        let stderr = stderr.trim_end();
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        assert!(stderr.contains("(index-changed)"), "{stderr}");
        assert!(map.is_running(), "the mapper still runs after the reads");

        map.release();
        assert!(map.wait().success(), "the map completes: {}", map.stderr());
        assert!(hook_offers(&fx, "c"), "the offer comes back after the map");
        let export = fx.run(&["export"]);
        assert_eq!(export.status.code(), Some(0), "{export:?}");
        assert!(!export.stdout.is_empty(), "export writes its stream");
        assert!(!stderr_of(&export).contains("index-changed"), "{export:?}");
    })
}

#[test]
fn map_in_progress_ac_3_an_early_error_puts_the_record_back_byte_for_byte() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("mip-ac3-restore", BASELINE);
        let record = fs::read(fx.record_path()).unwrap();
        let digests = fs::read(fx.digests_path()).unwrap();
        let before = refs_json(&fx);

        let mut map = PausedMap::start(&fx, "ls-files", AfterRelease::Fail);
        map.wait_until_held();
        assert_index_changed(&refs_json(&fx));

        map.release();
        let status = map.wait();
        assert_eq!(status.code(), Some(1), "{}{}", map.stdout(), map.stderr());
        assert_eq!(fs::read(fx.record_path()).unwrap(), record);
        assert_eq!(fs::read(fx.digests_path()).unwrap(), digests);
        let after = refs_json(&fx);
        assert_eq!(state_of(&after), "fresh", "{after:?}");
        assert_eq!(stdout_of(&after), stdout_of(&before));
    })
}

#[test]
fn map_in_progress_ac_3_an_early_error_with_no_record_removes_the_marker() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("mip-ac3-none", BASELINE);
        fs::remove_file(fx.record_path()).unwrap();
        let digests = fs::read(fx.digests_path()).unwrap();

        let mut map = PausedMap::start(&fx, "ls-files", AfterRelease::Fail);
        map.wait_until_held();
        assert_index_changed(&refs_json(&fx));

        map.release();
        let status = map.wait();
        assert_eq!(status.code(), Some(1), "{}{}", map.stdout(), map.stderr());
        assert!(!fx.record_path().exists(), "the marker is removed");
        assert_eq!(fs::read(fx.digests_path()).unwrap(), digests);
    })
}

#[test]
fn map_in_progress_ac_3_a_killed_map_keeps_the_marker_until_a_later_map() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("mip-ac3-killed", BASELINE);

        let mut map = PausedMap::start(&fx, "status", AfterRelease::RunGit);
        map.wait_until_held();
        map.kill_and_abandon();

        assert_eq!(fx.record()["state"].as_str(), Some("in-progress"));
        assert_index_changed(&refs_json(&fx));

        let remap = fx.run(&["map", "."]);
        assert!(remap.status.success(), "{remap:?}");
        assert_eq!(state_of(&refs_json(&fx)), "fresh");
    })
}

mod test_process;
