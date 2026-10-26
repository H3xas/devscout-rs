//! End-to-end ESM entries of workspace packages without `exports` through the binary.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Project {
    root: PathBuf,
    repo: PathBuf,
    home: PathBuf,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = env::temp_dir().join(format!(
            "devscout-esm-package-entries-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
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
        let output = Command::new(env!("CARGO_BIN_EXE_devscout"))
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

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

const ROOT_INDEX: &str = "packages/pkg/index.ts";
const MAIN: &str = "packages/pkg/src/entry.ts";
const HELPER: &str = "packages/lib/src/helper.ts";

fn edge(graph: &Value, kind: &str, from: &str, to: &str) -> bool {
    graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .any(|edge| edge["kind"] == kind && edge["from_file"] == from && edge["to_file"] == to)
}

fn workspace() -> Project {
    Project::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"node16"}}"#,
        ),
        (
            "package.json",
            r#"{"type":"module","workspaces":["packages/*"]}"#,
        ),
        (
            "packages/pkg/package.json",
            r#"{"name":"pkg","type":"module","main":"./src/entry"}"#,
        ),
        (MAIN, "export function run() { return 1; }\n"),
        (ROOT_INDEX, "export function run() { return 2; }\n"),
        ("packages/lib/package.json", r#"{"name":"lib"}"#),
        (HELPER, "export function help() { return 3; }\n"),
        ("src/main.ts", "import { run } from \"pkg\";\nrun();\n"),
        (
            "src/legacy.cts",
            "const pkg = require(\"pkg\");\npkg.run();\n",
        ),
        (
            "src/bare.ts",
            "import { help } from \"lib/src/helper\";\nhelp();\n",
        ),
        (
            "src/written.ts",
            "import { help } from \"lib/src/helper.js\";\nhelp();\n",
        ),
    ])
}

#[test]
fn esm_package_entries_ac_6_module_main_without_extension_binds_the_root_index() {
    let graph = workspace().graph();
    for kind in ["import", "call"] {
        assert!(
            edge(&graph, kind, "src/main.ts", ROOT_INDEX),
            "{kind} {}",
            graph["edges"]
        );
        assert!(
            !edge(&graph, kind, "src/main.ts", MAIN),
            "{kind} {}",
            graph["edges"]
        );
    }
    assert!(
        edge(&graph, "import", "src/legacy.cts", MAIN),
        "{}",
        graph["edges"]
    );
}

#[test]
fn esm_package_entries_ac_6_extensionless_subpath_needs_an_extension() {
    let graph = workspace().graph();
    assert!(
        !graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|edge| edge["kind"] == "import" && edge["from_file"] == "src/bare.ts"),
        "{}",
        graph["edges"]
    );
    let unresolved = graph["unresolved_imports"].as_array().unwrap();
    let bare: Vec<&Value> = unresolved
        .iter()
        .filter(|entry| entry["from_file"] == "src/bare.ts")
        .collect();
    assert_eq!(bare.len(), 1, "{unresolved:?}");
    assert_eq!(bare[0]["from_line"], 1, "{unresolved:?}");
    assert_eq!(bare[0]["target"], "lib/src/helper", "{unresolved:?}");
    assert_eq!(
        bare[0]["reason"], "esm-extension-required",
        "{unresolved:?}"
    );
    assert_eq!(
        graph["stats"]["ts"]["unresolved_import_reasons"]["esm-extension-required"], 1,
        "{}",
        graph["stats"]["ts"]
    );
    for kind in ["import", "call"] {
        assert!(
            edge(&graph, kind, "src/written.ts", HELPER),
            "{kind} {}",
            graph["edges"]
        );
    }
}
