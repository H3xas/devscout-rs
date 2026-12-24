use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fixture(crate::test_process::TestPath);

impl Fixture {
    fn new() -> Self {
        let root = crate::test_process::fresh_dir("release-fragment-map");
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
            graph::fragments_cache_path(&self.0).unwrap(),
            crate::graph::fragments_index_path(&self.0).unwrap(),
        ]
    }

    fn strict(
        &self,
        owner: &str,
    ) -> Result<Vec<(String, graph::FragMessaging)>, graph::StrictCacheError> {
        let bytes = fs::read(graph::graph_json_path(&self.0).unwrap()).unwrap();
        graph::read_fragments_messaging(&self.0, owner, &bytes)
    }

    fn assert_pair(&self) {
        let pair = graph::read_fragment_pair(&self.0);
        assert!(pair.usable);
        assert_eq!(pair.index.len(), 5);
        let graph_text = fs::read_to_string(graph::graph_json_path(&self.0).unwrap()).unwrap();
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

fn edit(path: &Path, change: impl FnOnce(&mut serde_json::Value)) {
    let mut value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    change(&mut value);
    fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
}

#[test]
fn release_fragment_cache_ac_2_previous_pairs_are_cold() {
    crate::test_process::run_test(None, || {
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
            for prefix in ["fragments", "fragments-index"] {
                assert!(!f.paths()[0]
                    .parent()
                    .unwrap()
                    .join(format!("{prefix}-v{generation}.json"))
                    .exists());
            }
        }
    })
}

#[test]
fn release_fragment_cache_ac_3_different_and_interrupted_identities_are_cold() {
    crate::test_process::run_test(None, || {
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
    })
}

#[test]
fn release_fragment_cache_ac_4_identical_builds_reuse_without_extraction() {
    crate::test_process::run_test(None, || {
        Fixture::new().cold_then_warm();
    })
}

#[test]
fn release_fragment_cache_ac_5_unusable_pair_cannot_authorize_map_or_strict_read() {
    crate::test_process::run_test(None, || {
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
                assert!(f.strict(&owner).is_err());
                f.cold_then_warm();
            }
            for field in ["build_identity", "payload", "owner"] {
                edit(&f.paths()[i], |v| {
                    v.as_object_mut().unwrap().remove(field);
                });
                assert!(f.strict(&owner).is_err());
                f.cold_then_warm();
            }
            for (field, value) in [
                ("payload", serde_json::json!(999)),
                ("owner", serde_json::json!("foreign")),
            ] {
                edit(&f.paths()[i], |v| {
                    v[field] = value;
                });
                assert!(f.strict(&owner).is_err());
                f.cold_then_warm();
            }
            fs::write(&f.paths()[i], b"{").unwrap();
            assert!(f.strict(&owner).is_err());
            f.cold_then_warm();
            fs::remove_file(&f.paths()[i]).unwrap();
            assert!(f.strict(&owner).is_err());
            f.cold_then_warm();
        }
        edit(&f.paths()[0], |v| {
            v["entries"].as_object_mut().unwrap().remove("src/A.cs");
        });
        assert!(f.strict(&owner).is_err());
        f.cold_then_warm();
        edit(&f.paths()[1], |v| {
            v["entries"]["src/A.cs"] = 0.into();
        });
        assert!(f.strict(&owner).is_err());
        f.cold_then_warm();
        fs::write(&f.paths()[0], [255]).unwrap();
        assert!(f.strict(&owner).is_err());
        f.cold_then_warm();
        assert!(f.strict(&owner).is_ok());
    })
}

/// Copies the pair to another generation, written `seconds` after the index of this build.
fn plant_pair(f: &Fixture, generation: u32, seconds: i64) -> [PathBuf; 2] {
    let index = fs::metadata(&f.paths()[1]).unwrap().modified().unwrap();
    let shift = std::time::Duration::from_secs(seconds.unsigned_abs());
    let time = if seconds < 0 {
        index - shift
    } else {
        index + shift
    };
    let planted = ["fragments", "fragments-index"]
        .map(|prefix| f.paths()[0].with_file_name(format!("{prefix}-v{generation}.json")));
    for (from, to) in f.paths().iter().zip(&planted) {
        fs::write(to, fs::read(from).unwrap()).unwrap();
        let file = fs::File::options().write(true).open(to).unwrap();
        file.set_modified(time).unwrap();
    }
    planted
}

