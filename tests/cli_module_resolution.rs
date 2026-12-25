//! End-to-end module resolution cases scored against TypeScript targets.

mod test_process;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use devscout_rs::graph::{fragment_generation, graph_json_path, GRAPH_SCHEMA_VERSION};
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
        let case = Self::prepare(fixture_root, name);
        case.run(&["init", "--no-hooks", "--no-map"]);
        case.run(&["map", "."]);
        case
    }

    // A case whose repository carries a commit, which the fact export needs
    // for its index record.
    fn from_git(fixture_root: &str, name: &str) -> Self {
        let case = Self::prepare(fixture_root, name);
        for args in [
            vec!["init", "-q"],
            vec!["add", "."],
            vec![
                "-c",
                "user.email=fixture@example.com",
                "-c",
                "user.name=fixture",
                "commit",
                "-q",
                "-m",
                "fixture",
            ],
        ] {
            let output = test_process::git_command()
                .args(&args)
                .current_dir(&case.repo)
                .output()
                .unwrap();
            assert!(output.status.success(), "{args:?}: {output:?}");
        }
        case.run(&["init", "--no-hooks", "--no-map"]);
        case.run(&["map", "."]);
        case
    }

    fn prepare(fixture_root: &str, name: &str) -> Self {
        let root = test_process::fresh_dir("devscout-module-resolution");
        let repo = root.join("repo");
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(fixture_root)
            .join(name);
        copy_tree(&fixture, &repo);
        Self { root, repo, home }
    }

    fn output(&self, args: &[&str]) -> Output {
        test_process::devscout_command()
            .lease(&self.root)
            .args(args)
            .current_dir(&self.repo)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .output()
            .unwrap()
    }

    fn run(&self, args: &[&str]) {
        let output = self.output(args);
        assert!(
            output.status.success(),
            "{}: {args:?}: {}",
            self.repo.display(),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn graph(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(graph_json_path(&self.repo).unwrap()).unwrap())
            .unwrap()
    }
}

struct Matched {
    matched: usize,
}

fn check_fixture(fixture_root: &str) -> Matched {
    let expected = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(fixture_root)
            .join("expected.tsv"),
    )
    .unwrap();
    let mut current_name = String::new();
    let mut current = None;
    let mut matched = 0;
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
        matched += 1;
    }
    Matched { matched }
}

fn assert_fixture_matches_truth(fixture_root: &str) {
    let rows = check_fixture(fixture_root);
    assert!(rows.matched > 0);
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
fn workspace_member_exports_ac_5_fixture_targets_and_reasons_match_truth() {
    crate::test_process::run_test(None, || {
        assert_eq!(
            check_fixture("module-resolution-member-exports").matched,
            125
        );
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

fn no_exports_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/module-resolution-no-exports")
}

fn tsv_rows(name: &str) -> Vec<Vec<String>> {
    fs::read_to_string(no_exports_root().join(name))
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect()
}

fn assert_form_case_file(case_name: &str, file: &str) {
    let expected: Vec<Vec<String>> = tsv_rows("expected.tsv")
        .into_iter()
        .filter(|row| row[0] == case_name && row[1] == file)
        .collect();
    let controls: Vec<Vec<String>> = tsv_rows("controls.tsv")
        .into_iter()
        .filter(|row| row[0] == case_name && row[1] == file)
        .collect();
    let case = Case::from("module-resolution-no-exports", case_name);
    let graph = case.graph();
    assert!(!expected.is_empty(), "{case_name} {file}: no expected row");
    assert!(!controls.is_empty(), "{case_name} {file}: no control row");
    for row in expected {
        assert_graph_row(&graph, &row[1], &row[2], &row[3], &row[4]);
    }
    for row in controls {
        if row[3].contains('\\') {
            continue;
        }
        assert_no_edge(&graph, &row[1], &row[2], &row[3], &row[5]);
    }
}

fn assert_graph_row(graph: &Value, file: &str, line: &str, spec: &str, target: &str) {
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
        assert!(imports.is_empty(), "{file}:{line} {spec}: {imports:?}");
        let unresolved = graph["unresolved_imports"].as_array().unwrap();
        assert!(
            unresolved.iter().any(|entry| {
                entry["from_file"] == file
                    && entry["from_line"] == line
                    && entry["target"] == spec
                    && entry["reason"] == reason
            }),
            "{file}:{line} {spec}: {unresolved:?}"
        );
    } else {
        assert!(
            imports.iter().any(|edge| edge["to_file"] == target),
            "{file}:{line} {spec}: {imports:?}"
        );
    }
}

fn assert_no_edge(graph: &Value, file: &str, line: &str, spec: &str, reason: &str) {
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
        })
        .collect();
    assert!(imports.is_empty(), "{file}:{line} {spec}: {imports:?}");
    let unresolved = graph["unresolved_imports"].as_array().unwrap();
    assert!(
        unresolved.iter().any(|entry| {
            entry["from_file"] == file
                && entry["from_line"] == line
                && entry["target"] == spec
                && entry["reason"] == reason
        }),
        "{file}:{line} {spec}: {unresolved:?}"
    );
}

