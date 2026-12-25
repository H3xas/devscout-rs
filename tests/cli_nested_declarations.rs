//! Nested JS/TS declarations and reference answers at the CLI boundary.

mod test_process;

use std::fs;
use std::path::Path;
use std::process::Output;

use serde_json::Value;

struct Fixture {
    base: test_process::TestPath,
    repo: test_process::TestPath,
    home: test_process::TestPath,
    map_output: String,
}

fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir_all(target).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            copy_tree(&path, &target.join(name));
        } else if name != "README.md" {
            fs::copy(path, target.join(name)).unwrap();
        }
    }
}

impl Fixture {
    fn build(source: &str) -> Self {
        let base = test_process::fresh_dir("scout-nested");
        let repo = base.join("repo");
        let home = base.join("home");
        fs::create_dir_all(&home).unwrap();
        copy_tree(&Path::new(env!("CARGO_MANIFEST_DIR")).join(source), &repo);
        let mut fixture = Self {
            base,
            repo,
            home,
            map_output: String::new(),
        };
        for args in [
            vec!["init", "-q"],
            vec!["config", "user.email", "fixture@example.com"],
            vec!["config", "user.name", "fixture"],
            vec!["add", "."],
            vec!["commit", "-q", "-s", "-m", "fixture"],
        ] {
            let result = test_process::git_command()
                .lease(&fixture.base)
                .args(args)
                .current_dir(&fixture.repo)
                .env("HOME", &fixture.home)
                .output()
                .unwrap();
            assert!(result.status.success(), "git: {result:?}");
        }
        fixture.ok(&["init", "--no-hooks", "--no-map"]);
        fixture.map_output = fixture.ok(&["map", "."]);
        fixture
    }

