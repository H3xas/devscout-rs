//! End-to-end module resolution cases scored against TypeScript targets.

mod test_process;

use std::fs;
use std::path::Path;

use serde_json::Value;

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}

struct Case {
    root: test_process::TestPath,
    repo: test_process::TestPath,
    home: test_process::TestPath,
}

impl Case {
    fn new(name: &str) -> Self {
        Self::from("module-resolution", name)
    }

    fn from(fixture_root: &str, name: &str) -> Self {
        let root = test_process::fresh_dir("devscout-module-resolution");
        let repo = root.join("repo");
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(fixture_root)
            .join(name);
        copy_tree(&fixture, &repo);
        let case = Self { root, repo, home };
        case.run(&["init", "--no-hooks", "--no-map"]);
        case.run(&["map", "."]);
        case
    }

    fn run(&self, args: &[&str]) {
        let output = test_process::devscout_command()
            .lease(&self.root)
            .args(args)
            .current_dir(&self.repo)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}: {args:?}: {}",
            self.repo.display(),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn graph(&self) -> Value {
        serde_json::from_str(
            &fs::read_to_string(self.repo.join(".scout/graph/graph.json")).unwrap(),
        )
        .unwrap()
    }
}

fn assert_fixture_matches_truth(fixture_root: &str) {
    let expected = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(fixture_root)
            .join("expected.tsv"),
    )
    .unwrap();
    let mut current_name = String::new();
    let mut current = None;
    for row in expected.lines().skip(1) {
        let parts: Vec<&str> = row.split('\t').collect();
        assert_eq!(parts.len(), 5, "{row}");
        let [name, file, line, spec, target] = [parts[0], parts[1], parts[2], parts[3], parts[4]];
        if name != current_name {
            current = Some(Case::from(fixture_root, name));
            current_name = name.to_string();
        }
        let graph = current.as_ref().unwrap().graph();
        let line: u64 = line.parse().unwrap();
        let imports: Vec<&Value> = graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|edge| {
                edge["kind"] == "import"
                    && edge["from_file"] == file
                    && edge["from_line"] == line
                    && edge["target"] == spec
                    && edge["via"].is_null()
            })
            .collect();
        if let Some(reason) = target.strip_prefix("unresolved:") {
            assert!(imports.is_empty(), "{row}: unexpected edges: {imports:?}");
            let unresolved = graph["unresolved_imports"]
                .as_array()
                .unwrap_or_else(|| panic!("{row}: no unresolved_imports"));
            assert!(
                unresolved.iter().any(|entry| {
                    entry["from_file"] == file
                        && entry["from_line"] == line
                        && entry["target"] == spec
                        && entry["reason"] == reason
                }),
                "{row}: {unresolved:?}"
            );
        } else {
            assert!(
                imports.iter().any(|edge| edge["to_file"] == target),
                "{row}: {imports:?}"
            );
        }
    }
}

#[test]
fn module_resolution_ac_8_synthetic_targets_and_reasons_match_truth() {
    crate::test_process::run_test(None, || {
        assert_fixture_matches_truth("module-resolution");
    })
}

#[test]
fn written_path_separators_ac_8_fixture_targets_and_reasons_match_truth() {
    crate::test_process::run_test(None, || {
        assert_fixture_matches_truth("module-resolution-separators");
    })
}

#[test]
fn package_map_walk_ac_1_fixture_targets_and_reasons_match_truth() {
    crate::test_process::run_test(None, || {
        assert_fixture_matches_truth("module-resolution-walk");
    })
}

#[test]
fn package_map_segments_ac_5_fixture_targets_and_reasons_match_truth() {
    crate::test_process::run_test(None, || {
        assert_fixture_matches_truth("module-resolution-segments");
    })
}

