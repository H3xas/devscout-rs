use super::*;
use devscout_rs::repo_path::RepoPath;
use serde_json::Value;
use std::ffi::OsString;

fn write_native(fx: &fixture::Fixture, name: &[u8], body: &str) -> String {
    let path = fx.root.join(OsString::from_vec(name.to_vec()));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).expect("the Linux filesystem must accept native filename bytes");
    RepoPath::from_bytes(name).unwrap().key()
}

fn mapped() -> (fixture::Fixture, Vec<String>) {
    let fx = fixture::Fixture::empty("native-matrix");
    let mut keys = Vec::new();
    for (i, name) in [
        b"src/\xff.cs".as_slice(),
        b"src/\xfe.cs",
        "src/�.cs".as_bytes(),
        b"src/%ff.cs",
        b"src/\\xff.cs",
        b"src/plain.cs",
    ]
    .iter()
    .enumerate()
    {
        keys.push(write_native(&fx, name, &format!("namespace Native {{ public class Shape{i} {{ public int Value() {{ return {i}; }} }} }}\n")));
    }
    keys.push(write_native(
        &fx,
        b"src/dir-\xff/leaf.ts",
        "export function nativeLeaf() { return 731; }\n",
    ));
    keys.push(write_native(
        &fx,
        b"src/dir-\xfe/leaf.rs",
        "pub fn native_rust() -> u32 { 947 }\n",
    ));
    keys.push(write_native(
        &fx,
        b"src/note-\xff.md",
        "# Native coverage\n",
    ));
    keys.push(write_native(
        &fx,
        b"src/dir-\xfe/leaf.ts",
        "export function otherLeaf() { return 401; }\n",
    ));
    keys.push(write_native(&fx, b"src/dir-\xff/caller.ts", "import { nativeLeaf } from './leaf'; export function nativeCaller() { return nativeLeaf(); }\n"));
    keys.push(write_native(
        &fx,
        b"src/rust-\xff/lib.rs",
        "mod part; pub fn native_entry() -> u32 { part::native_child() }\n",
    ));
    keys.push(write_native(
        &fx,
        b"src/rust-\xff/part.rs",
        "pub fn native_child() -> u32 { 103 }\n",
    ));
    for (i, ext) in ["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"]
        .iter()
        .enumerate()
    {
        let mut name = b"src/module-\xff.".to_vec();
        name.extend_from_slice(ext.as_bytes());
        keys.push(write_native(
            &fx,
            &name,
            &format!("export function extension{i}() {{ return {i}; }}\n"),
        ));
    }
    for (name, body) in [
        (
            b"src/view-\xff.xaml".as_slice(),
            "<Page x:Class=\"Native.NativePage\" x:Name=\"NativeControl\" />\n",
        ),
        (
            b"src/resources-\xff.resx",
            "<root><data name=\"NativeResource\"><value>text</value></data></root>\n",
        ),
        (
            b"src/resources-\xff.resw",
            "<root><data name=\"OtherResource\"><value>text</value></data></root>\n",
        ),
        (b"src/template-\xff.html", "<p>{{ title }}</p>\n"),
        (b"src/data-\xff.json", "{\"purpose\":\"native data\"}\n"),
        (
            b"src/dupe-\xff.ts",
            "export function nativeDuplicate() { return 101; }\n",
        ),
        (
            b"src/dupe-\xfe.ts",
            "export function nativeDuplicate() { return 201; }\n",
        ),
    ] {
        keys.push(write_native(&fx, name, body));
    }
    fx.commit_all("initial");
    assert!(fx.run(&["init", "--no-hooks", "--no-map"]).status.success());
    let map = fx.run(&["map", "."]);
    assert!(map.status.success(), "{map:?}");
    (fx, keys)
}