/// What another release changes under a pair of this build that it leaves as it was.
#[test]
fn a_pair_is_reused_only_with_the_graph_that_was_written_with_it() {
    crate::test_process::run_test(None, || {
        type Change = fn(&Fixture);
        let changes: [(&str, Change); 6] = [
            ("graph of another release", |f| {
                edit(&graph::graph_json_path(&f.0).unwrap(), |v| {
                    v["edges"] = serde_json::json!([]);
                });
            }),
            ("equal graph and an older pair written later", |f| {
                plant_pair(f, 65, 1);
            }),
            ("equal graph and an older pair of the same time", |f| {
                plant_pair(f, 65, 0);
            }),
            ("one older file written later", |f| {
                let [_, index] = plant_pair(f, 65, 1);
                fs::remove_file(index).unwrap();
            }),
            ("index without the digest", |f| {
                edit(&f.paths()[1], |v| {
                    v.as_object_mut().unwrap().remove("graph_sha256");
                });
            }),
            ("index of another graph", |f| {
                edit(&f.paths()[1], |v| {
                    v["graph_sha256"] = "a".repeat(64).into();
                });
            }),
        ];
        let f = Fixture::new();
        f.map();
        let graph_path = graph::graph_json_path(&f.0).unwrap();
        let first = fs::read(&graph_path).unwrap();
        for (name, change) in changes {
            change(&f);
            let (report, calls) = f.map();
            assert!(report.graph_rebuilt, "{name}");
            assert_eq!(calls, 5, "{name}");
            assert_eq!(fs::read(&graph_path).unwrap(), first, "{name}");
            for old in ["fragments-v65.json", "fragments-index-v65.json"] {
                assert!(!graph_path.with_file_name(old).exists(), "{name}: {old}");
            }
            let (report, calls) = f.map();
            assert!(!report.graph_rebuilt, "{name}");
            assert_eq!(calls, 0, "{name}");
        }
    })
}

#[test]
fn a_pair_that_stays_on_disk_does_not_repeat_the_extraction() {
    crate::test_process::run_test(None, || {
        for (name, generation, seconds) in [
            ("older pair that could not be removed", 65, -1),
            ("pair of a newer release", 67, 1),
        ] {
            let f = Fixture::new();
            f.map();
            let planted = plant_pair(&f, generation, seconds);
            let files = || {
                let graph_path = graph::graph_json_path(&f.0).unwrap();
                [graph_path].into_iter().chain(f.paths()).map(|path| {
                    let identity = freshness::record::ArtifactIdentity::of(&path).unwrap();
                    (identity, fs::read(path).unwrap())
                })
            };
            let before: Vec<_> = files().collect();
            for _ in 0..2 {
                let (report, calls) = f.map();
                assert!(!report.graph_rebuilt, "{name}");
                assert_eq!(calls, 0, "{name}");
                assert!(files().eq(before.iter().cloned()), "{name}");
                assert!(planted.iter().all(|path| path.exists()), "{name}");
            }
        }
    })
}

#[test]
fn release_fragment_cache_ac_5_empty_scope_replaces_an_unusable_pair() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new();
        fs::remove_dir_all(f.0.join("src")).unwrap();
        f.map();
        fs::write(&f.paths()[1], b"{}").unwrap();
        let (cold, calls) = f.map();
        assert!(cold.graph_rebuilt);
        assert_eq!(calls, 0);
        assert!(graph::read_fragment_pair(&f.0).usable);
        assert!(!f.map().0.graph_rebuilt);
    })
}

#[test]
fn release_fragment_cache_ac_6_release_paths_and_numeric_generation_agree() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new();
        assert_eq!(graph::fragment_generation(), 66);
        assert!(f.paths()[0].ends_with("fragments-v66.json"));
        assert!(f.paths()[1].ends_with("fragments-index-v66.json"));
    })
}

#[test]
fn release_fragment_cache_ac_3_concurrent_maps_publish_one_complete_pair() {
    crate::test_process::run_test(None, || {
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
    })
}

struct RecoveryFixture {
    files: Fixture,
}

