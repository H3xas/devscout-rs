//! End-to-end directory specifiers that end in `.` or `..` through the binary.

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
        let root = test_process::fresh_dir("devscout-dot-directories");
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

const SIBLING: &str = "src/utils.ts";
const INDEX: &str = "src/utils/index.ts";

fn edge(graph: &Value, kind: &str, from: &str, to: &str) -> bool {
    graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .any(|edge| edge["kind"] == kind && edge["from_file"] == from && edge["to_file"] == to)
}

fn utils(mode: &str, manifest: &str) -> Project {
    Project::new(&[
        (
            "tsconfig.json",
            &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
        ),
        ("package.json", manifest),
        (SIBLING, "export function helper() { return 1; }\n"),
        (INDEX, "export function helper() { return 2; }\n"),
        (
            "src/utils/a.ts",
            "import { helper } from \".\";\nhelper();\n",
        ),
        ("src/utils/b.ts", "export { helper } from \".\";\n"),
        (
            "src/utils/c.ts",
            "const utils = require(\".\");\nutils.helper();\n",
        ),
        (
            "src/use.ts",
            "import { helper } from \"./utils/b\";\nhelper();\n",
        ),
    ])
}

#[test]
fn dot_directories_ac_6_bundler_directory_import_binds_the_index() {
    crate::test_process::run_test(None, || {
        let graph = utils("bundler", "{}").graph();
        for from in ["src/utils/a.ts", "src/utils/b.ts", "src/utils/c.ts"] {
            assert!(
                edge(&graph, "import", from, INDEX),
                "{from} {}",
                graph["edges"]
            );
        }
        for from in ["src/utils/a.ts", "src/utils/c.ts", "src/use.ts"] {
            assert!(
                edge(&graph, "call", from, INDEX),
                "{from} {}",
                graph["edges"]
            );
        }
        assert!(
            !graph["edges"]
                .as_array()
                .unwrap()
                .iter()
                .any(|edge| edge["to_file"] == SIBLING),
            "{}",
            graph["edges"]
        );
    })
}

#[test]
fn dot_directories_ac_6_node16_esm_directory_import_gives_no_edge() {
    crate::test_process::run_test(None, || {
        let graph = utils("node16", r#"{"type":"module"}"#).graph();
        for to in [SIBLING, INDEX] {
            assert!(
                !edge(&graph, "import", "src/utils/a.ts", to),
                "{}",
                graph["edges"]
            );
            assert!(
                !edge(&graph, "call", "src/utils/a.ts", to),
                "{}",
                graph["edges"]
            );
        }
        let unresolved = graph["unresolved_imports"].as_array().unwrap();
        for from in ["src/utils/a.ts", "src/utils/b.ts"] {
            assert!(
                unresolved.iter().any(|entry| entry["from_file"] == from
                    && entry["from_line"] == 1
                    && entry["target"] == "."
                    && entry["reason"] == "directory-import-not-allowed"),
                "{from} {unresolved:?}"
            );
        }
        assert_eq!(
            graph["stats"]["ts"]["unresolved_import_reasons"]["directory-import-not-allowed"], 2,
            "{}",
            graph["stats"]["ts"]
        );
        assert!(
            edge(&graph, "import", "src/utils/c.ts", INDEX),
            "{}",
            graph["edges"]
        );
    })
}
