use super::*;
use serde_json::Value;

fn mapped() -> fixture::Fixture {
    let fx = fixture::Fixture::empty("path-generation");
    fx.write("a/A.cs", "namespace Fixture { public class A {} }\n");
    fx.write("b/B.cs", "namespace Fixture { public class B {} }\n");
    fx.commit_all("initial");
    assert!(fx
        .run(&["init", "--no-hooks", "--no-map", "a", "b"])
        .status
        .success());
    assert!(fx.run(&["map", "a", "b"]).status.success());
    fx
}

fn rewrite(fx: &fixture::Fixture, rel: &str, change: impl FnOnce(&mut Value)) {
    let mut value: Value = serde_json::from_str(&fx.read(rel)).unwrap();
    change(&mut value);
    fx.write(rel, &serde_json::to_string(&value).unwrap());
}

#[test]
fn non_utf8_paths_ac_5_old_and_mixed_generations_rebuild_registered_scopes() {
    crate::test_process::run_test(None, || {
        for (rel, field, old) in [
            (
                ".git/scout/index/index-state.json",
                "version",
                Value::from(2),
            ),
            (
                ".git/scout/index/index-state.json",
                "owner",
                Value::from("another-worktree"),
            ),
            (
                ".git/scout/index/index-digests.json",
                "version",
                Value::from(1),
            ),
            (
                ".git/scout/index/graph/graph.json",
                "schema_version",
                Value::from(4),
            ),
            (
                ".git/scout/index/index-state.json",
                "artifacts",
                serde_json::json!({"graph": null, "manifest": null}),
            ),
            (
                ".git/scout/index/manifest.json",
                "path_encoding",
                Value::Null,
            ),
            (
                ".git/scout/index/manifest.json",
                "path_encoding",
                Value::from("future-version"),
            ),
            (
                ".git/scout/index/graph/fragments-v66.json",
                "build_identity",
                Value::from("0".repeat(64)),
            ),
            (
                ".git/scout/index/graph/fragments-index-v66.json",
                "payload",
                Value::from(0),
            ),
            (
                ".git/scout/index/graph/fragments-v66.json",
                "owner",
                Value::from("another-worktree"),
            ),
        ] {
            let fx = mapped();
            rewrite(&fx, rel, |value| {
                value[field] = old;
            });
            fx.write("b/B.cs", "namespace Fixture { public class RebuiltB {} }\n");
            let map = fx.run(&["map", "a"]);
            assert!(map.status.success(), "{rel}: {map:?}");
            let manifest: Value =
                serde_json::from_str(&fx.read(".git/scout/index/manifest.json")).unwrap();
            assert_eq!(manifest["entries"].as_object().unwrap().len(), 2);
            assert!(fx.run(&["read", "RebuiltB", "--json"]).status.success());
            let prior_b = manifest["entries"]["b/B.cs"].clone();
            assert!(fx.run(&["map", "a"]).status.success());
            let manifest: Value =
                serde_json::from_str(&fx.read(".git/scout/index/manifest.json")).unwrap();
            assert_eq!(manifest["entries"]["b/B.cs"], prior_b);
        }
    })
}

