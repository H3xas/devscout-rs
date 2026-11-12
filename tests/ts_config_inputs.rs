//! TypeScript resolution inputs: a `tsconfig.json`, an `extends` target, a
//! `package.json` or a `pnpm-workspace.yaml` that changes alone makes a query
//! read `stale`, and the next `map` re-resolves to what a cold map resolves.
//!
//! Every test drives the compiled binary in a throwaway Git repository with its
//! own `HOME`, `SCOUT_REGISTRY` and `SCOUT_CONTENT_DB` (see the shared fixture).

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use std::fs;

use serde_json::{json, Value};

use devscout_rs::layout;
use fixture::{freshness_of, state_of, stdout_of, Fixture};

const ALIAS_A: &str = r#"{"compilerOptions":{"baseUrl":".","paths":{"@lib/*":["src/a/*"]}}}"#;
const ALIAS_B: &str = r#"{"compilerOptions":{"baseUrl":".","paths":{"@lib/*":["src/b/*"]}}}"#;

// An `extends` target's own `baseUrl` is relative to the target's directory.
const BASE_A: &str = r#"{"compilerOptions":{"baseUrl":"..","paths":{"@lib/*":["src/a/*"]}}}"#;
const BASE_B: &str = r#"{"compilerOptions":{"baseUrl":"..","paths":{"@lib/*":["src/b/*"]}}}"#;
const SCOPED_A: &str =
    r#"{"compilerOptions":{"baseUrl":"..","paths":{"@lib/*":["apps/web/a/*"]}}}"#;
const SCOPED_B: &str =
    r#"{"compilerOptions":{"baseUrl":"..","paths":{"@lib/*":["apps/web/b/*"]}}}"#;

const ALIAS_TREE: &[(&str, &str)] = &[
    ("tsconfig.json", ALIAS_A),
    (
        "src/main.ts",
        "import { thing } from \"@lib/thing\";\n\nexport function main() {\n  return thing();\n}\n",
    ),
    (
        "src/a/thing.ts",
        "export function thing() {\n  return 1;\n}\n",
    ),
    (
        "src/b/thing.ts",
        "export function thing() {\n  return 2;\n}\n",
    ),
];

fn graph(fx: &Fixture) -> Value {
    serde_json::from_str(&fx.read_abs(&fx.graph_path())).expect("graph is JSON")
}

// What a cold map must agree with: the edges, the unresolved imports and the
// TypeScript statistics, which carry the refused configuration files.
fn ts_view(fx: &Fixture) -> Value {
    let graph = graph(fx);
    json!({
        "edges": graph["edges"],
        "unresolved_imports": graph.get("unresolved_imports"),
        "ts": graph["stats"].get("ts"),
    })
}