fn artifact(fx: &fixture::Fixture, rel: &str) -> Value {
    serde_json::from_str(&fx.read(rel)).unwrap()
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "native invalid-byte filenames require the Linux filesystem job"
)]
fn non_utf8_paths_ac_2_native_map_keeps_collisions_separate() {
    crate::test_process::run_test(None, || {
        let (fx, keys) = mapped();
        for round in 0..3 {
            let manifest = artifact(&fx, ".git/scout/index/manifest.json");
            let entries = manifest["entries"].as_object().unwrap();
            let digests = artifact(&fx, ".git/scout/index/index-digests.json");
            let files = digests["files"].as_object().unwrap();
            for (artifact, field) in [
                (".git/scout/index/manifest.json", "entries"),
                (".git/scout/index/index-digests.json", "files"),
            ] {
                let value: devscout_rs::manifest::Value =
                    serde_json::from_str(&fx.read(artifact)).unwrap();
                let actual: Vec<_> = value
                    .get(field)
                    .unwrap()
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(key, _)| RepoPath::from_key(key).unwrap())
                    .collect();
                let mut expected: Vec<_> = keys
                    .iter()
                    .map(|key| RepoPath::from_key(key).unwrap())
                    .collect();
                expected.sort();
                assert_eq!(actual, expected, "{artifact}");
            }
            assert_eq!(entries.len(), keys.len());
            assert_eq!(files.len(), keys.len());
            for key in &keys {
                assert!(entries.contains_key(key));
                assert!(files.contains_key(key));
            }
            assert_ne!(files[&keys[0]], files[&keys[1]]);
            if round == 1 {
                for name in [
                    devscout_rs::layout::FRAGMENT_CACHE_FILE,
                    devscout_rs::layout::FRAGMENT_INDEX_FILE,
                ] {
                    fs::remove_file(fx.root.join(".git/scout/index/graph").join(name)).unwrap();
                }
            }
            let map = fx.run(&["map", "."]);
            assert!(map.status.success(), "{map:?}");
        }
    })
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "native invalid-byte filenames require the Linux filesystem job"
)]
fn non_utf8_paths_ac_3_native_queries_open_actual_sources() {
    crate::test_process::run_test(None, || {
        let (fx, _) = mapped();
        for i in 0..6 {
            let out = fx.run(&["read", &format!("Shape{i}"), "--json"]);
            assert!(out.status.success(), "{out:?}");
            let value: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert!(value["span"]["source"]
                .as_str()
                .unwrap()
                .contains(&format!("return {i};")));
            let find = fx.run(&["find", &format!("Shape{i}")]);
            assert!(find.status.success(), "{find:?}");
            assert!(!find.stdout.contains(&0));
        }
        for name in ["nativeLeaf", "native_rust"] {
            let out = fx.run(&["read", name, "--json"]);
            assert!(out.status.success(), "{out:?}");
            assert!(
                serde_json::from_slice::<Value>(&out.stdout).unwrap()["span"]["source"]
                    .as_str()
                    .is_some()
            );
        }
        let ambiguous = fx.run(&["read", "nativeDuplicate", "--json"]);
        assert_eq!(
            serde_json::from_slice::<Value>(&ambiguous.stdout).unwrap()["outcome"],
            "ambiguous"
        );
        for pick in ["1", "all"] {
            let out = fx.run(&["read", "nativeDuplicate", "--pick", pick, "--json"]);
            assert!(out.status.success(), "{out:?}");
            assert!(!String::from_utf8(out.stdout).unwrap().contains("\\u0000"));
        }
    })
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "native invalid-byte filenames require the Linux filesystem job"
)]
fn non_utf8_paths_ac_4_native_changes_use_exact_baselines() {
    crate::test_process::run_test(None, || {
        let (fx, _) = mapped();
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "Shape0", "--json"])),
            "fresh"
        );
        write_native(
            &fx,
            b"src/\xff.cs",
            "namespace Native { public class Shape0 { public int Value() { return 102; } } }\n",
        );
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "Shape1", "--json"])),
            "stale"
        );
        assert!(fx.run(&["map", "."]).status.success());
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "Shape0", "--json"])),
            "fresh"
        );
        fs::remove_file(fx.root.join(OsString::from_vec(b"src/\xfe.cs".to_vec()))).unwrap();
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "Shape0", "--json"])),
            "stale"
        );
        assert!(fx.run(&["map", "."]).status.success());
        let transient = b"src/untracked-\xff.cs";
        write_native(
            &fx,
            transient,
            "namespace Native { public class TransientNative {} }\n",
        );
        assert!(fx.run(&["map", "."]).status.success());
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "TransientNative", "--json"])),
            "fresh"
        );
        write_native(
            &fx,
            transient,
            "namespace Native { public class TransientNative { public int Added; } }\n",
        );
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "TransientNative", "--json"])),
            "stale"
        );
        assert!(fx.run(&["map", "."]).status.success());
        fs::rename(
            fx.root.join(OsString::from_vec(transient.to_vec())),
            fx.root
                .join(OsString::from_vec(b"src/renamed-\xff.cs".to_vec())),
        )
        .unwrap();
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "TransientNative", "--json"])),
            "stale"
        );
        assert!(fx.run(&["map", "."]).status.success());
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "TransientNative", "--json"])),
            "fresh"
        );
        write_native(
            &fx,
            b"src/\xff.cs",
            "namespace Native { public class Shape0 { public int Value() { return 0; } } }\n",
        );
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "Shape0", "--json"])),
            "stale"
        );
        let manifest = fs::read(fx.root.join(".git/scout/index/manifest.json")).unwrap();
        let record = fs::read(fx.record_path()).unwrap();
        write_native(&fx, b"src/project-\xff.csproj", "<Project />\n");
        let out = fx.run(&["map", "."]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(fixture::stdout_of(&out).contains("configuration paths must be valid UTF-8"));
        assert_eq!(fs::read(fx.record_path()).unwrap(), record);
        assert_eq!(
            fs::read(fx.root.join(".git/scout/index/manifest.json")).unwrap(),
            manifest
        );
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "Shape0", "--json"])),
            "unknown"
        );
    })
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "native invalid-byte filenames require the Linux filesystem job"
)]
fn non_utf8_paths_ac_5_native_publications_are_versioned() {
    crate::test_process::run_test(None, || {
        let (fx, _) = mapped();
        assert_eq!(fx.record()["version"], 3);
        assert_eq!(
            artifact(&fx, ".git/scout/index/index-digests.json")["version"],
            2
        );
        assert_eq!(
            artifact(&fx, ".git/scout/index/graph/graph.json")["schema_version"],
            5
        );
        assert_eq!(
            artifact(&fx, ".git/scout/index/manifest.json")["path_encoding"],
            "unix-hex-v1"
        );
        let context = crate::test_process::TestScope::current();
        std::thread::scope(|scope| {
            let first = scope.spawn(|| context.attach(|| fx.run(&["map", "."])));
            let second = scope.spawn(|| context.attach(|| fx.run(&["map", "."])));
            assert!(first.join().unwrap().status.success());
            assert!(second.join().unwrap().status.success());
        });
        fs::remove_file(fx.graph_path()).unwrap();
        fs::create_dir(fx.graph_path()).unwrap();
        fs::write(fx.graph_path().join("occupied"), "keep").unwrap();
        assert!(!fx.run(&["map", "."]).status.success());
        assert_eq!(fx.record()["state"], "in-progress");
        fs::remove_dir_all(fx.graph_path()).unwrap();
        assert!(fx.run(&["map", "."]).status.success());
        assert_eq!(
            fixture::state_of(&fx.run(&["read", "Shape0", "--json"])),
            "fresh"
        );
    })
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "native invalid-byte filenames require the Linux filesystem job"
)]
fn non_utf8_paths_ac_7_native_export_refuses_before_writes() {
    crate::test_process::run_test(None, || {
        let (fx, _) = mapped();
        let out = fx.run(&["export"]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("unsupported-path-encoding"));
        fx.write("kept.ndjson", "sentinel");
        let out = fx.run(&["export", "--out", "kept.ndjson"]);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(fx.read("kept.ndjson"), "sentinel");
        let out = fx.run(&["export", "--out", "absent.ndjson"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(!fx.root.join("absent.ndjson").exists());
        let control = fixture::Fixture::empty("native-export-coverage");
        control.write("A.cs", "public class Ordinary {}\n");
        control.write(".gitignore", "ignored-*\n");
        control.commit_all("initial");
        assert!(control
            .run(&["init", "--no-hooks", "--no-map"])
            .status
            .success());
        write_native(
            &control,
            b"notes-\xff.md",
            "# Native manifest-only source\n",
        );
        assert!(control.run(&["map", "."]).status.success());
        let out = control.run(&["export"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(fixture::stderr_of(&out).contains("unsupported-path-encoding"));
        assert!(out.stdout.is_empty());
        fs::remove_file(
            control
                .root
                .join(OsString::from_vec(b"notes-\xff.md".to_vec())),
        )
        .unwrap();
        write_native(&control, b"ignored-\xff.bin", "ignored bytes");
        assert!(control.run(&["map", "."]).status.success());
        let out = control.run(&["export"]);
        assert!(out.status.success(), "{out:?}");
        assert!(!out.stdout.is_empty());
    })
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "native invalid-byte filenames require the Linux filesystem job"
)]
fn non_utf8_paths_ac_8_native_answers_render_bytes_explicitly() {
    crate::test_process::run_test(None, || {
        let (fx, keys) = mapped();
        let out = fx.run(&["read", "Shape0", "--json"]);
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(value["schema_version"], 2);
        assert_eq!(
            value["span"]["file"],
            serde_json::json!({"encoding":"unix-bytes", "hex": RepoPath::from_key(&keys[0]).unwrap().hex()})
        );
        assert!(!String::from_utf8(out.stdout)
            .unwrap()
            .contains("\\u0000unix:"));
        let out = fx.run(&["read", "Shape0"]);
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains("unix-bytes"));
        assert!(!text.contains('�'));
        assert!(!text.contains('\0'));
        for verb in ["read", "refs", "impact", "tests"] {
            for style in ["--json", "--compact"] {
                let out = fx.run(&[verb, "nativeLeaf", style]);
                assert!(matches!(out.status.code(), Some(0 | 3)), "{out:?}");
                let text = String::from_utf8(out.stdout).unwrap();
                assert!(!text.contains('\0'), "{verb} {style}: {text:?}");
                assert!(!text.contains("\\u0000"), "{verb} {style}: {text}");
                assert!(!text.contains('�'), "{verb} {style}: {text}");
            }
        }
    })
}