#[test]
fn module_resolution_ac_5_module_forms_bind_calls_and_count_nonliteral_imports() {
    crate::test_process::run_test(None, || {
        for (name, target, expected_calls) in [
            ("forms-esm", "src/target.ts", 4),
            ("forms-cjs", "src/target.ts", 3),
        ] {
            let graph = Case::new(name).graph();
            let calls = graph["edges"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|edge| {
                    edge["kind"] == "call"
                        && edge["from_file"] == "src/main.ts"
                        && edge["to_file"] == target
                })
                .count();
            assert_eq!(calls, expected_calls, "{name}: {}", graph["edges"]);
            assert_eq!(
                graph["stats"]["ts"]["non_literal_dynamic_import_count"], 1,
                "{name}"
            );
        }
    })
}

#[test]
fn module_resolution_ac_7_no_mode_does_not_read_bad_configuration() {
    crate::test_process::run_test(None, || {
        let graph = Case::new("no-mode").graph();
        assert!(graph.get("unresolved_imports").is_none());
        assert!(graph["stats"]["ts"].get("refused_config").is_none());
        assert!(graph["edges"].as_array().unwrap().iter().any(|edge| {
            edge["kind"] == "import"
                && edge["from_file"] == "src/main.ts"
                && edge["to_file"] == "src/target.ts"
        }));
    })
}

#[test]
fn module_resolution_ac_1_classic_is_reported_and_uses_legacy_resolution() {
    crate::test_process::run_test(None, || {
        let graph = Case::new("classic").graph();
        assert_eq!(
            graph["stats"]["ts"]["unsupported_mode_scopes"][0]["mode"],
            "classic"
        );
        assert!(graph["edges"].as_array().unwrap().iter().any(|edge| {
            edge["kind"] == "import"
                && edge["from_file"] == "src/main.ts"
                && edge["to_file"] == "src/target.ts"
        }));
    })
}

#[test]
fn module_resolution_ac_6_refused_inputs_are_disclosed() {
    crate::test_process::run_test(None, || {
        for (name, config_file, field) in [
            ("refused-workspace", "pnpm-workspace.yaml", "packages"),
            ("refused-manifest", "package.json", "document"),
        ] {
            let graph = Case::new(name).graph();
            assert_eq!(
                graph["unresolved_imports"][0]["reason"], "configuration-refused",
                "{name}"
            );
            assert!(
                graph["stats"]["ts"]["refused_config"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|row| row["file"] == config_file && row["field"] == field),
                "{name}"
            );
        }
    })
}

#[test]
fn written_path_separators_ac_17_an_existing_index_takes_the_new_edge() {
    crate::test_process::run_test(None, || {
        let case = Case::from("module-resolution-separators", "a-mixed-fwd-bundler");
        let graph_dir = case.repo.join(".scout/graph");
        let edge_to = |graph: &Value, file: &str| -> Vec<String> {
            graph["edges"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|edge| edge["kind"] == "import" && edge["from_file"] == "app/main.ts")
                .map(|edge| edge["to_file"].as_str().unwrap().to_string())
                .filter(|target| target == file)
                .collect()
        };
        let fresh = case.graph();
        assert_eq!(edge_to(&fresh, "src/impl/index.ts").len(), 1);

        let mut stale = fresh.clone();
        for edge in stale["edges"].as_array_mut().unwrap() {
            if edge["from_file"] == "app/main.ts" && edge["to_file"] == "src/impl/index.ts" {
                edge["to_file"] = Value::String("src/foo.ts".to_string());
            }
        }
        fs::write(
            graph_dir.join("graph.json"),
            serde_json::to_vec(&stale).unwrap(),
        )
        .unwrap();
        for (from, to) in [
            ("fragments-v65.json", "fragments-v60.json"),
            ("fragments-index-v65.json", "fragments-index-v60.json"),
        ] {
            fs::rename(graph_dir.join(from), graph_dir.join(to)).unwrap();
        }

        case.run(&["map", "."]);

        let upgraded = case.graph();
        assert_eq!(edge_to(&upgraded, "src/impl/index.ts").len(), 1);
        assert!(edge_to(&upgraded, "src/foo.ts").is_empty());
        assert!(graph_dir.join("fragments-v65.json").exists());
        assert!(!graph_dir.join("fragments-v60.json").exists());
        assert!(!graph_dir.join("fragments-index-v60.json").exists());
    })
}