fn import_targets(view: &Value, from: &str) -> Vec<String> {
    view["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "import" && e["from_file"] == from)
        .filter_map(|e| e["to_file"].as_str().map(str::to_string))
        .collect()
}

fn unresolved_reasons(view: &Value, from: &str) -> Vec<String> {
    view["unresolved_imports"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter(|r| r["from_file"] == from)
                .filter_map(|r| r["reason"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

// `scope` holds the directories one `map` names, separated by spaces.
fn map(fx: &Fixture, scope: &str) -> String {
    let mut args = vec!["map"];
    args.extend(scope.split(' '));
    let out = fx.run(&args);
    assert!(out.status.success(), "map {scope} failed: {out:?}");
    format!(
        "{}{}",
        stdout_of(&out),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn query(fx: &Fixture) -> std::process::Output {
    fx.run(&["refs", "main", "--json"])
}

fn mapped_at(prefix: &str, files: &[(&str, &str)], scope: &str) -> Fixture {
    let fx = Fixture::empty(prefix);
    for (rel, body) in files {
        fx.write(rel, body);
    }
    fx.commit_all("init");
    let init = fx.run(&["init", "--no-hooks", "--no-map"]);
    assert!(init.status.success(), "init failed: {init:?}");
    map(&fx, scope);
    fx
}

// Commits the tree as it stands and maps it, so the next step starts clean.
fn settle(fx: &Fixture, scope: &str, message: &str) {
    fx.commit_all(message);
    map(fx, scope);
}

// A cold map of the same tree: no record, no graph and no fragment cache.
fn cold_view(fx: &Fixture, scope: &str) -> Value {
    fs::remove_dir_all(fx.root.join(".git").join("scout").join("index")).expect("remove the index");
    let report = map(fx, scope);
    assert!(report.contains("graph rebuilt"), "{report}");
    ts_view(fx)
}

/// One uncommitted change to a resolution input, checked end to end.
///
/// Before the re-map a query reads `stale` with only the changed file counted.
/// The re-map rebuilds, its view differs from the one before the change, a
/// query then reads `fresh`, and a cold map of the same tree agrees with it.
fn change_step(fx: &Fixture, scope: &str, what: &str, change: impl FnOnce(&Fixture)) -> Value {
    let before = ts_view(fx);
    change(fx);
    let out = query(fx);
    assert_eq!(state_of(&out), "stale", "{what}: {out:?}");
    assert_eq!(
        freshness_of(&out)["changedFiles"].as_u64(),
        Some(1),
        "{what}: only the changed input is counted: {out:?}"
    );
    let report = map(fx, scope);
    assert!(report.contains("graph rebuilt"), "{what}: {report}");
    let warm = ts_view(fx);
    assert_ne!(warm, before, "{what}: the change moves resolution");
    let out = query(fx);
    assert_eq!(state_of(&out), "fresh", "{what}: {out:?}");
    assert_eq!(cold_view(fx, scope), warm, "{what}: a cold map agrees");
    warm
}

#[test]
fn ts_config_inputs_ac_1_a_committed_tsconfig_edit_re_resolves_at_the_next_map() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("ac1", ALIAS_TREE);
        assert_eq!(
            import_targets(&ts_view(&fx), "src/main.ts"),
            ["src/a/thing.ts"]
        );
        fx.write("tsconfig.json", ALIAS_B);
        fx.commit_all("move the alias");
        assert_eq!(state_of(&query(&fx)), "stale");

        let report = map(&fx, ".");
        assert!(report.contains("graph rebuilt"), "{report}");
        let warm = ts_view(&fx);
        assert_eq!(import_targets(&warm, "src/main.ts"), ["src/b/thing.ts"]);
        assert!(
            warm["edges"].as_array().unwrap().iter().any(|e| {
                e["kind"] == "call"
                    && e["from_file"] == "src/main.ts"
                    && e["to_file"] == "src/b/thing.ts"
            }),
            "{warm}"
        );
        assert_eq!(state_of(&query(&fx)), "fresh");
        assert_eq!(cold_view(&fx, "."), warm);
    })
}

#[test]
fn ts_config_inputs_ac_2_an_uncommitted_tsconfig_edit_reads_stale_then_re_resolves() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("ac2", ALIAS_TREE);
        let warm = change_step(&fx, ".", "uncommitted tsconfig.json edit", |fx| {
            fx.write("tsconfig.json", ALIAS_B);
        });
        assert_eq!(import_targets(&warm, "src/main.ts"), ["src/b/thing.ts"]);
    })
}

#[test]
fn ts_config_inputs_ac_2_an_edit_that_keeps_size_and_mtime_reads_stale_then_re_resolves() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("ac2-same-stat", ALIAS_TREE);
        assert_eq!(ALIAS_A.len(), ALIAS_B.len());
        let path = fx.root.join("tsconfig.json");
        let when = fs::metadata(&path).unwrap().modified().unwrap();
        let warm = change_step(&fx, ".", "same size and mtime", |fx| {
            fx.write("tsconfig.json", ALIAS_B);
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(when)
                .unwrap();
            assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), when);
        });
        assert_eq!(import_targets(&warm, "src/main.ts"), ["src/b/thing.ts"]);
    })
}

