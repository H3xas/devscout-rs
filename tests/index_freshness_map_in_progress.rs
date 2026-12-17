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

const SHARED_MANIFEST: &str = ".git/scout/manifest.json";
const LOCAL_MANIFEST: &str = ".scout/manifest.json";
const CURATED: &str = "Manually maintained interface overview";
const SETTINGS: &[(&str, &str, &str)] = &[
    (
        "src/appsettings.json",
        r#"{"endpoint":"https://sample-user-finch@example.invalid/"}"#,
        "sample-user-finch",
    ),
    (
        "src/appsettings.Dev.json",
        r#"{"endpoint":"https://example.invalid/?p=sample-query-tern"}"#,
        "sample-query-tern",
    ),
    (
        "src/appsettings.Local.json",
        r#"{"endpoint":"https://example.invalid/#sample-fragment-lark"}"#,
        "sample-fragment-lark",
    ),
    (
        "src/appsettings.Test.json",
        r#"{"endpoint":"${sample-runtime-wren}"}"#,
        "sample-runtime-wren",
    ),
    (
        "src/appsettings.Broken.json",
        r#"{"endpoint":"https://[sample-address-swift"}"#,
        "sample-address-swift",
    ),
    (
        "other/appsettings.Extra.json",
        r#"{"password":"sample-field-robin"}"#,
        "sample-field-robin",
    ),
];