    fn run(&self, args: &[&str]) -> Output {
        test_process::devscout_command()
            .lease(&self.base)
            .args(args)
            .current_dir(&self.repo)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let result = self.run(args);
        assert!(
            result.status.success(),
            "{args:?}: {} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    }

    fn graph(&self) -> Value {
        serde_json::from_str(
            &fs::read_to_string(self.repo.join(".git/scout/index/graph/graph.json")).unwrap(),
        )
        .unwrap()
    }
}

fn fresh() -> Fixture {
    Fixture::build("fixtures/nested-declarations")
}

fn json_output(f: &Fixture, args: &[&str], code: i32) -> Value {
    let out = f.run(args);
    assert_eq!(
        out.status.code(),
        Some(code),
        "{args:?}: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn nested_declarations_ac_2_read_refs_select_canonical_and_ambiguous_paths() {
    test_process::run_test(None, || {
        let f = fresh();
        for verb in ["read", "refs"] {
            for seed in [
                "UploadStep.createInitialData",
                "screen.tsx#UploadStep.createInitialData",
                "screen.tsx#createInitialData",
            ] {
                let out = json_output(&f, &[verb, seed, "--json"], 0);
                assert_eq!(out["id"], "screen.tsx#UploadStep.createInitialData");
            }
            for seed in ["Repeated.work", "screen.tsx#work"] {
                let out = f.run(&[verb, seed, "--json"]);
                assert!(!out.status.success());
                let body = String::from_utf8(out.stdout).unwrap();
                assert!(
                    body.contains("Repeated.work-1") && body.contains("Repeated.work-2"),
                    "{body}"
                );
            }
            for seed in ["screen.tsx#Repeated.work-1", "screen.tsx#Repeated.work-2"] {
                assert_eq!(json_output(&f, &[verb, seed, "--json"], 0)["id"], seed);
            }
        }
    });
}

#[test]
fn nested_declarations_ac_3_intake_edges_and_shared_read_tables() {
    test_process::run_test(None, || {
        let f = fresh();
        for verb in ["read", "refs"] {
            let data = json_output(&f, &[verb, "UploadStep.createInitialData", "--json"], 0);
            assert_eq!(data["inbound"]["call"]["total"], 2);
            let handler = json_output(&f, &[verb, "UploadStep.onDrop", "--json"], 0);
            assert_eq!(handler["inbound"]["value-use"]["total"], 3);
            assert_eq!(handler["referenceCoverage"], "partial");
        }
        let graph = f.graph();
        assert_eq!(graph["stats"]["edges_by_kind"]["value-use"], 4);
        assert_eq!(graph["stats"]["edges_by_kind"]["call"], 5);
    });
}

#[test]
fn nested_declarations_ac_7_graph_reload_and_query_occurrences() {
    test_process::run_test(None, || {
        let f = fresh();
        f.ok(&["map", "."]);
        let out = json_output(&f, &["refs", "UploadStep.onDrop", "--json"], 0);
        let rows = out["inbound"]["value-use"]["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["line"], 7);
        assert_eq!(rows[1]["line"], 7);
        assert_eq!(rows[2]["line"], 8);
        assert_eq!(rows[0]["occurrenceIndex"], 0);
        assert_eq!(rows[1]["occurrenceIndex"], 1);
        let export = f.ok(&["export"]);
        let dump = f.base.join("facts.ndjson");
        fs::write(&dump, &export).unwrap();
        let checked = test_process::clean_command("node")
            .lease(&f.base)
            .args([
                Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/fact-export/check.mjs"),
                std::path::PathBuf::from(dump.as_os_str()),
            ])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        assert!(
            checked.status.success(),
            "{} {}",
            String::from_utf8_lossy(&checked.stdout),
            String::from_utf8_lossy(&checked.stderr)
        );

        let edges: Vec<Value> = export
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .filter(|v: &Value| v["kind"] == "value-use")
            .collect();
        assert_eq!(edges.len(), 4);
    });
}

#[test]
fn nested_declarations_ac_9_partial_hit_empty_missing_and_picked_answers() {
    test_process::run_test(None, || {
        let f = fresh();
        for flags in [vec![], vec!["--compact"], vec!["--out"]] {
            let mut args = vec!["refs", "Unused"];
            args.extend(flags);
            let out = f.run(&args);
            assert_eq!(out.status.code(), Some(3));
            let body = String::from_utf8(out.stdout).unwrap();
            assert!(body.contains("reference coverage: partial"), "{body}");
            assert!(
                body.contains("no indexed references; this does not mean the symbol is unused."),
                "{body}"
            );
        }
        let empty = json_output(&f, &["refs", "Unused", "--json"], 3);
        assert_eq!(empty["status"], "resolved");
        assert_eq!(empty["outcome"], "zero-hit");
        assert_eq!(empty["referenceCoverage"], "partial");
        assert_eq!(
            empty["referenceCoverageNote"],
            "no indexed references; this does not mean the symbol is unused."
        );
        let missing = f.run(&["refs", "screen.tsx#absent", "--json"]);
        let missing: Value = serde_json::from_slice(&missing.stdout).unwrap();
        assert_eq!(missing["referenceCoverage"], "partial");
        assert_eq!(missing["outcome"], "fallback-advised");
        let ambiguous = f.run(&["refs", "screen.tsx#onDrop", "--json"]);
        let ambiguous: Value = serde_json::from_slice(&ambiguous.stdout).unwrap();
        assert_eq!(ambiguous["referenceCoverage"], "partial");
        for pick in ["1", "all"] {
            let selected = json_output(
                &f,
                &["refs", "screen.tsx#onDrop", "--pick", pick, "--json"],
                0,
            );
            assert_eq!(selected["referenceCoverage"], "partial");
            if pick == "all" {
                for section in selected["sections"].as_array().unwrap() {
                    assert_eq!(section["answer"]["referenceCoverage"], "partial");
                }
            }
        }
        assert_eq!(
            json_output(&f, &["read", "Unused", "--json"], 0)["outcome"],
            "hit"
        );
    });
}

#[test]
fn nested_declarations_ac_10_old_build_shape_and_broken_pairs_rebuild() {
    test_process::run_test(None, || {
        let f = fresh();
        let cold = f.graph();
        let dir = f.repo.join(".git/scout/index/graph");
        let cache = dir.join("fragments-v65.json");
        let index = dir.join("fragments-index-v65.json");
        let original_cache: Value = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
        let original_index: Value = serde_json::from_slice(&fs::read(&index).unwrap()).unwrap();
        let source = fs::metadata(f.repo.join("screen.tsx"))
            .unwrap()
            .modified()
            .unwrap();
        for mode in [
            "base",
            "missing-facts",
            "broken-binding",
            "unknown-kind",
            "wrong-line",
            "mismatch",
            "malformed",
            "missing-index",
        ] {
            let mut payload = original_cache.clone();
            let mut keys = original_index.clone();
            if mode == "base" {
                for header in [&mut payload, &mut keys] {
                    header["payload"] = 1.into();
                    header["build_identity"] =
                        "8e38bb78971ddac1f53c5ae95dd2265b1ffa99eaf3bcd179e71d433efcbafed6".into();
                }
            }
            if mode == "base" || mode == "missing-facts" {
                let fragment = &mut payload["entries"]["screen.tsx"]["fragment"];
                fragment.as_object_mut().unwrap().remove("lexical");
                fragment["defs"].as_array_mut().unwrap().retain(|d| {
                    ["Dropzone", "UploadStep", "Other", "Repeated"]
                        .contains(&d["name"].as_str().unwrap())
                });
                fragment["refs"].as_array_mut().unwrap().clear();
            }
            if mode == "broken-binding" {
                payload["entries"]["screen.tsx"]["fragment"]["lexical"]["referenceBindings"][0] =
                    99999.into();
            }
            if mode == "unknown-kind" {
                payload["entries"]["screen.tsx"]["fragment"]["refs"][0]["kind"] =
                    "unknown-kind".into();
            }
            if mode == "wrong-line" {
                payload["entries"]["screen.tsx"]["fragment"]["refs"][0]["line"] = 999.into();
            }
            if mode == "mismatch" {
                keys["build_identity"] = "0".repeat(64).into();
            }
            fs::write(&cache, serde_json::to_vec(&payload).unwrap()).unwrap();
            fs::write(&index, serde_json::to_vec(&keys).unwrap()).unwrap();
            if mode == "malformed" {
                fs::write(&cache, b"{").unwrap();
            }
            if mode == "missing-index" {
                fs::remove_file(&index).unwrap();
            }
            f.ok(&["map", "."]);
            let repaired: Value = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
            assert_eq!(
                repaired["entries"], original_cache["entries"],
                "{mode}: cache facts restored"
            );
            let actual = f.graph();
            assert_eq!(actual["defs"], cold["defs"], "{mode}");
            assert_eq!(actual["edges"], cold["edges"], "{mode}");
            assert_eq!(
                fs::metadata(f.repo.join("screen.tsx"))
                    .unwrap()
                    .modified()
                    .unwrap(),
                source
            );
            let rebuilt = fs::read(&cache).unwrap();
            let warm = f.ok(&["map", "."]);
            assert!(warm.contains("graph unchanged"), "{mode}: {warm}");
            assert_eq!(fs::read(&cache).unwrap(), rebuilt);
        }
    });
}

#[test]
fn nested_declarations_ac_11_public_contract_documents_both_edges_and_partial_coverage() {
    for text in [
        include_str!("../docs/reference/typescript-modules.md"),
        include_str!("../docs/explanation/resolution.md"),
    ] {
        assert!(text.contains("value-use"));
        assert!(text.contains("reference coverage: partial"));
        assert!(text.contains("createInitialData"));
    }
    assert!(include_str!("../docs/reference/json-output.md").contains("referenceCoverageNote"));
    assert!(include_str!("../docs/reference/fact-export.schema.json").contains("\"value-use\""));
}

#[test]
fn nested_declarations_ac_9_extension_and_mixed_language_candidate_coverage() {
    test_process::run_test(None, || {
        let f = fresh();
        for ext in ["ts", "mts", "cts", "tsx", "js", "jsx", "mjs", "cjs"] {
            fs::write(
                f.repo.join(format!("suffix.{ext}")),
                "function Top() { const nested = 1; }\n",
            )
            .unwrap();
        }
        fs::write(f.repo.join("mixed.ts"), "export function Shared() {}\n").unwrap();
        fs::write(
            f.repo.join("mixed.cs"),
            "namespace Model { public class Shared {} }\n",
        )
        .unwrap();
        f.ok(&["map", "."]);
        for ext in ["ts", "mts", "cts", "tsx", "js", "jsx", "mjs", "cjs"] {
            let id = format!("suffix.{ext}#Top.nested");
            assert_eq!(json_output(&f, &["read", &id, "--json"], 0)["id"], id);
            for flags in [vec!["--json"], vec!["--out", "--json"]] {
                let mut args = vec!["refs", id.as_str()];
                args.extend(flags);
                assert_eq!(json_output(&f, &args, 3)["referenceCoverage"], "partial");
            }
            let missing = format!("suffix.{ext}#absent");
            assert_eq!(
                json_output(&f, &["refs", &missing, "--json"], 3)["referenceCoverage"],
                "partial"
            );
        }
        let missing = json_output(&f, &["refs", "NoSuchSymbol", "--json"], 3);
        assert!(missing.get("referenceCoverage").is_none());
        let all = json_output(&f, &["refs", "Shared", "--pick", "all", "--json"], 0);
        assert_eq!(all["referenceCoverage"], "partial");
        let sections = all["sections"].as_array().unwrap();
        assert_eq!(sections.len(), 2);
        for section in sections {
            let answer = &section["answer"];
            if answer["id"].as_str().unwrap().contains('#') {
                assert_eq!(answer["referenceCoverage"], "partial");
                assert_eq!(answer["outcome"], "zero-hit");
            } else {
                assert!(answer.get("referenceCoverage").is_none());
                assert_eq!(answer["outcome"], "hit");
            }
        }
    });
}