#[test]
fn ts_config_inputs_ac_3_tsconfig_files_and_extends_targets_re_resolve() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("ac3-tsconfig", ALIAS_TREE);
        let nested = r#"{"compilerOptions":{"paths":{"@lib/*":["./b/*"]}}}"#;
        let view = change_step(&fx, ".", "nested tsconfig.json added", |fx| {
            fx.write("src/tsconfig.json", nested);
        });
        assert_eq!(import_targets(&view, "src/main.ts"), ["src/b/thing.ts"]);
        change_step(&fx, ".", "nested tsconfig.json edited", |fx| {
            fx.write(
                "src/tsconfig.json",
                r#"{"compilerOptions":{"paths":{"@lib/*":["./a/*"]}}}"#,
            );
        });
        fx.write("src/tsconfig.json", nested);
        settle(&fx, ".", "nested");
        change_step(&fx, ".", "nested tsconfig.json removed", |fx| {
            fx.remove("src/tsconfig.json");
        });

        let view = change_step(&fx, ".", "root tsconfig.json removed", |fx| {
            fx.remove("tsconfig.json");
        });
        assert!(import_targets(&view, "src/main.ts").is_empty(), "{view}");
        change_step(&fx, ".", "root tsconfig.base.json added", |fx| {
            fx.write("tsconfig.base.json", ALIAS_B);
        });
        change_step(&fx, ".", "root tsconfig.base.json edited", |fx| {
            fx.write("tsconfig.base.json", ALIAS_A);
        });
        change_step(&fx, ".", "root tsconfig.base.json removed", |fx| {
            fx.remove("tsconfig.base.json");
        });

        fx.write("config/base.json", BASE_B);
        settle(&fx, ".", "shared base");
        change_step(&fx, ".", "root tsconfig.json added", |fx| {
            fx.write("tsconfig.json", r#"{"extends":"./config/base.json"}"#);
        });
        change_step(&fx, ".", "extends target edited", |fx| {
            fx.write("config/base.json", BASE_A);
        });
        change_step(&fx, ".", "extends target removed", |fx| {
            fx.remove("config/base.json");
        });
        let view = change_step(&fx, ".", "missing extends target created", |fx| {
            fx.write("config/base.json", BASE_B);
        });
        assert_eq!(import_targets(&view, "src/main.ts"), ["src/b/thing.ts"]);
    })
}

