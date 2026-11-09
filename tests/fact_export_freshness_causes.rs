//! Export refusal causes and preservation of requested output files.

#[path = "fact_export_support/mod.rs"]
mod support;

use devscout_rs::freshness::record::ArtifactIdentity;
use serde_json::json;
use std::fs;
use support::Fixture;

fn refused(change: impl FnOnce(&Fixture), reason: &str) {
    let f = Fixture::build("csharp");
    change(&f);
    let target = f.home.join("facts.jsonl");
    for existing in [false, true] {
        if existing {
            fs::write(&target, b"sentinel").unwrap();
        }
        let before = ArtifactIdentity::of(&target);
        for _ in 0..2 {
            let out = f.run(&["export", "--out", target.to_str().unwrap()]);
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            assert!(out.stdout.is_empty());
            let err = String::from_utf8(out.stderr).unwrap();
            assert_eq!(err.lines().count(), 1);
            assert!(err.contains(&format!("({reason})")), "{err}");
            assert_eq!(ArtifactIdentity::of(&target), before);
            if existing {
                assert_eq!(fs::read(&target).unwrap(), b"sentinel");
            }
        }
    }
}

#[test]
fn freshness_cause_ac_7_missing_table() {
    crate::test_process::run_test(None, || {
        refused(
            |f| fs::remove_file(f.state_dir().join("index-digests.json")).unwrap(),
            "legacy-index",
        );
    })
}
#[test]
fn freshness_cause_ac_7_unreadable_table() {
    crate::test_process::run_test(None, || {
        refused(
            |f| fs::write(f.state_dir().join("index-digests.json"), "{").unwrap(),
            "artifact-unreadable",
        );
    })
}
#[test]
fn freshness_cause_ac_7_unsupported_table() {
    crate::test_process::run_test(None, || {
        refused(
            |f| {
                let mut v = f.digests();
                v["version"] = json!(999);
                fs::write(
                    f.state_dir().join("index-digests.json"),
                    serde_json::to_vec(&v).unwrap(),
                )
                .unwrap();
            },
            "unknown-generation",
        );
    })
}
#[test]
fn freshness_cause_ac_7_foreign_table() {
    crate::test_process::run_test(None, || {
        refused(
            |f| {
                let mut v = f.digests();
                v["generation"] = json!("foreign");
                fs::write(
                    f.state_dir().join("index-digests.json"),
                    serde_json::to_vec(&v).unwrap(),
                )
                .unwrap();
            },
            "unknown-generation",
        );
    })
}
fn replace(f: &Fixture, rel: &str) {
    let p = f.state_dir().join(rel);
    let copy = p.with_extension("copy");
    fs::copy(&p, &copy).unwrap();
    fs::rename(copy, p).unwrap();
}
#[test]
fn freshness_cause_ac_7_static_graph() {
    crate::test_process::run_test(None, || {
        refused(|f| replace(f, "graph/graph.json"), "legacy-index");
    })
}
#[test]
fn freshness_cause_ac_7_static_manifest() {
    crate::test_process::run_test(None, || {
        refused(|f| replace(f, "manifest.json"), "legacy-index");
    })
}
#[test]
fn freshness_cause_ac_7_marker() {
    crate::test_process::run_test(None, || {
        refused(
            |f| {
                let mut v = f.record();
                v["state"] = json!("in-progress");
                v["started_at"] = json!("2020-01-01T00:00:00Z");
                fs::write(
                    f.state_path().join("index-state.json"),
                    serde_json::to_vec(&v).unwrap(),
                )
                .unwrap();
            },
            "index-changed",
        );
    })
}

#[test]
fn freshness_cause_ac_7_unreadable_table_file() {
    crate::test_process::run_test(None, || {
        refused(
            |f| {
                let path = f.state_dir().join("index-digests.json");
                fs::remove_file(&path).unwrap();
                fs::create_dir(path).unwrap();
            },
            "artifact-unreadable",
        );
    })
}

mod test_process;