#[test]
fn non_utf8_paths_ac_5_malformed_manifest_keys_refuse_before_publication() {
    crate::test_process::run_test(None, || {
        let fx = mapped();
        rewrite(&fx, ".git/scout/index/manifest.json", |value| {
            value["entries"]["\0unix:ff00"] = serde_json::json!({"purpose":"invalid"});
        });
        let before = fs::read(fx.record_path()).unwrap();
        let out = fx.run(&["map", "a"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(fixture::stdout_of(&out).contains("invalid repository-relative path encoding"));
        assert_eq!(fs::read(fx.record_path()).unwrap(), before);
        let export = fx.run(&["export"]);
        assert_eq!(export.status.code(), Some(1));
        assert!(fixture::stderr_of(&export).contains("artifact-unreadable"));
        assert!(export.stdout.is_empty());
    })
}

#[test]
fn non_utf8_paths_ac_5_malformed_current_artifact_paths_refuse_before_writes() {
    crate::test_process::run_test(None, || {
        for artifact in ["graph", "digests", "record", "cache", "cache-index"] {
            let fx = mapped();
            let rel = match artifact {
                "graph" => ".git/scout/index/graph/graph.json".into(),
                "digests" => ".git/scout/index/index-digests.json".into(),
                "record" => ".git/scout/index/index-state.json".into(),
                "cache" => format!(
                    ".git/scout/index/graph/{}",
                    devscout_rs::layout::FRAGMENT_CACHE_FILE
                ),
                _ => format!(
                    ".git/scout/index/graph/{}",
                    devscout_rs::layout::FRAGMENT_INDEX_FILE
                ),
            };
            rewrite(&fx, &rel, |value| match artifact {
                "graph" => value["defs"][0]["file"] = "\0unix:ff00".into(),
                "record" => value["dirty_at_map"] = serde_json::json!(["\0unix:ff00"]),
                "digests" => value["files"]["\0unix:ff00"] = "digest".into(),
                _ => {
                    let entry = value["entries"]
                        .as_object_mut()
                        .unwrap()
                        .remove("a/A.cs")
                        .unwrap();
                    value["entries"]["\0unix:ff00"] = entry;
                }
            });
            let before = fs::read(fx.root.join(".git/scout/index/manifest.json")).unwrap();
            let out = fx.run(&["map", "a"]);
            assert_eq!(out.status.code(), Some(1), "{artifact}: {out:?}");
            assert!(fixture::stdout_of(&out).contains("invalid repository-relative path encoding"));
            assert_eq!(
                fs::read(fx.root.join(".git/scout/index/manifest.json")).unwrap(),
                before
            );
            let export = fx.run(&["export"]);
            assert_eq!(export.status.code(), Some(1), "{artifact}: {export:?}");
            assert!(
                fixture::stderr_of(&export).contains("artifact-unreadable"),
                "{artifact}: {export:?}"
            );
            assert!(export.stdout.is_empty());
        }
    })
}

#[test]
fn non_utf8_paths_ac_5_corrupt_registered_scopes_do_not_broaden_a_rebuild() {
    crate::test_process::run_test(None, || {
        let fx = mapped();
        rewrite(&fx, ".git/scout/index/index-state.json", |value| {
            value["version"] = 2.into()
        });
        let registry_path = fx.home.join("repos.json");
        let mut registry: Value =
            serde_json::from_slice(&fs::read(&registry_path).unwrap()).unwrap();
        registry["roots"][0]["scope"] = "not-an-array".into();
        fs::write(&registry_path, serde_json::to_vec(&registry).unwrap()).unwrap();
        fx.write("outside/Other.cs", "public class Outside {}\n");
        let before = fs::read(fx.root.join(".git/scout/index/manifest.json")).unwrap();
        let out = fx.run(&["map", "a"]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert_eq!(
            fs::read(fx.root.join(".git/scout/index/manifest.json")).unwrap(),
            before
        );
    })
}

#[test]
fn non_utf8_paths_ac_5_malformed_registry_roots_cannot_hide_scopes() {
    crate::test_process::run_test(None, || {
        for root in [
            Value::Null,
            Value::from(7),
            Value::from(""),
            Value::from("relative"),
        ] {
            let fx = mapped();
            rewrite(&fx, ".git/scout/index/index-state.json", |value| {
                value["version"] = 2.into();
            });
            let registry_path = fx.home.join("repos.json");
            let mut registry: Value =
                serde_json::from_slice(&fs::read(&registry_path).unwrap()).unwrap();
            if root.is_null() {
                registry["roots"][0].as_object_mut().unwrap().remove("root");
            } else {
                registry["roots"][0]["root"] = root;
            }
            let registry = serde_json::to_vec(&registry).unwrap();
            fs::write(&registry_path, &registry).unwrap();
            let manifest = fs::read(fx.root.join(".git/scout/index/manifest.json")).unwrap();
            let record = fs::read(fx.record_path()).unwrap();
            let out = fx.run(&["map", "a"]);
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            assert!(fixture::stdout_of(&out).contains("cannot establish registered scopes"));
            assert_eq!(
                fs::read(fx.root.join(".git/scout/index/manifest.json")).unwrap(),
                manifest
            );
            assert_eq!(fs::read(fx.record_path()).unwrap(), record);
            assert_eq!(fs::read(registry_path).unwrap(), registry);
        }
    })
}

#[test]
fn non_utf8_paths_ac_5_conflicting_prior_scopes_refuse_before_writes() {
    crate::test_process::run_test(None, || {
        let fx = mapped();
        rewrite(&fx, ".git/scout/index/index-state.json", |value| {
            value["version"] = 2.into();
        });
        let manifest_path = fx.root.join(".git/scout/index/manifest.json");
        let manifest = fs::read_to_string(&manifest_path).unwrap();
        let manifest = manifest.replacen('{', "{\"scoped_dirs\":[\"outside\"],", 1);
        fs::write(&manifest_path, &manifest).unwrap();
        let record = fs::read(fx.record_path()).unwrap();
        let out = fx.run(&["map", "a"]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(fixture::stdout_of(&out).contains("cannot establish previous indexed scopes"));
        assert_eq!(fs::read_to_string(manifest_path).unwrap(), manifest);
        assert_eq!(fs::read(fx.record_path()).unwrap(), record);
    })
}

#[test]
fn non_utf8_paths_ac_6_utf8_scope_spellings_keep_their_meaning() {
    crate::test_process::run_test(None, || {
        let fx = mapped();
        let before = fs::read(fx.home.join("repos.json")).unwrap();
        for scope in [
            "./a".to_string(),
            "a/../a".to_string(),
            fx.root.join("a").display().to_string(),
        ] {
            let out = fx.run(&["map", &scope]);
            assert!(out.status.success(), "{scope}: {out:?}");
            assert_eq!(fx.record()["scope"], serde_json::json!(["a"]));
        }
        assert_eq!(fs::read(fx.home.join("repos.json")).unwrap(), before);
    })
}

#[test]
fn non_utf8_paths_ac_5_plain_root_upgrade_drops_incompatible_entries() {
    crate::test_process::run_test(None, || {
        let fx = fixture::Fixture::empty("plain-upgrade");
        fs::remove_dir_all(fx.root.join(".git")).unwrap();
        fx.write("a/A.cs", "public class A {}\n");
        fx.write("b/B.cs", "public class B {}\n");
        assert!(fx
            .run(&["init", "--no-hooks", "--no-map", "a", "b"])
            .status
            .success());
        assert!(fx.run(&["map", "a", "b"]).status.success());
        rewrite(&fx, ".scout/manifest.json", |value| {
            value.as_object_mut().unwrap().remove("path_encoding");
            value["entries"]["old-source.cs"] = serde_json::json!({"purpose":"obsolete"});
        });
        fx.write("b/B.cs", "public class RebuiltB {}\n");
        assert!(fx.run(&["map", "a"]).status.success());
        let manifest: Value = serde_json::from_str(&fx.read(".scout/manifest.json")).unwrap();
        assert_eq!(manifest["entries"].as_object().unwrap().len(), 2);
        assert!(manifest["entries"].get("old-source.cs").is_none());
        assert!(fx.run(&["read", "RebuiltB", "--json"]).status.success());
    })
}