// The chain readers read each `\` in an `extends` value as `/`, so the
// recorded input and the path `git status` reports must be the same file.
#[test]
fn ts_config_inputs_ac_3_an_extends_written_with_backslashes_re_resolves() {
    crate::test_process::run_test(None, || {
        let mut tree = ALIAS_TREE.to_vec();
        tree[0] = ("tsconfig.json", r#"{"extends":".\\config\\base.json"}"#);
        tree.push(("config/base.json", BASE_A));
        let (fx, _) = Fixture::mapped("ac3-backslash", &tree);
        assert_eq!(
            import_targets(&ts_view(&fx), "src/main.ts"),
            ["src/a/thing.ts"]
        );
        let view = change_step(&fx, ".", "backslash extends target edited", |fx| {
            fx.write("config/base.json", BASE_B);
        });
        assert_eq!(import_targets(&view, "src/main.ts"), ["src/b/thing.ts"]);
        change_step(&fx, ".", "backslash extends target removed", |fx| {
            fx.remove("config/base.json");
        });
        let view = change_step(&fx, ".", "missing backslash extends target created", |fx| {
            fx.write("config/base.json", BASE_A);
        });
        assert_eq!(import_targets(&view, "src/main.ts"), ["src/a/thing.ts"]);
    })
}

const SCOPED_TREE: &[(&str, &str)] = &[
    ("apps/tsconfig.json", r#"{"extends":"../config/base.json"}"#),
    ("config/base.json", SCOPED_A),
    (
        "apps/web/main.ts",
        "import { thing } from \"@lib/thing\";\n\nexport function main() {\n  return thing();\n}\n",
    ),
    (
        "apps/web/a/thing.ts",
        "export function thing() {\n  return 1;\n}\n",
    ),
    (
        "apps/web/b/thing.ts",
        "export function thing() {\n  return 2;\n}\n",
    ),
];

#[test]
fn ts_config_inputs_ac_3_extends_targets_inside_and_outside_a_scope_re_resolve() {
    crate::test_process::run_test(None, || {
        let fx = mapped_at("ac3-scoped", SCOPED_TREE, "apps/web");
        assert_eq!(
            import_targets(&ts_view(&fx), "apps/web/main.ts"),
            ["apps/web/a/thing.ts"]
        );
        let view = change_step(
            &fx,
            "apps/web",
            "extends target outside the scope edited",
            |fx| {
                fx.write("config/base.json", SCOPED_B);
            },
        );
        assert_eq!(
            import_targets(&view, "apps/web/main.ts"),
            ["apps/web/b/thing.ts"]
        );
        change_step(
            &fx,
            "apps/web",
            "extends target outside the scope removed",
            |fx| {
                fx.remove("config/base.json");
            },
        );

        fx.write("apps/web/tsconfig.json", r#"{"extends":"./base.json"}"#);
        fx.write(
            "apps/web/base.json",
            r#"{"compilerOptions":{"paths":{"@lib/*":["./b/*"]}}}"#,
        );
        settle(&fx, "apps/web", "nested");
        change_step(
            &fx,
            "apps/web",
            "extends target inside the scope edited",
            |fx| {
                fx.write(
                    "apps/web/base.json",
                    r#"{"compilerOptions":{"paths":{"@lib/*":["./a/*"]}}}"#,
                );
            },
        );
        change_step(
            &fx,
            "apps/web",
            "extends target inside the scope removed",
            |fx| {
                fx.remove("apps/web/base.json");
            },
        );
    })
}

#[test]
fn ts_config_inputs_ac_4_inputs_outside_a_scoped_map_read_stale() {
    crate::test_process::run_test(None, || {
        let fx = mapped_at("ac4-scoped", SCOPED_TREE, "apps/web");
        change_step(&fx, "apps/web", "ancestor tsconfig.json edited", |fx| {
            fx.write(
                "apps/tsconfig.json",
                r#"{"extends":"../config/other.json"}"#,
            );
        });
        let view = change_step(
            &fx,
            "apps/web",
            "missing extends target outside the scope created",
            |fx| fx.write("config/other.json", SCOPED_B),
        );
        assert_eq!(
            import_targets(&view, "apps/web/main.ts"),
            ["apps/web/b/thing.ts"]
        );

        fx.remove("apps/tsconfig.json");
        settle(&fx, "apps/web", "drop the ancestor configuration");
        let view = change_step(
            &fx,
            "apps/web",
            "root tsconfig.base.json above the scope added",
            |fx| {
                fx.write(
                    "tsconfig.base.json",
                    r#"{"compilerOptions":{"baseUrl":".","paths":{"@lib/*":["apps/web/a/*"]}}}"#,
                );
            },
        );
        assert_eq!(
            import_targets(&view, "apps/web/main.ts"),
            ["apps/web/a/thing.ts"]
        );
    })
}

#[test]
fn ts_config_inputs_ac_4_a_dirty_input_outside_the_scope_reads_stale_once_reverted() {
    crate::test_process::run_test(None, || {
        let fx = mapped_at("ac4-reverted", SCOPED_TREE, "apps/web");
        fx.write("config/base.json", SCOPED_B);
        let report = map(&fx, "apps/web");
        assert!(report.contains("graph rebuilt"), "{report}");
        assert_eq!(
            import_targets(&ts_view(&fx), "apps/web/main.ts"),
            ["apps/web/b/thing.ts"]
        );
        fixture::git(&fx.root, &["checkout", "--", "config/base.json"]);
        let out = query(&fx);
        assert_eq!(
            state_of(&out),
            "stale",
            "the graph holds the bytes the map read, not the committed ones: {out:?}"
        );
        assert_eq!(
            freshness_of(&out)["changedFiles"].as_u64(),
            Some(1),
            "{out:?}"
        );
    })
}

#[test]
fn ts_config_inputs_ac_4_an_unread_tsconfig_above_the_scope_reads_fresh_after_a_map() {
    crate::test_process::run_test(None, || {
        let mut tree = fixture::BASELINE.to_vec();
        tree.push(("tsconfig.json", ALIAS_A));
        let fx = mapped_at("ac4-unread", &tree, "src");
        assert!(
            graph(&fx)["stats"].get("ts").is_none(),
            "no TypeScript file"
        );
        fx.write("tsconfig.json", ALIAS_B);
        let out = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&out), "stale", "{out:?}");
        let report = map(&fx, "src");
        assert!(report.contains("graph unchanged"), "{report}");
        let out = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(
            state_of(&out),
            "fresh",
            "the map recorded its bytes: {out:?}"
        );
    })
}

// A relative `extends` is followed wherever it points, an installed package's
// directory included. Its target's `baseUrl` is relative to that directory.
const PACKAGE_BASE_A: &str =
    r#"{"compilerOptions":{"baseUrl":"../..","paths":{"@lib/*":["src/a/*"]}}}"#;
const PACKAGE_BASE_B: &str =
    r#"{"compilerOptions":{"baseUrl":"../..","paths":{"@lib/*":["src/b/*"]}}}"#;

fn node_modules_tree(ignored: bool) -> Vec<(&'static str, &'static str)> {
    let mut tree = vec![
        (
            "tsconfig.json",
            r#"{"extends":"./node_modules/base/tsconfig.json"}"#,
        ),
        ("node_modules/base/tsconfig.json", PACKAGE_BASE_A),
    ];
    if ignored {
        tree.push((".gitignore", "node_modules/\n"));
    }
    tree.extend_from_slice(&ALIAS_TREE[1..]);
    tree
}

#[test]
fn ts_config_inputs_ac_3_an_extends_target_under_node_modules_re_resolves() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("ac3-node-modules", &node_modules_tree(false));
        assert_eq!(
            import_targets(&ts_view(&fx), "src/main.ts"),
            ["src/a/thing.ts"]
        );
        let view = change_step(&fx, ".", "extends target under node_modules edited", |fx| {
            fx.write("node_modules/base/tsconfig.json", PACKAGE_BASE_B);
        });
        assert_eq!(import_targets(&view, "src/main.ts"), ["src/b/thing.ts"]);

        // A query cannot see an edit that Git ignores, but the next map reads it.
        let (fx, _) = Fixture::mapped("ac3-node-modules-ignored", &node_modules_tree(true));
        assert_eq!(
            fixture::git(&fx.root, &["ls-files", "node_modules"]).trim(),
            "",
            "Git ignores the target"
        );
        assert_eq!(
            import_targets(&ts_view(&fx), "src/main.ts"),
            ["src/a/thing.ts"]
        );
        let before = ts_view(&fx);
        fx.write("node_modules/base/tsconfig.json", PACKAGE_BASE_B);
        let report = map(&fx, ".");
        assert!(report.contains("graph rebuilt"), "{report}");
        let warm = ts_view(&fx);
        assert_ne!(warm, before);
        assert_eq!(import_targets(&warm, "src/main.ts"), ["src/b/thing.ts"]);
        assert_eq!(cold_view(&fx, "."), warm, "a cold map agrees");
        let report = map(&fx, ".");
        assert!(report.contains("graph unchanged"), "{report}");
    })
}

