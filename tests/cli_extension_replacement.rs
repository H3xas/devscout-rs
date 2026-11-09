//! End-to-end replacement-candidate cases through the binary.

mod test_process;

use std::fs;

use serde_json::Value;

struct Project {
    root: test_process::TestPath,
    repo: test_process::TestPath,
    home: test_process::TestPath,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = test_process::fresh_dir("devscout-extension-replacement");
        let repo = root.join("repo");
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        for (name, content) in files {
            let path = repo.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let project = Self { root, repo, home };
        project.run(&["init", "--no-hooks", "--no-map"]);
        project.run(&["map", "."]);
        project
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

fn has_edge(graph: &Value, kind: &str, from_file: &str, to_file: &str) -> bool {
    graph["edges"].as_array().unwrap().iter().any(|edge| {
        edge["kind"] == kind && edge["from_file"] == from_file && edge["to_file"] == to_file
    })
}

const BUNDLER_TSCONFIG: &str = r#"{"compilerOptions":{"moduleResolution":"bundler","allowImportingTsExtensions":true,"noEmit":true}}"#;

#[test]
fn extension_replacement_ac_6_bundler_relative_import_reaches_the_sibling() {
    crate::test_process::run_test(None, || {
        let project = Project::new(&[
            ("tsconfig.json", BUNDLER_TSCONFIG),
            (
                "src/use.ts",
                "import { render } from \"./comp.ts\";\nrender();\n",
            ),
            ("src/comp.tsx", "export function render() { return 1; }\n"),
        ]);
        let graph = project.graph();
        assert!(
            has_edge(&graph, "import", "src/use.ts", "src/comp.tsx"),
            "{:?}",
            graph["edges"]
        );
        assert!(
            has_edge(&graph, "call", "src/use.ts", "src/comp.tsx"),
            "{:?}",
            graph["edges"]
        );
        let unresolved = graph["unresolved_imports"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert!(
            !unresolved
                .iter()
                .any(|entry| entry["from_file"] == "src/use.ts"),
            "{unresolved:?}"
        );
    })
}

#[test]
fn extension_replacement_ac_6_node16_relative_import_reaches_the_javascript_twin() {
    crate::test_process::run_test(None, || {
        let project = Project::new(&[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"moduleResolution":"node16"}}"#,
            ),
            (
                "src/main.mts",
                "import { helper } from \"./util.mts\";\nhelper();\n",
            ),
            ("src/util.mjs", "export function helper() { return 1; }\n"),
        ]);
        let graph = project.graph();
        assert!(
            has_edge(&graph, "import", "src/main.mts", "src/util.mjs"),
            "{:?}",
            graph["edges"]
        );
        assert!(
            has_edge(&graph, "call", "src/main.mts", "src/util.mjs"),
            "{:?}",
            graph["edges"]
        );
    })
}

#[test]
fn extension_replacement_ac_6_a_map_target_miss_reports_target_not_indexed() {
    crate::test_process::run_test(None, || {
        let project = Project::new(&[
            ("tsconfig.json", BUNDLER_TSCONFIG),
            (
                "package.json",
                r#"{"type":"module","workspaces":["packages/*"]}"#,
            ),
            (
                "packages/lib/package.json",
                r#"{"name":"lib","type":"module","exports":"./src/index.ts"}"#,
            ),
            (
                "packages/lib/src/index.tsx",
                "export function run() { return 1; }\n",
            ),
            ("src/main.ts", "import { run } from \"lib\";\nrun();\n"),
        ]);
        let graph = project.graph();
        assert!(
            !graph["edges"]
                .as_array()
                .unwrap()
                .iter()
                .any(|edge| edge["kind"] == "import" && edge["from_file"] == "src/main.ts"),
            "{:?}",
            graph["edges"]
        );
        let unresolved = graph["unresolved_imports"].as_array().unwrap();
        let entries: Vec<&Value> = unresolved
            .iter()
            .filter(|entry| entry["from_file"] == "src/main.ts")
            .collect();
        assert_eq!(entries.len(), 1, "{unresolved:?}");
        assert_eq!(entries[0]["target"], "lib", "{unresolved:?}");
        assert_eq!(entries[0]["reason"], "target-not-indexed", "{unresolved:?}");
        assert_eq!(
            graph["stats"]["ts"]["unresolved_import_reasons"]["target-not-indexed"], 1,
            "{}",
            graph["stats"]["ts"]
        );
    })
}
