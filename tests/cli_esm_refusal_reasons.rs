//! End-to-end ESM refusal reasons through the binary.

mod test_process;

use std::fs;
use test_process::TestPath;

use serde_json::Value;

struct Project {
    _root: TestPath,
    repo: TestPath,
    home: TestPath,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = test_process::fresh_dir("devscout-esm-refusal-reasons");
        let repo = root.join("repo");
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        for (name, content) in files {
            let path = repo.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let project = Self {
            _root: root,
            repo,
            home,
        };
        project.run(&["init", "--no-hooks", "--no-map"]);
        project.run(&["map", "."]);
        project
    }

    fn run(&self, args: &[&str]) {
        let output = test_process::devscout_command()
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

const FROM: &str = "src/use.ts";

fn workspace() -> Project {
    Project::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"node16","baseUrl":".","paths":{"@lib/*":["lib/*"]}}}"#,
        ),
        ("package.json", r#"{"type":"module"}"#),
        (
            FROM,
            concat!(
                "import a from \"./user.service\";\n",
                "import b from \"./v1.2\";\n",
                "import c from \"@lib/bar\";\n",
                "import d from \"@lib/foo\";\n",
                "import e from \"lib/bar\";\n",
                "import f from \"react\";\n",
                "import g from \"./user.service.js\";\n",
                "import h from \"@lib/bar.js\";\n",
            ),
        ),
        ("src/user.service.ts", "export const a = 1;\n"),
        ("src/v1.2/index.ts", "export const b = 2;\n"),
        ("lib/bar.ts", "export const c = 3;\n"),
        ("lib/foo/index.ts", "export const d = 4;\n"),
    ])
}

fn import_targets(graph: &Value, from: &str) -> Vec<String> {
    graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["kind"] == "import" && edge["from_file"] == from)
        .map(|edge| edge["to_file"].as_str().unwrap().to_string())
        .collect()
}

fn unresolved(graph: &Value, from: &str) -> Vec<(String, String)> {
    graph["unresolved_imports"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["from_file"] == from)
        .map(|entry| {
            (
                entry["target"].as_str().unwrap().to_string(),
                entry["reason"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

// A refused tsconfig declares no mode, so the ESM refusal rule cannot pick a
// reason and the mode-less fallback keeps its edge.
#[test]
fn refused_tsconfig_keeps_the_mode_less_fallback() {
    crate::test_process::run_test(None, || {
        let graph = Project::new(&[
            ("tsconfig.json", r#"{"compilerOptions":"#),
            ("src/use.mts", "import a from \"./user.service\";\n"),
            ("src/user.service.ts", "export const a = 1;\n"),
        ])
        .graph();
        assert_eq!(
            import_targets(&graph, "src/use.mts"),
            ["src/user.service.ts"],
            "{graph}"
        );
        assert!(
            graph["unresolved_imports"]
                .as_array()
                .map(|rows| rows.iter().all(|row| row["from_file"] != "src/use.mts"))
                .unwrap_or(true),
            "{graph}"
        );
        assert!(
            graph["stats"]["ts"]["refused_config"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["file"] == "tsconfig.json" && row["field"] == "document"),
            "{graph}"
        );
    })
}

#[test]
fn esm_refusal_reasons_ac_6_graph_reports_the_reasons() {
    crate::test_process::run_test(None, || {
        let graph = workspace().graph();
        let mut targets = import_targets(&graph, FROM);
        targets.sort();
        assert_eq!(targets, ["lib/bar.ts", "src/user.service.ts"], "{graph}");
        let mut refused = unresolved(&graph, FROM);
        refused.sort();
        assert_eq!(
            refused,
            [
                (
                    "./user.service".to_string(),
                    "esm-extension-required".to_string()
                ),
                (
                    "./v1.2".to_string(),
                    "directory-import-not-allowed".to_string()
                ),
                ("@lib/bar".to_string(), "esm-extension-required".to_string()),
                (
                    "@lib/foo".to_string(),
                    "directory-import-not-allowed".to_string()
                ),
                ("lib/bar".to_string(), "esm-extension-required".to_string()),
                (
                    "react".to_string(),
                    "bare-package-outside-workspace".to_string()
                ),
            ],
            "{graph}"
        );
        let reasons = &graph["stats"]["ts"]["unresolved_import_reasons"];
        assert_eq!(reasons["esm-extension-required"], 3, "{reasons}");
        assert_eq!(reasons["directory-import-not-allowed"], 2, "{reasons}");
        assert_eq!(reasons["bare-package-outside-workspace"], 1, "{reasons}");
    })
}