#[test]
fn ts_config_inputs_ac_4_an_extends_target_under_an_unignored_node_modules_reads_stale() {
    crate::test_process::run_test(None, || {
        // The target lies outside the scope of the map.
        let fx = mapped_at("ac4-node-modules", &node_modules_tree(false), "src");
        assert_eq!(
            import_targets(&ts_view(&fx), "src/main.ts"),
            ["src/a/thing.ts"]
        );
        change_step(
            &fx,
            "src",
            "extends target under node_modules edited",
            |fx| {
                fx.write("node_modules/base/tsconfig.json", PACKAGE_BASE_B);
            },
        );
        let view = change_step(
            &fx,
            "src",
            "extends target under node_modules removed",
            |fx| {
                fx.remove("node_modules/base/tsconfig.json");
            },
        );
        assert!(import_targets(&view, "src/main.ts").is_empty(), "{view}");
        settle(&fx, "src", "no installed base");
        let view = change_step(
            &fx,
            "src",
            "missing extends target under node_modules created",
            |fx| fx.write("node_modules/base/tsconfig.json", PACKAGE_BASE_A),
        );
        assert_eq!(import_targets(&view, "src/main.ts"), ["src/a/thing.ts"]);
    })
}

// The public page bounds "wherever it points" by the repository root, so the
// file a climbing `extends` names must stay unread by every map.
#[test]
fn ts_config_inputs_ac_3_an_extends_target_above_the_repository_root_is_not_an_input() {
    crate::test_process::run_test(None, || {
        let outside = |fx: &Fixture, alias_dir: &str| {
            let dir = fx.base.join("outside");
            fs::create_dir_all(&dir).expect("create the directory above the root");
            let body = format!(
                r#"{{"compilerOptions":{{"baseUrl":"../repo","paths":{{"@lib/*":["{alias_dir}/*"]}}}}}}"#
            );
            fs::write(dir.join("tsconfig.json"), body).expect("write the config above the root");
        };
        let fx = Fixture::empty("ac3-above-root");
        outside(&fx, "src/a");
        fx.write("tsconfig.json", r#"{"extends":"../outside/tsconfig.json"}"#);
        for (rel, body) in &ALIAS_TREE[1..] {
            fx.write(rel, body);
        }
        fx.commit_all("init");
        let init = fx.run(&["init", "--no-hooks", "--no-map"]);
        assert!(init.status.success(), "init failed: {init:?}");
        map(&fx, ".");
        let before = ts_view(&fx);
        assert!(
            import_targets(&before, "src/main.ts").is_empty(),
            "{before}"
        );

        outside(&fx, "src/b");
        assert_eq!(state_of(&query(&fx)), "fresh");
        let report = map(&fx, ".");
        assert!(report.contains("graph unchanged"), "{report}");
        assert_eq!(ts_view(&fx), before);
        assert_eq!(cold_view(&fx, "."), before, "a cold map agrees");
    })
}

// A query reads a symbolic link as no file, so a recorded link would read as
// changed after every map. The public page states the cost: the next map keeps
// the old resolution after an edit behind the link.
#[cfg(unix)]
#[test]
fn ts_config_inputs_ac_3_an_edit_behind_a_symlinked_tsconfig_is_not_seen() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::empty("ac3-symlink");
        fx.write("configs/real.json", ALIAS_A);
        std::os::unix::fs::symlink("configs/real.json", fx.root.join("tsconfig.json"))
            .expect("link the root tsconfig.json");
        for (rel, body) in &ALIAS_TREE[1..] {
            fx.write(rel, body);
        }
        fx.commit_all("init");
        let init = fx.run(&["init", "--no-hooks", "--no-map"]);
        assert!(init.status.success(), "init failed: {init:?}");
        map(&fx, ".");
        let before = ts_view(&fx);
        assert_eq!(import_targets(&before, "src/main.ts"), ["src/a/thing.ts"]);

        fx.write("configs/real.json", ALIAS_B);
        let report = map(&fx, ".");
        assert!(report.contains("graph unchanged"), "{report}");
        assert_eq!(ts_view(&fx), before);
        let out = query(&fx);
        assert_eq!(state_of(&out), "fresh", "{}", freshness_of(&out));
    })
}