#[test]
fn no_exports_subpaths_ac_3_import_statement() {
    crate::test_process::run_test(None, || {
        assert_form_case_file("forms-bundler", "packages/app/src/import_statement.ts");
        assert_form_case_file("forms-node16", "packages/app/src/import_statement.cts");
        assert_form_case_file("forms-node16", "packages/app/src/import_statement.mts");
    })
}

#[test]
fn no_exports_subpaths_ac_3_import_type() {
    crate::test_process::run_test(None, || {
        assert_form_case_file("forms-bundler", "packages/app/src/import_type.ts");
        assert_form_case_file("forms-node16", "packages/app/src/import_type.cts");
        assert_form_case_file("forms-node16", "packages/app/src/import_type.mts");
    })
}

#[test]
fn no_exports_subpaths_ac_3_export_from() {
    crate::test_process::run_test(None, || {
        assert_form_case_file("forms-bundler", "packages/app/src/export_from.ts");
        assert_form_case_file("forms-node16", "packages/app/src/export_from.cts");
        assert_form_case_file("forms-node16", "packages/app/src/export_from.mts");
    })
}

#[test]
fn no_exports_subpaths_ac_3_dynamic_import() {
    crate::test_process::run_test(None, || {
        assert_form_case_file("forms-bundler", "packages/app/src/dynamic_import.ts");
        assert_form_case_file("forms-node16", "packages/app/src/dynamic_import.cts");
        assert_form_case_file("forms-node16", "packages/app/src/dynamic_import.mts");
    })
}

#[test]
fn no_exports_subpaths_ac_3_require() {
    crate::test_process::run_test(None, || {
        assert_form_case_file("forms-bundler", "packages/app/src/require.ts");
        assert_form_case_file("forms-node16", "packages/app/src/require.cts");
        assert_form_case_file("forms-node16", "packages/app/src/require.mts");
    })
}

#[test]
fn no_exports_subpaths_ac_3_import_equals() {
    crate::test_process::run_test(None, || {
        assert_form_case_file("forms-bundler", "packages/app/src/import_equals.ts");
        assert_form_case_file("forms-node16", "packages/app/src/import_equals.cts");
        assert_form_case_file("forms-node16", "packages/app/src/import_equals.mts");
    })
}

#[test]
fn no_exports_subpaths_ac_6_fixture_targets_and_reasons_match_truth() {
    crate::test_process::run_test(None, || {
        let expected = tsv_rows("expected.tsv");
        let rows = check_fixture("module-resolution-no-exports");
        assert!(rows.matched > 0);
        let cases: std::collections::BTreeSet<&str> =
            expected.iter().map(|row| row[0].as_str()).collect();
        for entry in fs::read_dir(no_exports_root()).unwrap() {
            if entry.as_ref().unwrap().file_type().unwrap().is_dir() {
                let name = entry.unwrap().file_name().into_string().unwrap();
                assert!(cases.contains(name.as_str()), "case without a row: {name}");
            }
        }
    })
}

#[test]
fn no_exports_subpaths_ac_7_controls_give_no_edge_and_the_expected_reason() {
    crate::test_process::run_test(None, || {
        let controls = tsv_rows("controls.tsv");
        assert!(!controls.is_empty());
        let mut current_name = String::new();
        let mut current: Option<Case> = None;
        for row in &controls {
            let (name, file, line, spec, expected) = (
                row[0].as_str(),
                row[1].as_str(),
                row[2].as_str(),
                row[3].as_str(),
                row[5].as_str(),
            );
            if name != current_name {
                current = Some(Case::from("module-resolution-no-exports", name));
                current_name = name.to_string();
            }
            assert_no_edge(
                &current.as_ref().unwrap().graph(),
                file,
                line,
                spec,
                expected,
            );
        }
    })
}