fn settings_fixture(label: &str) -> Fixture {
    let fx = Fixture::empty(label);
    for &(path, body) in BASELINE {
        fx.write(path, body);
    }
    for &(path, contents, _) in SETTINGS {
        fx.write(path, contents);
    }
    fx.write("src/appsettings.Invalid.json", "{incomplete");
    for name in [
        "case/launchSettings.json",
        "appsettings..json",
        "other.json",
    ] {
        fx.write(&format!("src/{name}"), r#"{"kind":"ordinary"}"#);
    }
    fx.write(
        "src/appsettings.json.backup.md",
        "Ordinary backup documentation",
    );
    fx.commit_all("initial sources");
    fx
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn run_map(fx: &Fixture, scope: &str) -> Output {
    let output = fx.run(&["map", scope]);
    assert!(output.status.success(), "{output:?}");
    output
}

fn assert_settings_rows(manifest: &serde_json::Value, include_other: bool) {
    for &(path, _, _) in SETTINGS {
        if include_other || path.starts_with("src/") {
            assert_eq!(
                manifest["entries"][path]["purpose"], "Application settings",
                "{path}"
            );
            assert_eq!(manifest["entries"][path]["source"], "heuristic", "{path}");
        }
    }
    for entry in manifest["entries"].as_object().unwrap().values() {
        let purpose = entry["purpose"].as_str().unwrap();
        for &(_, _, canary) in SETTINGS {
            assert!(!purpose.contains(canary));
        }
    }
    assert_eq!(manifest["path_encoding"], "unix-hex-v1");
}

fn contaminate_manifests(fx: &Fixture) -> (serde_json::Value, serde_json::Value) {
    use serde_json::json;

    let mut shared = read_json(&fx.root.join(SHARED_MANIFEST));
    for &(path, contents, _) in SETTINGS {
        shared["entries"][path]["purpose"] = json!(contents);
        shared["entries"][path]["source"] = json!("agent");
        shared["entries"][path]["metadata"] = json!("retained");
    }
    shared["entries"]["src/IWidget.cs"]["purpose"] = json!(CURATED);
    shared["entries"]["src/IWidget.cs"]["source"] = json!("agent");
    let mut local = shared.clone();
    local["entries"]["src/IWidget.cs"]["purpose"] = json!("Local interface overview");
    local["entries"]["local/appsettings.json"] = json!({
        "purpose": SETTINGS[0].1,
        "mtime": 7,
        "source": "agent",
        "annotation": "keep local metadata"
    });
    local["local_metadata"] = json!(["keep", "order"]);

    fx.write(SHARED_MANIFEST, &shared.to_string());
    fx.write(LOCAL_MANIFEST, &local.to_string());
    let mut record = fx.record();
    record["artifacts"]["manifest"] = json!(devscout_rs::freshness::record::ArtifactIdentity::of(
        &fx.root.join(SHARED_MANIFEST)
    ));
    fs::write(fx.record_path(), record.to_string()).unwrap();
    (shared, local)
}

fn assert_remap(fx: &Fixture, before: &serde_json::Value, warm: bool) {
    let shared = read_json(&fx.root.join(SHARED_MANIFEST));
    let local = read_json(&fx.root.join(LOCAL_MANIFEST));
    assert_settings_rows(&shared, true);
    assert_settings_rows(&local, true);
    assert_eq!(
        shared["entries"]["src/IWidget.cs"],
        before["entries"]["src/IWidget.cs"]
    );
    assert_eq!(
        shared["entries"]["local/appsettings.json"],
        serde_json::Value::Null
    );
    assert_eq!(
        local["entries"]["src/IWidget.cs"]["purpose"],
        "Local interface overview"
    );
    assert_eq!(
        local["local_metadata"],
        serde_json::json!(["keep", "order"])
    );
    assert_eq!(
        local["entries"]["local/appsettings.json"],
        serde_json::json!({
            "purpose": "Application settings",
            "source": "heuristic",
            "mtime": 7,
            "annotation": "keep local metadata"
        })
    );
    for &(path, _, _) in SETTINGS {
        assert_eq!(
            shared["entries"][path]["mtime"],
            before["entries"][path]["mtime"]
        );
        if warm {
            assert_eq!(shared["entries"][path]["metadata"], "retained", "{path}");
        }
    }
}

#[test]
fn settings_manifest_ac_1_fresh_purpose() {
    crate::test_process::run_test(None, || {
        for scope in [".", "src"] {
            let fx = settings_fixture("settings-fresh");
            run_map(&fx, scope);
            let manifest = read_json(&fx.root.join(SHARED_MANIFEST));
            assert_settings_rows(&manifest, scope == ".");
            assert_eq!(
                manifest["entries"]["src/appsettings.Invalid.json"]["purpose"],
                "Application settings"
            );
            for file in [
                "case/launchSettings.json",
                "appsettings..json",
                "other.json",
                "appsettings.json.backup.md",
            ] {
                let entry = &manifest["entries"][format!("src/{file}")];
                assert!(entry["purpose"].is_string(), "{file}");
                assert_ne!(entry["purpose"], "Application settings");
            }
            let digests = devscout_rs::freshness::record::read_digests(&fx.root).unwrap();
            assert_eq!(
                digests.files.get("src/appsettings.json").unwrap(),
                &devscout_rs::freshness::record::sha256_hex(SETTINGS[0].1.as_bytes())
            );
            assert_eq!(
                manifest["entries"]["other/appsettings.Extra.json"].is_object(),
                scope == "."
            );
        }
    })
}

#[test]
fn settings_manifest_ac_2_remap_retained_purposes() {
    crate::test_process::run_test(None, || {
        for (scope, warm) in [(".", true), ("src", true), ("src", false)] {
            let fx = settings_fixture("settings-remap");
            run_map(&fx, ".");
            let (before, _) = contaminate_manifests(&fx);
            if !warm {
                fx.write(".git/scout/graph/graph.json", "{}");
            }
            let remap = run_map(&fx, scope);
            assert_remap(&fx, &before, warm);
            assert!(stdout_of(&remap).contains("preserved 1 agent purposes"));
            if warm {
                assert_eq!(fx.record()["scope"], serde_json::json!([scope]));
            }
        }
    })
}

fn assert_settings_find(fx: &Fixture, query: &str) {
    let result = fx.run(&["find", query]);
    assert!(result.status.success(), "{result:?}");
    let rows = stdout_of(&result);
    assert!(
        rows.lines()
            .any(|row| row.ends_with(": Application settings")),
        "{rows}"
    );
    for &(_, _, canary) in SETTINGS {
        assert!(!rows.contains(canary));
        let miss = fx.run(&["find", canary]);
        assert_eq!(miss.status.code(), Some(3), "{miss:?}");
        let rendered = stdout_of(&miss);
        assert_eq!(rendered.lines().count(), 1, "{rendered}");
        assert!(
            rendered.starts_with(&format!("no matches for \"{canary}\"")),
            "{rendered}"
        );
    }
    let hits = devscout_rs::manifest::find_in_manifest(&fx.root, query).unwrap();
    let hit = hits.iter().find(|hit| hit.path == query).unwrap();
    assert_eq!(hit.purpose.as_deref(), Some("Application settings"));
    assert_eq!(hit.source, "heuristic");
}

#[test]
fn settings_manifest_ac_3_find_purpose() {
    crate::test_process::run_test(None, || {
        for legacy_only in [false, true] {
            let fx = settings_fixture("settings-find");
            run_map(&fx, ".");
            let (shared, local) = contaminate_manifests(&fx);
            if legacy_only {
                fx.remove(SHARED_MANIFEST);
            }
            assert_settings_find(&fx, "src/appsettings.json");
            if legacy_only {
                assert!(!fx.root.join(SHARED_MANIFEST).exists());
            } else {
                assert_eq!(read_json(&fx.root.join(SHARED_MANIFEST)), shared);
            }
            assert_eq!(read_json(&fx.root.join(LOCAL_MANIFEST)), local);
            for scope in [".", "src"] {
                run_map(&fx, scope);
                assert_settings_find(&fx, "src/appsettings.json");
            }
        }
    })
}

#[test]
fn settings_manifest_ac_8_mixed_case_purposes() {
    use serde_json::json;

    const CURATED_SETTINGS: &str = "src/case/AppSettings.json";
    const REUSED_SETTINGS: &str = "src/appsettings.Production.JSON";
    const CARRIED_SETTINGS: &str = "other/AppSettings.Carry.JsOn";
    const LEGACY_SETTINGS: &str = "local/AppSettings.Legacy.JSON";
    let settings = [
        (CURATED_SETTINGS, SETTINGS[0].1),
        (REUSED_SETTINGS, SETTINGS[1].1),
        (CARRIED_SETTINGS, SETTINGS[2].1),
    ];
    let controls = ["src/appsettings..JSON", "src/AppSettings.json.bak"];
    crate::test_process::run_test(None, || {
        for scope in [".", "src"] {
            let fx = settings_fixture("settings-mixed-case");
            for (path, bytes) in settings {
                fx.write(path, bytes);
            }
            for path in controls {
                fx.write(path, r#"{"kind":"ordinary"}"#);
            }
            fx.commit_all("mixed-case settings");

            run_map(&fx, scope);
            let fresh = read_json(&fx.root.join(SHARED_MANIFEST));
            let digests = devscout_rs::freshness::record::read_digests(&fx.root).unwrap();
            for (path, contents) in settings {
                if scope == "." || path.starts_with("src/") {
                    assert_eq!(
                        fresh["entries"][path]["purpose"], "Application settings",
                        "{path}"
                    );
                    assert_eq!(fresh["entries"][path]["source"], "heuristic", "{path}");
                    assert_eq!(
                        digests.files.get(path),
                        Some(&devscout_rs::freshness::record::sha256_hex(
                            contents.as_bytes()
                        )),
                        "{path}"
                    );
                } else {
                    assert!(fresh["entries"][path].is_null(), "{path}");
                }
            }
            for path in controls {
                assert!(fresh["entries"][path].is_null(), "{path}");
            }

            run_map(&fx, ".");
            let (mut shared, mut local) = contaminate_manifests(&fx);
            for (path, contents) in settings {
                shared["entries"][path]["purpose"] = json!(contents);
                shared["entries"][path]["source"] = json!(if path == CURATED_SETTINGS {
                    "agent"
                } else {
                    "heuristic"
                });
                shared["entries"][path]["metadata"] = json!("retained");
                local["entries"][path] = shared["entries"][path].clone();
            }
            local["entries"][LEGACY_SETTINGS] = json!({
                "purpose": SETTINGS[3].1,
                "source": "agent",
                "mtime": 7,
                "metadata": "legacy only"
            });
            for path in controls {
                local["entries"][path] = json!({
                    "purpose": "Ordinary file",
                    "source": "agent",
                    "mtime": 9
                });
            }
            fx.write(SHARED_MANIFEST, &shared.to_string());
            fx.write(LOCAL_MANIFEST, &local.to_string());
            for (path, _) in settings {
                assert_settings_find(&fx, path);
            }

            fx.remove(SHARED_MANIFEST);
            for (path, _) in settings {
                assert_settings_find(&fx, path);
            }
            assert_settings_find(&fx, LEGACY_SETTINGS);
            assert!(!fx.root.join(SHARED_MANIFEST).exists());
            assert_eq!(read_json(&fx.root.join(LOCAL_MANIFEST)), local);

            fx.write(SHARED_MANIFEST, &shared.to_string());
            let mut record = fx.record();
            record["artifacts"]["manifest"] =
                json!(devscout_rs::freshness::record::ArtifactIdentity::of(
                    &fx.root.join(SHARED_MANIFEST)
                ));
            fs::write(fx.record_path(), record.to_string()).unwrap();
            let remap = run_map(&fx, scope);
            assert!(stdout_of(&remap).contains("preserved 1 agent purposes"));
            assert_remap(&fx, &shared, true);

            let updated = read_json(&fx.root.join(SHARED_MANIFEST));
            let updated_local = read_json(&fx.root.join(LOCAL_MANIFEST));
            let digests = devscout_rs::freshness::record::read_digests(&fx.root).unwrap();
            for (path, contents) in settings {
                for (before, after) in [(&shared, &updated), (&local, &updated_local)] {
                    let mut expected = before["entries"][path].clone();
                    expected["purpose"] = json!("Application settings");
                    expected["source"] = json!("heuristic");
                    assert_eq!(after["entries"][path], expected, "{path}");
                }
                if scope == "." || path.starts_with("src/") {
                    assert_eq!(
                        digests.files.get(path),
                        Some(&devscout_rs::freshness::record::sha256_hex(
                            contents.as_bytes()
                        )),
                        "{path}"
                    );
                }
                assert_settings_find(&fx, path);
            }
            let mut expected = local["entries"][LEGACY_SETTINGS].clone();
            expected["purpose"] = json!("Application settings");
            expected["source"] = json!("heuristic");
            assert_eq!(updated_local["entries"][LEGACY_SETTINGS], expected);
            assert!(updated["entries"][LEGACY_SETTINGS].is_null());
            for path in controls {
                assert_eq!(updated_local["entries"][path], local["entries"][path]);
            }
            assert_eq!(state_of(&refs_json(&fx)), "fresh");
            fx.write(REUSED_SETTINGS, r#"{"marker":"fictional-change"}"#);
            assert_eq!(state_of(&refs_json(&fx)), "stale");
        }
    })
}

#[test]
fn settings_manifest_ac_4_unsafe_legacy_refusal() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    crate::test_process::run_test(None, || {
        for fault in [
            "malformed",
            "encoding",
            "native key",
            "dangling",
            "escaping",
            "unreadable",
            "directory",
        ] {
            let fx = settings_fixture("settings-refusal");
            run_map(&fx, ".");
            let (_, local) = contaminate_manifests(&fx);
            let path = fx.root.join(LOCAL_MANIFEST);
            let marker = SETTINGS[0].2;
            match fault {
                "malformed" => fx.write(LOCAL_MANIFEST, &format!("{{{marker}")),
                "encoding" => {
                    let mut old = local;
                    old["path_encoding"] = serde_json::json!(marker);
                    fx.write(LOCAL_MANIFEST, &old.to_string());
                }
                "native key" => {
                    let mut invalid = local;
                    invalid["entries"][format!("\0{marker}")] = serde_json::json!({});
                    fx.write(LOCAL_MANIFEST, &invalid.to_string());
                }
                "dangling" => {
                    fx.remove(LOCAL_MANIFEST);
                    symlink(fx.root.join("missing.json"), &path).unwrap();
                }
                "escaping" => {
                    fx.write("unrelated.json", &local.to_string());
                    fx.remove(LOCAL_MANIFEST);
                    symlink(fx.root.join("unrelated.json"), &path).unwrap();
                }
                "unreadable" => {
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
                    assert!(fs::read(&path).is_err());
                }
                "directory" => {
                    fx.remove(LOCAL_MANIFEST);
                    fs::create_dir(&path).unwrap();
                }
                _ => unreachable!(),
            }
            if fault == "dangling" {
                fs::remove_file(fx.record_path()).unwrap();
            }
            let shared_artifacts = fx.root.join(".git/scout");
            let before = file_bytes(&shared_artifacts);
            let legacy_bytes = fs::read(&path).ok();
            let legacy_link = fs::read_link(&path).ok();
            fx.write(".scout/refresh-needed", "pending");
            let out = fx.run(&["map", "."]);
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            let diagnostic = format!("{}{}", stdout_of(&out), stderr_of(&out));
            assert!(diagnostic.contains(LOCAL_MANIFEST), "{diagnostic}");
            assert!(
                diagnostic
                    .to_ascii_lowercase()
                    .contains("both copies may retain settings"),
                "{diagnostic}"
            );
            assert!(
                diagnostic.contains("repair or safely remove"),
                "{diagnostic}"
            );
            assert!(!diagnostic.contains(CURATED));
            assert!(!diagnostic.contains("Local interface overview"));
            for &(_, _, canary) in SETTINGS {
                assert!(!diagnostic.contains(canary));
            }
            assert_eq!(file_bytes(&shared_artifacts), before);
            assert_eq!(fs::read(&path).ok(), legacy_bytes);
            assert_eq!(fs::read_link(&path).ok(), legacy_link);
            assert_eq!(fx.read(".scout/refresh-needed"), "pending");
        }
    })
}

fn file_bytes(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
        if entry.file_type().unwrap().is_dir() {
            files.extend(file_bytes(&entry.path()));
        } else {
            files.insert(entry.path(), fs::read(entry.path()).unwrap());
        }
    }
    files
}

#[test]
fn settings_manifest_ac_5_recovery() {
    use std::os::unix::fs::PermissionsExt;

    crate::test_process::run_test(None, || {
        for fault in [
            "second manifest",
            "before manifests",
            "after manifests",
            "digests",
            "refresh flag",
        ] {
            let fx = settings_fixture("settings-retry");
            run_map(&fx, ".");
            let (before, local) = contaminate_manifests(&fx);
            let generation = fx.record()["generation"].clone();
            let scope = if fault == "before manifests" {
                "."
            } else {
                "src"
            };
            let call = if matches!(fault, "after manifests" | "digests" | "refresh flag") {
                2
            } else {
                1
            };
            let mut mapper = PausedMap::at_call(&fx, scope, "status", call, AfterRelease::RunGit);
            assert!(map_lock_is_held(&fx));
            assert_index_changed(&refs_json(&fx));
            assert_eq!(fx.run(&["export"]).status.code(), Some(1));
            let out = fx.run(&[
                "export",
                "--out",
                fx.root.join("facts.ndjson").to_str().unwrap(),
            ]);
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            match fault {
                "second manifest" => {
                    let parent = fx.root.join(".scout");
                    fs::set_permissions(&parent, fs::Permissions::from_mode(0o500)).unwrap();
                    mapper.release();
                    let status = mapper.wait();
                    fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
                    assert_eq!(status.code(), Some(1), "{}", mapper.stderr());
                    assert!(
                        mapper.stdout().contains("incomplete"),
                        "{}",
                        mapper.stdout()
                    );
                    assert_eq!(read_json(&fx.root.join(LOCAL_MANIFEST)), local);
                }
                "before manifests" => {
                    mapper.kill_and_abandon();
                    assert_eq!(read_json(&fx.root.join(SHARED_MANIFEST)), before);
                }
                "after manifests" => {
                    assert_settings_rows(&read_json(&fx.root.join(LOCAL_MANIFEST)), true);
                    mapper.kill_and_abandon();
                }
                "digests" => {
                    fs::remove_file(fx.digests_path()).unwrap();
                    fs::create_dir(fx.digests_path()).unwrap();
                    mapper.release();
                    assert_eq!(mapper.wait().code(), Some(1), "{}", mapper.stderr());
                    fs::remove_dir(fx.digests_path()).unwrap();
                }
                "refresh flag" => {
                    let flag = fx.root.join(".scout/refresh-needed");
                    fs::create_dir(&flag).unwrap();
                    mapper.release();
                    assert_eq!(mapper.wait().code(), Some(1), "{}", mapper.stdout());
                    fs::remove_dir(flag).unwrap();
                }
                _ => unreachable!(),
            }
            if fault != "before manifests" {
                assert_settings_rows(&read_json(&fx.root.join(SHARED_MANIFEST)), true);
            }
            assert_eq!(fx.record()["state"], "in-progress");
            assert_index_changed(&refs_json(&fx));
            fx.write(
                "src/NewWidget.cs",
                "namespace App.Widgets { public class NewWidget {} }",
            );
            fx.write(".git/scout/graph/graph.json", "{}");
            run_map(&fx, scope);
            assert_remap(&fx, &before, false);
            let record = fx.record();
            assert_eq!(record["state"], "published");
            assert_ne!(record["generation"], generation);
            assert_eq!(
                read_json(&fx.digests_path())["generation"],
                record["generation"]
            );
            for (artifact, path) in [
                ("manifest", fx.root.join(SHARED_MANIFEST)),
                ("graph", fx.graph_path()),
            ] {
                assert_eq!(
                    record["artifacts"][artifact],
                    serde_json::json!(devscout_rs::freshness::record::ArtifactIdentity::of(&path))
                );
            }
            assert_eq!(state_of(&refs_json(&fx)), "fresh");
            let found = fx.run(&["read", "NewWidget"]);
            assert!(found.status.success(), "{found:?}");
            assert!(stdout_of(&found).contains("NewWidget"));
            let facts = fx.base.join("facts.ndjson");
            let export = fx.run(&["export", "--out", facts.to_str().unwrap()]);
            assert!(export.status.success(), "{export:?}");
            assert!(fs::read_to_string(facts).unwrap().contains("NewWidget"));
        }
    })
}

#[test]
fn settings_manifest_ac_5_marker_ownership_and_competing_writer() {
    use std::fs::File;
    use std::time::{Duration, Instant};

    crate::test_process::run_test(None, || {
        let fx = settings_fixture("settings-owner");
        run_map(&fx, ".");
        let (before, _) = contaminate_manifests(&fx);
        for _ in 0..2 {
            let mut first = PausedMap::start(&fx, "status", AfterRelease::RunGit);
            assert_eq!(fx.record()["retains_manifest"], true);
            first.kill_and_abandon();
        }

        let mut first = PausedMap::start(&fx, "status", AfterRelease::RunGit);
        let stderr = fx.base.join("competing.stderr");
        let mut next = fx
            .devscout_in(&fx.root)
            .args(["map", "src"])
            .stdout(Stdio::null())
            .stderr(File::create(&stderr).unwrap())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while !fs::read_to_string(&stderr)
            .unwrap()
            .contains("waiting for another map")
        {
            assert!(next.try_wait().unwrap().is_none());
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_index_changed(&refs_json(&fx));
        first.kill_and_abandon();
        assert!(
            next.wait().unwrap().success(),
            "{}",
            fs::read_to_string(&stderr).unwrap()
        );
        assert_remap(&fx, &before, false);

        contaminate_manifests(&fx);
        let sibling = fx.add_worktree("sibling");
        let mut owner = PausedMap::start(&fx, "status", AfterRelease::RunGit);
        assert_eq!(fx.record()["retains_manifest"], true);
        owner.kill_and_abandon();
        let sibling_map = fx.run_in(&sibling, &["map", "."]);
        assert!(sibling_map.status.success(), "{sibling_map:?}");
        let shared = read_json(&fx.root.join(SHARED_MANIFEST));
        assert_settings_rows(&shared, true);
        assert_ne!(shared["entries"]["src/IWidget.cs"]["purpose"], CURATED);
    })
}

#[test]
fn settings_manifest_ac_6_destination_identity() {
    use std::os::unix::fs::symlink;

    crate::test_process::run_test(None, || {
        let fx = settings_fixture("settings-alias");
        run_map(&fx, ".");
        assert!(!fx.root.join(LOCAL_MANIFEST).exists());
        contaminate_manifests(&fx);
        fx.remove(LOCAL_MANIFEST);
        symlink(fx.root.join(SHARED_MANIFEST), fx.root.join(LOCAL_MANIFEST)).unwrap();
        run_map(&fx, ".");
        assert!(fs::symlink_metadata(fx.root.join(LOCAL_MANIFEST))
            .unwrap()
            .is_symlink());
        assert_eq!(fx.read(LOCAL_MANIFEST), fx.read(SHARED_MANIFEST));
        assert_settings_rows(&read_json(&fx.root.join(LOCAL_MANIFEST)), true);

        fx.remove(LOCAL_MANIFEST);
        contaminate_manifests(&fx);
        fs::remove_file(fx.root.join(LOCAL_MANIFEST)).unwrap();
        fs::hard_link(fx.root.join(SHARED_MANIFEST), fx.root.join(LOCAL_MANIFEST)).unwrap();
        run_map(&fx, ".");
        assert_settings_rows(&read_json(&fx.root.join(SHARED_MANIFEST)), true);
        assert_settings_rows(&read_json(&fx.root.join(LOCAL_MANIFEST)), true);

        let plain = fx.base.join("plain");
        fs::create_dir_all(plain.join(".scout")).unwrap();
        fs::write(plain.join("appsettings.json"), SETTINGS[0].1).unwrap();
        let out = fx.run_in(&plain, &["map", "."]);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            read_json(&plain.join(LOCAL_MANIFEST))["entries"]["appsettings.json"]["purpose"],
            "Application settings"
        );
    })
}
