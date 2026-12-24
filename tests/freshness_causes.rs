//! Freshness metadata causes and preserved query answers.

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use fixture::{freshness_of, stderr_of, stdout_of, Fixture, BASELINE};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

fn artifacts(
    f: &Fixture,
) -> Vec<(
    test_process::TestPath,
    Vec<u8>,
    devscout_rs::freshness::record::ArtifactIdentity,
)> {
    [
        f.record_path(),
        f.digests_path(),
        f.graph_path(),
        f.root.join(".git/scout/index/manifest.json"),
    ]
    .into_iter()
    .filter(|p| p.is_file())
    .map(|p| {
        let bytes = fs::read(&p).unwrap();
        let identity = devscout_rs::freshness::record::ArtifactIdentity::of(&p).unwrap();
        (p, bytes, identity)
    })
    .collect()
}

fn replace(path: &Path) {
    let copy = path.with_extension("copy");
    fs::copy(path, &copy).unwrap();
    fs::rename(copy, path).unwrap();
}

fn table_failure(change: impl Fn(&Fixture), reason: &str) {
    for dirty in [false, true] {
        let (f, _) = Fixture::mapped("table-cause", BASELINE);
        if dirty {
            f.write(BASELINE[1].0, &format!("{}\n", BASELINE[1].1));
        }
        let baseline = f.run(&["refs", "IWidget", "--json"]);
        change(&f);
        let before = artifacts(&f);
        for _ in 0..2 {
            let out = f.run(&["refs", "IWidget", "--json"]);
            assert_eq!(out.status.code(), baseline.status.code());
            assert_eq!(
                freshness_of(&out),
                json!({"state":"unknown", "reason":reason})
            );
            let warning = stderr_of(&out);
            assert!(warning.contains("rebuild"), "{warning}");
            assert!(!warning.contains("changed while"), "{warning}");
            let mut actual: Value = serde_json::from_slice(&out.stdout).unwrap();
            let mut expected: Value = serde_json::from_slice(&baseline.stdout).unwrap();
            actual.as_object_mut().unwrap().remove("freshness");
            expected.as_object_mut().unwrap().remove("freshness");
            assert_eq!(actual, expected);
            assert_eq!(artifacts(&f), before);
        }
    }
}

#[test]
fn freshness_cause_ac_1_deleted_table() {
    crate::test_process::run_test(None, || {
        table_failure(
            |f| fs::remove_file(f.digests_path()).unwrap(),
            "digest-table-unavailable",
        );
    })
}

#[test]
fn freshness_cause_ac_1_clean_tree_missing_table() {
    crate::test_process::run_test(None, || {
        let (f, _) = Fixture::mapped("clean-missing", BASELINE);
        fs::remove_file(f.digests_path()).unwrap();
        let out = f.run(&["refs", "IWidget", "--json"]);
        assert_eq!(freshness_of(&out)["reason"], "digest-table-unavailable");
    })
}

#[test]
fn freshness_cause_ac_1_unreadable_syntax() {
    crate::test_process::run_test(None, || {
        table_failure(
            |f| fs::write(f.digests_path(), "{").unwrap(),
            "digest-table-unavailable",
        );
    })
}

#[test]
fn freshness_cause_ac_1_unsupported_version() {
    crate::test_process::run_test(None, || {
        table_failure(
            |f| {
                let mut v: Value =
                    serde_json::from_slice(&fs::read(f.digests_path()).unwrap()).unwrap();
                v["version"] = json!(999);
                fs::write(f.digests_path(), serde_json::to_vec(&v).unwrap()).unwrap();
            },
            "digest-table-unavailable",
        );
    })
}

#[test]
fn freshness_cause_ac_2_foreign_generation() {
    crate::test_process::run_test(None, || {
        table_failure(
            |f| {
                let mut v: Value =
                    serde_json::from_slice(&fs::read(f.digests_path()).unwrap()).unwrap();
                v["generation"] = json!("foreign");
                fs::write(f.digests_path(), serde_json::to_vec(&v).unwrap()).unwrap();
            },
            "digest-table-unavailable",
        );
    })
}