#[test]
fn no_exports_subpaths_ac_4_a_climbing_site_carries_the_token_everywhere() {
    crate::test_process::run_test(None, || {
        let case = Case::from_git("module-resolution-no-exports", "workspace-bundler");
        let graph = case.graph();
        let file = "packages/app/src/use.ts";
        let spec = "@probe/lib/../../../secret";
        let reason = "subpath-above-node-modules";
        assert!(graph["unresolved_imports"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["from_file"] == file
                && entry["from_line"] == 15
                && entry["target"] == spec
                && entry["reason"] == reason));
        assert_eq!(
            graph["stats"]["ts"]["unresolved_import_reasons"][reason]
                .as_u64()
                .unwrap(),
            5
        );
        let output = case.output(&["export"]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stream = String::from_utf8(output.stdout).unwrap();
        let fact = stream
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|fact| {
                fact["family"] == "unresolved-import"
                    && fact["file"] == file
                    && fact["target"] == spec
            })
            .expect("an unresolved-import fact for the climbing site");
        assert_eq!(fact["reason"], reason);
    })
}

#[test]
fn no_exports_subpaths_ac_9_a_0_10_0_index_loses_the_false_edge() {
    crate::test_process::run_test(None, || {
        assert!(
            fragment_generation() != 44 || GRAPH_SCHEMA_VERSION != 3,
            "the build still writes schema 3 and generation 44"
        );
        let case = Case::from("module-resolution-no-exports", "workspace-bundler");
        let graph_path = graph_json_path(&case.repo).unwrap();
        let graph_dir = graph_path.parent().unwrap().to_path_buf();
        let file = "packages/app/src/use.ts";
        let spec = "@probe/lib/../../secret";
        let mut stale = case.graph();
        assert_eq!(stale["schema_version"], Value::from(GRAPH_SCHEMA_VERSION));
        stale["schema_version"] = Value::from(3);
        let mut false_edge = stale["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|edge| {
                edge["kind"] == "import" && edge["from_file"] == file && edge["from_line"] == 1
            })
            .unwrap()
            .clone();
        false_edge["from_line"] = Value::from(11);
        false_edge["target"] = Value::from(spec);
        false_edge["to_file"] = Value::from("secret.ts");
        false_edge["via"] = Value::Null;
        stale["edges"].as_array_mut().unwrap().push(false_edge);
        stale["unresolved_imports"]
            .as_array_mut()
            .unwrap()
            .retain(|entry| {
                !(entry["from_file"] == file && entry["from_line"] == 11 && entry["target"] == spec)
            });
        fs::write(&graph_path, serde_json::to_vec(&stale).unwrap()).unwrap();
        let generation = fragment_generation();
        for (from, to) in [
            (
                format!("fragments-v{generation}.json"),
                "fragments-v44.json".to_string(),
            ),
            (
                format!("fragments-index-v{generation}.json"),
                "fragments-index-v44.json".to_string(),
            ),
        ] {
            fs::rename(graph_dir.join(from), graph_dir.join(to)).unwrap();
        }
        case.run(&["map", "."]);
        let upgraded = case.graph();
        assert_eq!(
            upgraded["schema_version"],
            Value::from(GRAPH_SCHEMA_VERSION)
        );
        assert!(
            upgraded["edges"].as_array().unwrap().iter().all(|edge| {
                !(edge["kind"] == "import"
                    && edge["from_file"] == file
                    && edge["from_line"] == 11
                    && edge["target"] == spec)
            }),
            "the false edge survives"
        );
        assert!(
            upgraded["unresolved_imports"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["from_file"] == file
                    && entry["from_line"] == 11
                    && entry["target"] == spec
                    && entry["reason"] == "bare-package-outside-workspace"),
            "{}",
            upgraded["unresolved_imports"]
        );
        assert!(!graph_dir.join("fragments-v44.json").exists());
        assert!(!graph_dir.join("fragments-index-v44.json").exists());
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

#[test]
fn test_temp_cleanup_ac_2_module_fixture_lease_outlives_case() {
    let mut observed = None;
    crate::test_process::run_test(None, || {
        let case = Case::new("no-mode");
        let root = case.root.clone();
        observed = Some(root.as_path().to_path_buf());
        drop(case);
        assert!(root.join("repo/.scout/graph/graph.json").is_file());
    });
    assert!(!observed.unwrap().exists());
}
