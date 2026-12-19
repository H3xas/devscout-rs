use super::*;
use crate::freshness::{validate, FreshnessState, UnknownReason};
use std::path::Path;

fn root(label: &str) -> crate::test_process::TestPath {
    let root = indexed_root(label);
    git(&root, &["commit", "--allow-empty", "-qm", "initial"]);
    root
}

fn replace(path: &Path) {
    let copy = path.with_extension("copy");
    fs::copy(path, &copy).unwrap();
    fs::rename(copy, path).unwrap();
}

fn changed(mutate: impl FnOnce(&Path)) {
    let root = root("observed-change");
    let begin = validate::begin(&root, &root);
    mutate(&root);
    let result = begin.finish();
    assert_eq!(
        result.state,
        FreshnessState::Unknown {
            reason: UnknownReason::IndexChanged
        }
    );
    assert!(result.warning.unwrap().contains("changed while"));
}

#[test]
fn freshness_cause_ac_5_generation_transition() {
    crate::test_process::run_test(None, || {
        changed(|r| {
            record::write_digests(r, "new", &BTreeMap::new()).unwrap();
            if let record::RecordState::Published(mut published) = record::read_record(r) {
                published.generation = "new".into();
                record::write_record(r, &published).unwrap();
            }
        });
    })
}
#[test]
fn freshness_cause_ac_5_record_disappearance() {
    crate::test_process::run_test(None, || {
        changed(|r| fs::remove_file(record::record_path(r).unwrap()).unwrap());
    })
}
#[test]
fn freshness_cause_ac_5_same_generation_record_replacement() {
    crate::test_process::run_test(None, || {
        changed(|r| replace(&record::record_path(r).unwrap()));
    })
}
#[test]
fn freshness_cause_ac_5_graph_replacement() {
    crate::test_process::run_test(None, || {
        changed(|r| replace(&crate::graph::graph_json_path(r).unwrap()));
    })
}
#[test]
fn freshness_cause_ac_5_manifest_replacement() {
    crate::test_process::run_test(None, || {
        changed(|r| replace(&validate::manifest_artifact_path(r).unwrap()));
    })
}
#[test]
fn freshness_cause_ac_5_transition_over_static_table_failure() {
    crate::test_process::run_test(None, || {
        let root = root("static-and-moving");
        fs::remove_file(record::digest_path(&root).unwrap()).unwrap();
        let begin = validate::begin(&root, &root);
        replace(&crate::graph::graph_json_path(&root).unwrap());
        assert_eq!(
            begin.finish().state,
            FreshnessState::Unknown {
                reason: UnknownReason::IndexChanged
            }
        );
    })
}
#[test]
fn freshness_cause_ac_5_transition_over_static_artifact_failure() {
    crate::test_process::run_test(None, || {
        let root = root("static-and-moving-artifact");
        replace(&crate::graph::graph_json_path(&root).unwrap());
        let begin = validate::begin(&root, &root);
        replace(&validate::manifest_artifact_path(&root).unwrap());
        assert_eq!(
            begin.finish().state,
            FreshnessState::Unknown {
                reason: UnknownReason::IndexChanged
            }
        );
    })
}

fn export_changed(setup: impl Fn(&Path), mut mutate: impl FnMut(&Path)) {
    for existing in [false, true] {
        let root = root("export-transition");
        setup(&root);
        let out = root.join("facts.jsonl");
        if existing {
            fs::write(&out, b"sentinel").unwrap();
        }
        let before = ArtifactIdentity::of(&out);
        let result = super::super::write_export(
            snapshot::load_bracketed(&root, &root, &mut mutate),
            Some(&out),
        );
        assert!(matches!(
            result,
            Err(super::super::ExportError::Refused(
                ExportRefusal::IndexChanged(_)
            ))
        ));
        assert_eq!(ArtifactIdentity::of(&out), before);
        if existing {
            assert_eq!(fs::read(&out).unwrap(), b"sentinel");
        }
    }
}

#[test]
fn freshness_cause_ac_7_closing_generation_transition() {
    crate::test_process::run_test(None, || {
        export_changed(
            |_| {},
            |r| {
                if let record::RecordState::Published(mut published) = record::read_record(r) {
                    published.generation = "new".into();
                    record::write_record(r, &published).unwrap();
                }
            },
        );
    })
}
#[test]
fn freshness_cause_ac_7_closing_record_disappearance() {
    crate::test_process::run_test(None, || {
        export_changed(
            |_| {},
            |r| fs::remove_file(record::record_path(r).unwrap()).unwrap(),
        );
    })
}
#[test]
fn freshness_cause_ac_7_closing_record_replacement() {
    crate::test_process::run_test(None, || {
        export_changed(|_| {}, |r| replace(&record::record_path(r).unwrap()));
    })
}
#[test]
fn freshness_cause_ac_7_closing_graph_replacement() {
    crate::test_process::run_test(None, || {
        export_changed(
            |_| {},
            |r| replace(&crate::graph::graph_json_path(r).unwrap()),
        );
    })
}
#[test]
fn freshness_cause_ac_7_closing_manifest_replacement() {
    crate::test_process::run_test(None, || {
        export_changed(
            |_| {},
            |r| replace(&validate::manifest_artifact_path(r).unwrap()),
        );
    })
}
#[test]
fn freshness_cause_ac_7_closing_transition_over_static_digest_failure() {
    crate::test_process::run_test(None, || {
        export_changed(
            |r| fs::remove_file(record::digest_path(r).unwrap()).unwrap(),
            |r| replace(&crate::graph::graph_json_path(r).unwrap()),
        );
    })
}

#[test]
fn freshness_cause_ac_3_marker_without_published_artifacts() {
    crate::test_process::run_test(None, || {
        let root = root("marker-only");
        fs::remove_file(crate::graph::graph_json_path(&root).unwrap()).unwrap();
        record::write_marker(&root, &record::owner_of(&root).unwrap()).unwrap();
        let result = validate::begin(&root, &root).finish();
        assert_eq!(
            result.state,
            FreshnessState::Unknown {
                reason: UnknownReason::IndexChanged
            }
        );
        assert!(result
            .warning
            .unwrap()
            .contains("running or was interrupted"));
    })
}