#[test]
fn freshness_cause_ac_3_marker_over_published_graph() {
    crate::test_process::run_test(None, || {
        let (f, _) = Fixture::mapped("marker", BASELINE);
        f.write_marker(&f.owner());
        for _ in 0..2 {
            let out = f.run(&["refs", "IWidget", "--json"]);
            assert_eq!(freshness_of(&out)["reason"], "index-changed");
            assert!(stderr_of(&out).contains("running or was interrupted"));
        }
    })
}

#[test]
fn freshness_cause_ac_4_graph_identity_mismatch() {
    crate::test_process::run_test(None, || {
        table_failure(|f| replace(&f.graph_path()), "no-index-state");
    })
}

#[test]
fn freshness_cause_ac_4_manifest_identity_mismatch() {
    crate::test_process::run_test(None, || {
        table_failure(
            |f| replace(&f.root.join(".git/scout/index/manifest.json")),
            "no-index-state",
        );
    })
}

#[test]
fn freshness_cause_ac_4_identity_preserving_rename() {
    crate::test_process::run_test(None, || {
        let (f, _) = Fixture::mapped("rename", BASELINE);
        let dir = f.record_path().parent().unwrap().to_path_buf();
        let away = dir.with_file_name("scout-away");
        fs::rename(&dir, &away).unwrap();
        fs::rename(&away, &dir).unwrap();
        let out = f.run(&["refs", "IWidget", "--json"]);
        assert_eq!(freshness_of(&out), json!({"state":"fresh"}));
        assert!(out.stderr.is_empty());
    })
}

// The fresh answer with each row of `file` as a changed file leaves it: no
// source text, and the stale mark.
fn with_changed_rows(answer: &mut Value, file: &str) {
    match answer {
        Value::Array(items) => {
            for item in items {
                with_changed_rows(item, file);
            }
        }
        Value::Object(fields) => {
            if fields.get("file").is_some_and(|f| f == file) && fields.remove("source").is_some() {
                fields.insert("stale".to_string(), Value::Bool(true));
            }
            for value in fields.values_mut() {
                with_changed_rows(value, file);
            }
        }
        _ => {}
    }
}