fn import_targets(graph: &Value, file: &str, line: u64) -> Vec<String> {
    graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| {
            edge["kind"] == "import" && edge["from_file"] == file && edge["from_line"] == line
        })
        .map(|edge| edge["to_file"].as_str().unwrap().to_string())
        .collect()
}

fn unresolved_reasons(graph: &Value, file: &str, line: u64) -> Vec<String> {
    graph["unresolved_imports"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter(|row| row["from_file"] == file && row["from_line"] == line)
                .map(|row| row["reason"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn escaped_string_values_ac_6_fixture_targets_and_reasons_match_truth() {
    crate::test_process::run_test(None, || {
        assert_fixture_matches_truth("module-resolution-escapes");
    })
}

#[test]
fn escaped_string_values_ac_6_nul_and_lone_surrogate_lines() {
    crate::test_process::run_test(None, || {
        let graph = Case::from("module-resolution-escapes", "probe-bundler").graph();
        let unresolved = graph["unresolved_imports"].as_array().unwrap();
        assert!(
            unresolved.iter().any(|row| {
                row["from_file"] == "app/probe.ts"
                    && row["from_line"] == 12
                    && row["target"] == "./s\0t"
                    && row["reason"] == "target-not-indexed"
            }),
            "{unresolved:?}"
        );
        assert!(import_targets(&graph, "app/probe.ts", 13).is_empty());
        assert!(unresolved
            .iter()
            .all(|row| row["from_file"] != "app/probe.ts" || row["from_line"] != 13));
    })
}

#[test]
fn escaped_string_values_ac_7_backslash_climb_matches_slash_climb() {
    crate::test_process::run_test(None, || {
        let graph = Case::from("module-resolution-escapes", "climb-bundler").graph();
        let answer = |line: u64| {
            (
                import_targets(&graph, "app/main.ts", line),
                unresolved_reasons(&graph, "app/main.ts", line),
            )
        };
        let backslash = answer(1);
        assert!(
            !backslash.0.is_empty() || !backslash.1.is_empty(),
            "{}",
            graph["edges"]
        );
        assert_eq!(backslash, answer(2));
    })
}

#[test]
fn escaped_string_values_ac_9_a_foreign_build_identity_pair_is_not_read() {
    crate::test_process::run_test(None, || {
        let case = Case::from("module-resolution-escapes", "probe-bundler");
        let graph_dir = case.repo.join(".scout/graph");
        let current = devscout_rs::graph::fragment_generation();
        let fresh = case.graph();
        assert_eq!(
            import_targets(&fresh, "app/probe.ts", 6),
            ["app/g/h.ts".to_string()]
        );

        let mut stale = fresh.clone();
        for edge in stale["edges"].as_array_mut().unwrap() {
            if edge["from_file"] == "app/probe.ts" && edge["from_line"] == 6 {
                edge["to_file"] = Value::String("app/g.ts".to_string());
            }
        }
        fs::write(
            graph_dir.join("graph.json"),
            serde_json::to_vec(&stale).unwrap(),
        )
        .unwrap();
        let foreign = "0".repeat(64);
        for name in [
            format!("fragments-v{current}.json"),
            format!("fragments-index-v{current}.json"),
        ] {
            let path = graph_dir.join(name);
            let mut stamped: Value =
                serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            stamped["build_identity"] = Value::String(foreign.clone());
            fs::write(&path, serde_json::to_vec(&stamped).unwrap()).unwrap();
        }

        case.run(&["map", "."]);

        let rebuilt = case.graph();
        assert_eq!(
            import_targets(&rebuilt, "app/probe.ts", 6),
            ["app/g/h.ts".to_string()]
        );
        for name in [
            format!("fragments-v{current}.json"),
            format!("fragments-index-v{current}.json"),
        ] {
            let stamped: Value =
                serde_json::from_str(&fs::read_to_string(graph_dir.join(name)).unwrap()).unwrap();
            assert_eq!(stamped["build_identity"], env!("FRAGMENT_BUILD_IDENTITY"));
        }
    })
}
