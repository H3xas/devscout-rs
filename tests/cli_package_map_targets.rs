//! End-to-end package-map target cases through the binary.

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
            "devscout-package-map-targets-{}-{}",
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

const DECOY: &str = "packages/lib/src/decoy.ts";
const CONTROL: &str = "packages/lib/src/impl.ts";

fn assert_lone_target(graph: &Value, line: u64) {
    let edges = graph["edges"].as_array().unwrap();
    assert!(
        !edges.iter().any(|edge| edge["kind"] == "import"
            && edge["from_file"] == "src/main.ts"
            && edge["target"] == "lib"),
        "{edges:?}"
    );
    assert!(
        !edges.iter().any(|edge| edge["kind"] == "call"
            && edge["from_file"] == "src/main.ts"
            && edge["to_file"] == DECOY),
        "{edges:?}"
    );
    assert!(
        edges.iter().any(|edge| edge["kind"] == "import"
            && edge["from_file"] == "src/main.ts"
            && edge["target"] == "lib/ok"
            && edge["to_file"] == CONTROL),
        "{edges:?}"
    );
    assert!(
        edges.iter().any(|edge| edge["kind"] == "call"
            && edge["from_file"] == "src/main.ts"
            && edge["to_file"] == CONTROL),
        "{edges:?}"
    );
    let unresolved = graph["unresolved_imports"].as_array().unwrap();
    assert!(
        unresolved
            .iter()
            .any(|entry| entry["from_file"] == "src/main.ts"
                && entry["from_line"] == line
                && entry["target"] == "lib"
                && entry["reason"] == "target-not-indexed"),
        "{unresolved:?}"
    );
    assert_eq!(
        graph["stats"]["ts"]["unresolved_import_reasons"]["target-not-indexed"], 1,
        "{}",
        graph["stats"]["ts"]
    );
}

const LIB_MANIFEST: &str = r#"{"name":"lib","exports":{".":"./src/decoy","./ok":"./src/impl.js"}}"#;
const ESM_LIB: &str =
    r#"{"name":"lib","type":"module","exports":{".":"./src/decoy","./ok":"./src/impl.js"}}"#;
const DECOY_SOURCE: &str = "export function run() { return 1; }\n";
const IMPL_SOURCE: &str = "export function run() { return 2; }\n";

#[test]
fn package_map_targets_ac_4_bundler_workspace_export_leaves_no_decoy_edge() {
    let project = Project::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"bundler"}}"#,
        ),
        (
            "package.json",
            r#"{"type":"module","workspaces":["packages/*"]}"#,
        ),
        ("packages/lib/package.json", ESM_LIB),
        (DECOY, DECOY_SOURCE),
        (CONTROL, IMPL_SOURCE),
        (
            "src/main.ts",
            "import { run } from \"lib\";\nimport { run as ok } from \"lib/ok\";\nrun();\nok();\n",
        ),
    ]);
    assert_lone_target(&project.graph(), 1);
}

#[test]
fn package_map_targets_ac_4_node16_commonjs_require_leaves_no_decoy_edge() {
    let project = Project::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"node16"}}"#,
        ),
        ("package.json", r#"{"workspaces":["packages/*"]}"#),
        ("packages/lib/package.json", LIB_MANIFEST),
        (DECOY, DECOY_SOURCE),
        (CONTROL, IMPL_SOURCE),
        (
            "src/main.ts",
            "const lib = require(\"lib\");\nconst ok = require(\"lib/ok\");\nlib.run();\nok.run();\n",
        ),
    ]);
    assert_lone_target(&project.graph(), 1);
}

#[test]
fn package_map_targets_ac_4_node16_esm_workspace_export_leaves_no_decoy_edge() {
    let project = Project::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"node16"}}"#,
        ),
        (
            "package.json",
            r#"{"type":"module","workspaces":["packages/*"]}"#,
        ),
        ("packages/lib/package.json", ESM_LIB),
        (DECOY, DECOY_SOURCE),
        (CONTROL, IMPL_SOURCE),
        (
            "src/main.ts",
            "import { run } from \"lib\";\nimport { run as ok } from \"lib/ok\";\nrun();\nok();\n",
        ),
    ]);
    assert_lone_target(&project.graph(), 1);
}