#[test]
fn freshness_cause_ac_6_shared_query_controls() {
    crate::test_process::run_test(None, || {
        let (f, _) = Fixture::mapped("verbs", BASELINE);
        for verb in ["refs", "read", "impact", "tests", "find"] {
            let args = if verb == "find" {
                vec![verb, "IWidget"]
            } else {
                vec![verb, "IWidget", "--json"]
            };
            let fresh = f.run(&args);
            assert!(fresh.stderr.is_empty(), "{verb}: {fresh:?}");
            if verb != "find" {
                assert_eq!(freshness_of(&fresh), json!({"state":"fresh"}));
                let text = String::from_utf8_lossy(&fresh.stdout);
                let last = if verb == "tests" {
                    "]}}"
                } else {
                    "\"fresh\"}}"
                };
                assert!(text.trim().ends_with(last), "{verb}: {text}");
            }
            f.write(BASELINE[1].0, &format!("{}\n", BASELINE[1].1));
            let stale = f.run(&args);
            assert_eq!(fresh.status.code(), stale.status.code());
            assert!(stderr_of(&stale).contains("stale"), "{verb}: {stale:?}");
            if verb != "find" {
                assert_eq!(freshness_of(&stale)["state"], "stale");
                assert_eq!(freshness_of(&stale)["changedFiles"], 1);
                let mut before: Value = serde_json::from_slice(&fresh.stdout).unwrap();
                let mut after: Value = serde_json::from_slice(&stale.stdout).unwrap();
                before.as_object_mut().unwrap().remove("freshness");
                after.as_object_mut().unwrap().remove("freshness");
                with_changed_rows(&mut before, BASELINE[1].0);
                assert_eq!(before, after);
            }
            if verb == "find" {
                let line = "index is stale: 1 file changed since map; rebuild with devscout map\n";
                let text = String::from_utf8(stale.stdout).unwrap();
                assert!(text.contains(line), "{text}");
                let marked: String = stdout_of(&fresh)
                    .split_inclusive('\n')
                    .map(|row| match row.strip_suffix('\n') {
                        Some(text) if text.starts_with(BASELINE[1].0) => {
                            format!("{text}  (file changed since map)\n")
                        }
                        _ => row.to_string(),
                    })
                    .collect();
                assert_ne!(marked, stdout_of(&fresh), "a row of the changed file");
                assert_eq!(marked, text.replace(line, ""));
            }
            f.write(BASELINE[1].0, BASELINE[1].1);
        }
    })
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn freshness_cause_ac_4_copied_state_directory() {
    crate::test_process::run_test(None, || {
        table_failure(
            |f| {
                let before = artifacts(f);
                let state = f.record_path().parent().unwrap().to_path_buf();
                let copy = state.with_file_name("scout-copy");
                let old = state.with_file_name("scout-original");
                copy_tree(&state, &copy);
                fs::rename(&state, &old).unwrap();
                fs::rename(&copy, &state).unwrap();
                let after = artifacts(f);
                for ((p, bytes, identity), (end_p, end_bytes, end_identity)) in
                    before.iter().zip(after.iter())
                {
                    assert_eq!(p, end_p);
                    assert_eq!(bytes, end_bytes);
                    assert_ne!(identity, end_identity);
                }
            },
            "no-index-state",
        );
    })
}

#[test]
fn freshness_cause_ac_1_unsupported_format() {
    crate::test_process::run_test(None, || {
        table_failure(
            |f| {
                let mut v: Value =
                    serde_json::from_slice(&fs::read(f.digests_path()).unwrap()).unwrap();
                v["format"] = json!("unrecognized-table");
                fs::write(f.digests_path(), serde_json::to_vec(&v).unwrap()).unwrap();
            },
            "digest-table-unavailable",
        );
    })
}

#[test]
fn freshness_cause_ac_1_unreadable_table_file() {
    crate::test_process::run_test(None, || {
        table_failure(
            |f| {
                fs::remove_file(f.digests_path()).unwrap();
                fs::create_dir(f.digests_path()).unwrap();
            },
            "digest-table-unavailable",
        );
    })
}

#[test]
fn non_utf8_paths_ac_5_malformed_digest_identity_has_static_cause() {
    crate::test_process::run_test(None, || {
        table_failure(
            |f| {
                let mut value: Value =
                    serde_json::from_slice(&fs::read(f.digests_path()).unwrap()).unwrap();
                value["files"]["\0unix:ff00"] = json!("digest");
                fs::write(f.digests_path(), serde_json::to_vec(&value).unwrap()).unwrap();
            },
            "digest-table-unavailable",
        );
    })
}

#[test]
fn non_utf8_paths_ac_5_unsupported_manifest_encoding_is_static_uncertifiability() {
    crate::test_process::run_test(None, || {
        let (f, _) = Fixture::mapped("manifest-encoding", BASELINE);
        let path = f.root.join(".git/scout/index/manifest.json");
        let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["path_encoding"] = json!("unsupported");
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        let mut record: Value =
            serde_json::from_slice(&fs::read(f.record_path()).unwrap()).unwrap();
        record["artifacts"]["manifest"] = serde_json::to_value(
            devscout_rs::freshness::record::ArtifactIdentity::of(&path).unwrap(),
        )
        .unwrap();
        fs::write(f.record_path(), serde_json::to_vec(&record).unwrap()).unwrap();
        let begin = devscout_rs::freshness::validate::begin(&f.root, &f.root);
        assert_eq!(
            begin.finish().state,
            devscout_rs::freshness::FreshnessState::Unknown {
                reason: devscout_rs::freshness::UnknownReason::NoIndexState,
            }
        );
    })
}

mod test_process;

#[test]
fn fixture_cleanup_ac_1_returned_worktree_retains_its_base() {
    test_process::run_test(None, || {
        let (linked, base) = {
            let (fixture, _) = Fixture::mapped("returned-worktree", BASELINE);
            let base = fixture.base.as_path().to_path_buf();
            (fixture.add_worktree("linked"), base)
        };
        assert!(base.is_dir());
        assert!(linked.join(BASELINE[0].0).is_file());
        drop(linked);
        assert!(!base.exists());
    });
}

#[test]
fn fixture_cleanup_ac_2_returned_builder_retains_override_home() {
    test_process::run_test(None, || {
        let (mut command, base, home) = {
            let fixture = Fixture::empty("returned-builder");
            let base = fixture.base.as_path().to_path_buf();
            let home = fixture.home.as_path().to_path_buf();
            (fixture.devscout_in(&fixture.root), base, home)
        };
        assert!(home.is_dir());
        assert!(command.arg("--version").output().unwrap().status.success());
        drop(command);
        assert!(!base.exists());
    });
}
