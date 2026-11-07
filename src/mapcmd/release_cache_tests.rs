use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "release-fragment-map-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join("src")).unwrap();
        for (name, text) in [
            ("A.cs", "namespace Orchard { public class Apple {} }"),
            (
                "B.cs",
                "namespace Orchard { public class Basket { Apple item; } }",
            ),
            ("view.ts", "export class View {}"),
            ("lib.rs", "pub struct Crate;"),
            ("view.html", "<span>{{ value }}</span>"),
        ] {
            fs::write(root.join("src").join(name), text).unwrap();
        }
        Self(root)
    }

    fn map(&self) -> (MapReport, usize) {
        let calls = AtomicUsize::new(0);
        let report = map_with_extractor(&self.0, &[], MapOptions::default(), &|rel, text| {
            calls.fetch_add(1, Ordering::Relaxed);
            dispatch::reparse(rel, text)
        })
        .unwrap();
        (report, calls.load(Ordering::Relaxed))
    }

    fn paths(&self) -> [PathBuf; 2] {
        [
            graph::fragments_cache_path(&self.0),
            crate::graph::fragments_index_path(&self.0),
        ]
    }

    fn assert_pair(&self) {
        let pair = graph::read_fragment_pair(&self.0);
        assert!(pair.usable);
        assert_eq!(pair.index.len(), 5);
        let graph_text = fs::read_to_string(graph::graph_json_path(&self.0)).unwrap();
        for name in ["Apple", "Basket", "View", "Crate"] {
            assert!(graph_text.contains(name), "missing {name}");
        }
        for path in self.paths() {
            let value: serde_json::Value =
                serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            assert_eq!(value["build_identity"], env!("FRAGMENT_BUILD_IDENTITY"));
        }
    }

    fn cold_then_warm(&self) {
        let (cold, calls) = self.map();
        assert!(cold.graph_rebuilt);
        assert_eq!(calls, 5);
        self.assert_pair();
        let (warm, calls) = self.map();
        assert!(!warm.graph_rebuilt);
        assert_eq!(calls, 0);
        self.assert_pair();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn edit(path: &Path, change: impl FnOnce(&mut serde_json::Value)) {
    let mut value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    change(&mut value);
    fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
}

#[test]
fn release_fragment_cache_ac_2_previous_pairs_are_cold() {
    for generation in [44, 62, 63] {
        let f = Fixture::new();
        f.map();
        for (path, prefix) in f.paths().into_iter().zip(["fragments", "fragments-index"]) {
            edit(&path, |v| {
                v.as_object_mut().unwrap().remove("build_identity");
            });
            fs::rename(
                &path,
                path.parent()
                    .unwrap()
                    .join(format!("{prefix}-v{generation}.json")),
            )
            .unwrap();
        }
        f.cold_then_warm();
        if generation == graph::fragment_generation() {
            continue;
        }
        for prefix in ["fragments", "fragments-index"] {
            assert!(!f.paths()[0]
                .parent()
                .unwrap()
                .join(format!("{prefix}-v{generation}.json"))
                .exists());
        }
    }
}

#[test]
fn release_fragment_cache_ac_3_different_and_interrupted_identities_are_cold() {
    let f = Fixture::new();
    f.map();
    for changed in [vec![0, 1], vec![0], vec![1], vec![0, 1]] {
        for i in changed {
            edit(&f.paths()[i], |v| {
                v["build_identity"] = "a".repeat(64).into();
            });
        }
        edit(&f.paths()[0], |v| {
            v["entries"]["src/A.cs"]["fragment"]["defs"] = serde_json::json!([]);
        });
        f.cold_then_warm();
    }
    let names: Vec<_> = fs::read_dir(f.paths()[0].parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        names
            .iter()
            .filter(|n| n.to_string_lossy().starts_with("fragments"))
            .count(),
        2
    );
}

#[test]
fn release_fragment_cache_ac_4_identical_builds_reuse_without_extraction() {
    Fixture::new().cold_then_warm();
}

#[test]
fn release_fragment_cache_ac_5_unusable_pair_cannot_authorize_map_or_strict_read() {
    let f = Fixture::new();
    let out = crate::test_process::git_command()
        .args(["init", "-q"])
        .current_dir(&f.0)
        .output()
        .unwrap();
    assert!(out.status.success());
    f.map();
    let owner = freshness::record::owner_of(&f.0).unwrap();
    for i in [0, 1] {
        for invalid in [
            serde_json::Value::Null,
            serde_json::json!(7),
            serde_json::json!(""),
            serde_json::json!("f".repeat(63)),
            serde_json::json!("G".repeat(64)),
            serde_json::json!("é".repeat(32)),
            serde_json::json!("F".repeat(64)),
            serde_json::json!("a".repeat(64)),
        ] {
            edit(&f.paths()[i], |v| {
                v["build_identity"] = invalid;
            });
            assert!(graph::read_fragments_messaging(&f.0, &owner).is_err());
            f.cold_then_warm();
        }
        for field in ["build_identity", "payload", "owner"] {
            edit(&f.paths()[i], |v| {
                v.as_object_mut().unwrap().remove(field);
            });
            assert!(graph::read_fragments_messaging(&f.0, &owner).is_err());
            f.cold_then_warm();
        }
        for (field, value) in [
            ("payload", serde_json::json!(999)),
            ("owner", serde_json::json!("foreign")),
        ] {
            edit(&f.paths()[i], |v| {
                v[field] = value;
            });
            assert!(graph::read_fragments_messaging(&f.0, &owner).is_err());
            f.cold_then_warm();
        }
        fs::write(&f.paths()[i], b"{").unwrap();
        assert!(graph::read_fragments_messaging(&f.0, &owner).is_err());
        f.cold_then_warm();
        fs::remove_file(&f.paths()[i]).unwrap();
        assert!(graph::read_fragments_messaging(&f.0, &owner).is_err());
        f.cold_then_warm();
    }
    edit(&f.paths()[0], |v| {
        v["entries"].as_object_mut().unwrap().remove("src/A.cs");
    });
    assert!(graph::read_fragments_messaging(&f.0, &owner).is_err());
    f.cold_then_warm();
    edit(&f.paths()[1], |v| {
        v["entries"]["src/A.cs"] = 0.into();
    });
    assert!(graph::read_fragments_messaging(&f.0, &owner).is_err());
    f.cold_then_warm();
    fs::write(&f.paths()[0], [255]).unwrap();
    assert!(graph::read_fragments_messaging(&f.0, &owner).is_err());
    f.cold_then_warm();
    assert!(graph::read_fragments_messaging(&f.0, &owner).is_ok());
}

#[test]
fn release_fragment_cache_ac_5_empty_scope_replaces_an_unusable_pair() {
    let f = Fixture::new();
    fs::remove_dir_all(f.0.join("src")).unwrap();
    f.map();
    fs::write(&f.paths()[1], b"{}").unwrap();
    let (cold, calls) = f.map();
    assert!(cold.graph_rebuilt);
    assert_eq!(calls, 0);
    assert!(graph::read_fragment_pair(&f.0).usable);
    assert!(!f.map().0.graph_rebuilt);
}

#[test]
fn release_fragment_cache_ac_6_release_paths_and_numeric_generation_agree() {
    let f = Fixture::new();
    assert_eq!(graph::fragment_generation(), 63);
    assert!(f.paths()[0].ends_with("fragments-v63.json"));
    assert!(f.paths()[1].ends_with("fragments-index-v63.json"));
}

#[test]
fn release_fragment_cache_ac_3_concurrent_maps_publish_one_complete_pair() {
    let f = Fixture::new();
    f.map();
    edit(&f.paths()[1], |v| {
        v["build_identity"] = "b".repeat(64).into();
    });
    let barrier = std::sync::Barrier::new(2);
    let outcomes = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    let (report, calls) = f.map();
                    (report.graph_rebuilt, calls)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(outcomes.iter().filter(|(rebuilt, _)| *rebuilt).count(), 1);
    assert_eq!(outcomes.iter().map(|(_, calls)| calls).sum::<usize>(), 5);
    f.assert_pair();
}