const WORKSPACE_TREE: &[(&str, &str)] = &[
    (
        "tsconfig.json",
        r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler"}}"#,
    ),
    (
        "package.json",
        r#"{"name":"root","private":true,"workspaces":["packages/*"]}"#,
    ),
    (
        "packages/lib/package.json",
        r#"{"name":"@acme/lib","exports":{".":"./src/index.ts"}}"#,
    ),
    (
        "packages/lib/src/index.ts",
        "export function lib() {\n  return 1;\n}\n",
    ),
    (
        "packages/lib/src/other.ts",
        "export function lib() {\n  return 2;\n}\n",
    ),
    (
        "apps/web/main.ts",
        "import { lib } from \"@acme/lib\";\n\nexport function main() {\n  return lib();\n}\n",
    ),
];

#[test]
fn ts_config_inputs_ac_3_workspace_package_files_re_resolve() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("ac3-packages", WORKSPACE_TREE);
        assert_eq!(
            import_targets(&ts_view(&fx), "apps/web/main.ts"),
            ["packages/lib/src/index.ts"]
        );
        let view = change_step(&fx, ".", "member package.json exports edited", |fx| {
            fx.write(
                "packages/lib/package.json",
                r#"{"name":"@acme/lib","exports":{".":"./src/other.ts"}}"#,
            );
        });
        assert_eq!(
            import_targets(&view, "apps/web/main.ts"),
            ["packages/lib/src/other.ts"]
        );
        let view = change_step(&fx, ".", "member package.json name edited", |fx| {
            fx.write(
                "packages/lib/package.json",
                r#"{"name":"@acme/other","exports":{".":"./src/other.ts"}}"#,
            );
        });
        assert_eq!(
            unresolved_reasons(&view, "apps/web/main.ts"),
            ["bare-package-outside-workspace"]
        );
        fx.write(
            "packages/lib/package.json",
            r#"{"name":"@acme/lib","exports":{".":"./src/index.ts"}}"#,
        );
        settle(&fx, ".", "restore the member");
        change_step(&fx, ".", "member package.json removed", |fx| {
            fx.remove("packages/lib/package.json");
        });
        let view = change_step(&fx, ".", "member package.json added", |fx| {
            fx.write(
                "packages/lib/package.json",
                r#"{"name":"@acme/lib","exports":{".":"./src/index.ts"}}"#,
            );
        });
        assert_eq!(
            import_targets(&view, "apps/web/main.ts"),
            ["packages/lib/src/index.ts"]
        );
        fx.write(
        "packages/lib/package.json",
        r##"{"name":"@acme/lib","exports":{".":"./src/index.ts"},"imports":{"#x":"./src/other.ts"}}"##,
    );
        fx.write(
        "packages/lib/src/index.ts",
        "import { lib as other } from \"#x\";\n\nexport function lib() {\n  return other();\n}\n",
    );
        settle(&fx, ".", "imports");
        change_step(&fx, ".", "member package.json imports edited", |fx| {
            fx.write(
            "packages/lib/package.json",
            r##"{"name":"@acme/lib","exports":{".":"./src/index.ts"},"imports":{"#x":"./src/missing.ts"}}"##,
        );
        });
        let view = change_step(&fx, ".", "root package.json workspaces edited", |fx| {
            fx.write("package.json", r#"{"name":"root","private":true}"#);
        });
        assert_eq!(
            unresolved_reasons(&view, "apps/web/main.ts"),
            ["bare-package-outside-workspace"]
        );
        let view = change_step(&fx, ".", "pnpm-workspace.yaml added", |fx| {
            fx.write("pnpm-workspace.yaml", "packages:\n  - \"packages/*\"\n");
        });
        assert_eq!(
            import_targets(&view, "apps/web/main.ts"),
            ["packages/lib/src/index.ts"]
        );
        change_step(&fx, ".", "pnpm-workspace.yaml edited", |fx| {
            fx.write("pnpm-workspace.yaml", "packages:\n  - \"libs/*\"\n");
        });
        fx.write("pnpm-workspace.yaml", "packages:\n  - \"packages/*\"\n");
        settle(&fx, ".", "pnpm");
        change_step(&fx, ".", "pnpm-workspace.yaml removed", |fx| {
            fx.remove("pnpm-workspace.yaml");
        });
    })
}