impl RecoveryFixture {
    fn new() -> Self {
        let root = crate::test_process::fresh_dir("fragment-recovery");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("src/recur.ts"),
            "export function recur(n: number): number { return n ? recur(n - 1) : 0; }\nexport function caller() { return recur(2); }\n",
        )
        .unwrap();
        let fixture = Self {
            files: Fixture(root),
        };
        assert_eq!(fixture.files.map().1, 1);
        fixture.assert_complete();
        fixture
    }

    fn assert_complete(&self) {
        let root = &self.files.0;
        let graph: serde_json::Value =
            serde_json::from_slice(&fs::read(graph::graph_json_path(root).unwrap()).unwrap())
                .unwrap();
        let mut names: Vec<_> = graph["defs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|def| {
                assert_eq!(def["file"], "src/recur.ts");
                def["name"].as_str().unwrap()
            })
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["caller", "recur"]);
        let pair = graph::read_fragment_pair(root);
        assert!(pair.usable);
        let entry = pair.cache.get("src/recur.ts").unwrap();
        assert_eq!(pair.index.get("src/recur.ts"), Some(&entry.mtime));
        assert_eq!(pair.index.len(), 1);
        let graph::AnyFragment::Ts(fragment) = &entry.fragment else {
            panic!("expected a TypeScript fragment");
        };
        assert_eq!(fragment.defs.len(), 2);
    }

    fn recover(&self, damage: impl FnOnce(&Path)) {
        let root = &self.files.0;
        let source = root.join("src/recur.ts");
        let bytes = fs::read(&source).unwrap();
        let mtime = fs::metadata(&source).unwrap().modified().unwrap();
        let [payload, index] = self.files.paths();
        let index_bytes = fs::read(&index).unwrap();
        damage(&payload);
        assert_eq!(fs::read(&index).unwrap(), index_bytes);
        assert!(!graph::read_fragment_pair(root).usable);
        fs::remove_file(graph::graph_json_path(root).unwrap()).unwrap();
        let (report, calls) = self.files.map();
        assert!(report.graph_rebuilt);
        assert_eq!(calls, 1);
        assert_eq!(fs::read(source).unwrap(), bytes);
        assert_eq!(
            fs::metadata(root.join("src/recur.ts"))
                .unwrap()
                .modified()
                .unwrap(),
            mtime
        );
        self.assert_complete();
    }
}

#[test]
fn fragment_recovery_ac_1_malformed_payload() {
    crate::test_process::run_test(None, || {
        RecoveryFixture::new().recover(|path| fs::write(path, b"{").unwrap());
    })
}

#[test]
fn fragment_recovery_ac_2_missing_payload() {
    crate::test_process::run_test(None, || {
        RecoveryFixture::new().recover(|path| fs::remove_file(path).unwrap());
    })
}

#[test]
fn fragment_recovery_ac_3_missing_entry() {
    crate::test_process::run_test(None, || {
        RecoveryFixture::new().recover(|path| {
            edit(path, |v| {
                v["entries"].as_object_mut().unwrap().remove("src/recur.ts");
            });
        });
    })
}

#[test]
fn fragment_recovery_ac_4_unusable_entry() {
    crate::test_process::run_test(None, || {
        RecoveryFixture::new().recover(|path| {
            edit(path, |v| {
                v["entries"]["src/recur.ts"]["fragment"] = 7.into()
            });
        });
    })
}

#[test]
fn fragment_recovery_ac_5_healthy_pair_stays_warm() {
    crate::test_process::run_test(None, || {
        let f = RecoveryFixture::new();
        let (report, calls) = f.files.map();
        assert_eq!(calls, 0);
        assert!(!report.graph_rebuilt);
        f.assert_complete();
    })
}

#[test]
fn fragment_recovery_ac_6_map_rejects_missing_fragment_and_retries() {
    crate::test_process::run_test(None, || {
        let f = RecoveryFixture::new();
        let root = &f.files.0;
        assert!(crate::test_process::git_command()
            .args(["init", "-q"])
            .current_dir(root)
            .output()
            .unwrap()
            .status
            .success());
        f.files.map();
        assert!(matches!(
            freshness::record::read_record(root),
            freshness::RecordState::Published(_)
        ));
        fs::write(f.files.paths()[0].clone(), b"{").unwrap();
        let paths = [
            graph::graph_json_path(root).unwrap(),
            f.files.paths()[0].clone(),
            f.files.paths()[1].clone(),
            freshness::record::digest_path(root).unwrap(),
            graph::project_units_path(root).unwrap(),
            graph::rust_crates_path(root).unwrap(),
            graph::transport_inputs_path(root).unwrap(),
            graph::ts_inputs_path(root).unwrap(),
        ];
        let before: Vec<_> = paths.iter().map(|path| fs::read(path).ok()).collect();
        let calls = AtomicUsize::new(0);
        let err = map_with_extractor(root, &[], MapOptions::default(), &|_, _| {
            calls.fetch_add(1, Ordering::Relaxed);
            None
        })
        .unwrap_err();
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("src/recur.ts"));
        assert_eq!(
            paths
                .iter()
                .map(|path| fs::read(path).ok())
                .collect::<Vec<_>>(),
            before
        );
        assert!(matches!(
            freshness::record::read_record(root),
            freshness::RecordState::InProgress(_)
        ));
        assert_eq!(f.files.map().1, 1);
        f.assert_complete();
        assert!(matches!(
            freshness::record::read_record(root),
            freshness::RecordState::Published(_)
        ));
    })
}