#[test]
fn ts_config_inputs_ac_3_the_root_package_type_re_resolves_a_node16_import() {
    crate::test_process::run_test(None, || {
        let tree: &[(&str, &str)] = &[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"nodenext","moduleResolution":"nodenext"}}"#,
        ),
        ("package.json", r#"{"name":"app"}"#),
        (
            "src/main.ts",
            "import { thing } from \"./thing\";\n\nexport function main() {\n  return thing();\n}\n",
        ),
        ("src/thing.ts", "export function thing() {\n  return 1;\n}\n"),
    ];
        let (fx, _) = Fixture::mapped("ac3-type", tree);
        assert_eq!(
            import_targets(&ts_view(&fx), "src/main.ts"),
            ["src/thing.ts"]
        );
        let view = change_step(&fx, ".", "root package.json type edited", |fx| {
            fx.write("package.json", r#"{"name":"app","type":"module"}"#);
        });
        assert_eq!(
            unresolved_reasons(&view, "src/main.ts"),
            ["esm-extension-required"]
        );
    })
}

#[test]
fn ts_config_inputs_ac_4_package_files_outside_a_scoped_map_read_stale() {
    crate::test_process::run_test(None, || {
        // The member's sources are mapped, and its manifest is outside the scope.
        let scope = "apps/web packages/lib/src";
        let fx = mapped_at("ac4-packages", WORKSPACE_TREE, scope);
        assert_eq!(
            import_targets(&ts_view(&fx), "apps/web/main.ts"),
            ["packages/lib/src/index.ts"]
        );
        change_step(&fx, scope, "package.json outside the scope edited", |fx| {
            fx.write(
                "packages/lib/package.json",
                r#"{"name":"@acme/lib","exports":{".":"./src/other.ts"}}"#,
            );
        });
        fx.write("package.json", r#"{"name":"root","private":true}"#);
        settle(&fx, scope, "no workspaces");
        change_step(
            &fx,
            scope,
            "pnpm-workspace.yaml outside the scope added",
            |fx| {
                fx.write("pnpm-workspace.yaml", "packages:\n  - \"packages/*\"\n");
            },
        );
        fx.remove("packages/lib/package.json");
        settle(&fx, scope, "no member");
        change_step(&fx, scope, "package.json outside the scope added", |fx| {
            fx.write(
                "packages/lib/package.json",
                r#"{"name":"@acme/lib","exports":{".":"./src/index.ts"}}"#,
            );
        });
    })
}

#[test]
fn ts_config_inputs_ac_5_an_unchanged_tree_keeps_its_graph() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("ac5-unchanged", WORKSPACE_TREE);
        let sidecar = fx.graph_path().with_file_name(layout::TS_INPUTS_FILE);
        assert!(sidecar.is_file(), "a read with inputs writes the sidecar");
        let report = map(&fx, ".");
        assert!(report.contains("graph unchanged"), "{report}");
        assert_eq!(state_of(&query(&fx)), "fresh");
    })
}

#[test]
fn ts_config_inputs_ac_5_a_repository_with_no_typescript_writes_no_sidecar() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("ac5-csharp", fixture::BASELINE);
        let sidecar = fx.graph_path().with_file_name(layout::TS_INPUTS_FILE);
        assert!(!sidecar.exists());
        assert!(graph(&fx)["stats"].get("ts").is_none());
        let graph_bytes = fs::read(fx.graph_path()).unwrap();
        let manifest = fx
            .root
            .join(".git")
            .join("scout")
            .join("index")
            .join(layout::MANIFEST_FILE);
        let manifest_bytes = fs::read(&manifest).unwrap();
        let report = map(&fx, ".");
        assert!(report.contains("graph unchanged"), "{report}");
        assert_eq!(fs::read(fx.graph_path()).unwrap(), graph_bytes);
        assert_eq!(fs::read(&manifest).unwrap(), manifest_bytes);
        assert!(!sidecar.exists());
    })
}

#[test]
fn ts_config_inputs_ac_5_no_declared_mode_reads_no_package_file() {
    crate::test_process::run_test(None, || {
        let tree: &[(&str, &str)] = &[
            ("tsconfig.json", ALIAS_A),
            (
                "package.json",
                r#"{"name":"root","workspaces":["packages/*"]}"#,
            ),
            ("packages/lib/package.json", r#"{"name":"@acme/lib"}"#),
            ("src/main.ts", ALIAS_TREE[1].1),
            ("src/a/thing.ts", ALIAS_TREE[2].1),
        ];
        let (fx, _) = Fixture::mapped("ac5-no-mode", tree);
        let sidecar = fx.graph_path().with_file_name(layout::TS_INPUTS_FILE);
        let recorded: Value = serde_json::from_str(&fx.read_abs(&sidecar)).unwrap();
        let names: Vec<&String> = recorded["inputs"].as_object().unwrap().keys().collect();
        assert_eq!(names, ["tsconfig.json"], "{recorded}");
        fx.write("packages/lib/package.json", r#"{"name":"@acme/renamed"}"#);
        fx.write("pnpm-workspace.yaml", "packages:\n  - \"libs/*\"\n");
        let report = map(&fx, ".");
        assert!(report.contains("graph unchanged"), "{report}");
        let out = query(&fx);
        assert_eq!(
            state_of(&out),
            "fresh",
            "an unread package file is not watched: {out:?}"
        );
    })
}

#[test]
fn ts_config_inputs_ac_6_an_index_with_no_sidecar_rebuilds_once_from_cached_fragments() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("ac6", WORKSPACE_TREE);
        let sidecar = fx.graph_path().with_file_name(layout::TS_INPUTS_FILE);
        let cache = fx.graph_path().with_file_name(layout::FRAGMENT_CACHE_FILE);
        let cache_bytes = fs::read(&cache).unwrap();
        fs::remove_file(&sidecar).unwrap();

        let report = map(&fx, ".");
        assert!(report.contains("graph rebuilt"), "{report}");
        assert_eq!(
            fs::read(&cache).unwrap(),
            cache_bytes,
            "the cache is reused"
        );
        assert!(sidecar.is_file());

        let report = map(&fx, ".");
        assert!(report.contains("graph unchanged"), "{report}");
        assert_eq!(state_of(&query(&fx)), "fresh");
    })
}
