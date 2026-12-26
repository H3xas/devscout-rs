//! File-scope TypeScript and JavaScript declaration behavior at the CLI boundary.

mod test_process;

use std::fs;
use std::path::Path;
use std::process::Output;

use serde_json::{json, Value};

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
        let base = test_process::fresh_dir("scout-file-scope");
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
            result.status.success()
                || (args.first() == Some(&"refs")
                    && result.status.code() == Some(3)
                    && String::from_utf8_lossy(&result.stdout).contains(
                        "no indexed references; this does not mean the symbol is unused."
                    )),
            "{args:?}: {} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    }

    fn graph(&self) -> Value {
        serde_json::from_str(
            &fs::read_to_string(self.repo.join(".scout/graph/graph.json")).unwrap(),
        )
        .unwrap()
    }

    fn manifest(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.repo.join(".scout/manifest.json")).unwrap())
            .unwrap()
    }
}

fn fresh(name: &str) -> Fixture {
    Fixture::build(&format!("fixtures/file-scope-defs/{name}"))
}

fn def<'a>(graph: &'a Value, id: &str) -> &'a Value {
    graph["defs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id)
        .unwrap_or_else(|| panic!("missing {id}"))
}

fn baseline(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("fixtures/file-scope-defs/baseline/{name}.json"));
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn file_scope_defs_ac_1_program_declaration_kinds_and_lines() {
    crate::test_process::run_test(None, || {
        let graph = fresh("kinds").graph();
        for (id, kind, line) in [
            ("kinds.ts#plain", "function", 1),
            ("kinds.ts#generated", "function", 2),
            ("kinds.ts#PlainClass", "class", 3),
            ("kinds.ts#AbstractClass", "class", 4),
            ("kinds.ts#PlainInterface", "interface", 5),
            ("kinds.ts#PlainType", "type", 6),
            ("kinds.ts#PlainEnum", "enum", 7),
            ("kinds.ts#alpha", "const", 8),
            ("kinds.ts#beta", "const", 8),
            ("kinds.ts#renamed", "const", 8),
            ("kinds.ts#delta", "const", 9),
            ("kinds.ts#epsilon", "const", 10),
            ("kinds.ts#kept", "const", 11),
            ("kinds.ts#dynamic", "const", 12),
            ("kinds.js#plainJs", "function", 1),
            ("kinds.js#renamedJs", "const", 4),
        ] {
            let row = def(&graph, id);
            assert_eq!(row["kind"], kind, "{id}");
            assert_eq!(row["line"], line, "{id}");
            assert!(row["endLine"].as_u64().unwrap() >= line, "{id}");
            assert_eq!(row["local"], true, "{id}");
        }
        for id in ["kinds.ts#imported", "kinds.js#requiredJs"] {
            assert!(!graph["defs"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["id"] == id));
        }
    })
}

#[test]
fn file_scope_defs_ac_2_direct_assigned_nested_and_excluded_iifes() {
    crate::test_process::run_test(None, || {
        let graph = fresh("iife").graph();
        for name in [
            "normal",
            "insideCall",
            "arrowed",
            "asyncNormal",
            "asyncArrow",
            "assigned",
            "initialised",
            "nested",
        ] {
            assert_eq!(def(&graph, &format!("forms.js#{name}"))["local"], true);
        }
        for name in ["tsNormal", "tsArrow", "tsInitialised"] {
            assert_eq!(def(&graph, &format!("forms.ts#{name}"))["local"], true);
        }
        assert_eq!(def(&graph, "forms.js#Holder")["local"], true);
        assert_eq!(def(&graph, "forms.js#programFirst")["line"], 1);
        for (id, line) in [
            ("ordinary.hiddenInFunction", 10),
            ("hiddenInBlock", 11),
            ("Outer.hiddenInMethod", 12),
            ("hiddenInCall", 13),
            ("hiddenInUnary", 14),
            ("hiddenInArgument", 15),
        ] {
            let d = def(&graph, &format!("forms.js#{id}"));
            assert_eq!(d["local"], true);
            assert_eq!(d["line"], line);
        }
        assert!(graph["defs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["name"] != "boundInside"));
    })
}

#[test]
fn file_scope_defs_ac_3_same_file_call_jsx_dispatch_and_queries() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("refs");
        let graph = fixture.graph();
        assert_eq!(def(&graph, "main.tsx#localObject")["local"], true);
        assert!(!graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["to"] == "main.tsx#localObject"));
        assert_eq!(graph["stats"]["ts"]["unresolved_ref_count"], 0);
        for (kind, target) in [
            ("call", "main.tsx#localAction"),
            ("call", "main.tsx#LocalWidget"),
            ("jsx-use", "main.tsx#LocalWidget"),
            ("jsx-use", "main.jsx#LocalBanner"),
            ("dispatch", "main.tsx#localAction"),
        ] {
            assert!(
                graph["edges"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|e| e["kind"] == kind
                        && e["to"] == target
                        && e["from_file"] == target.split('#').next().unwrap()),
                "{kind} {target}"
            );
        }
        assert!(fixture
            .ok(&["read", "main.tsx#localAction"])
            .contains("def: main.tsx:1-1"));
        assert!(fixture
            .ok(&["refs", "main.tsx#localAction"])
            .contains("dispatch"));
    })
}

#[test]
fn file_scope_defs_ac_4_imports_never_bind_local_defs() {
    crate::test_process::run_test(None, || {
        let graph = fresh("cross").graph();
        let old = baseline("cross");
        // The default import of a file-local declaration is the one supported
        // binding, so exactly one reference stops being unresolved.
        assert_eq!(
            graph["stats"]["ts"]["unresolved_ref_count"],
            old["tsStats"]["unresolved_ref_count"].as_u64().unwrap() - 1
        );
        assert_eq!(
            graph["stats"]["ts"]["external_import_count"],
            old["tsStats"]["external_import_count"]
        );
        let local = "source.ts#hidden";
        let mut default_uses = 0;
        for edge in graph["edges"].as_array().unwrap() {
            if edge["to"] == local && edge["from_file"] != "source.ts" {
                assert_eq!(edge["kind"], "call", "{edge}");
                assert_eq!(edge["from_file"], "consumer.ts", "{edge}");
                assert_eq!(edge["from_line"], 4, "{edge}");
                default_uses += 1;
            }
            if edge["kind"] == "import" {
                let binds = edge["bound_defs"]
                    .as_array()
                    .is_some_and(|ids| ids.iter().any(|id| id == local));
                if binds {
                    assert_eq!(edge["from_file"], "consumer.ts", "{edge}");
                    assert_eq!(edge["from_line"], 2, "{edge}");
                    assert_eq!(edge["bound_defs"], json!([local]), "{edge}");
                }
            }
        }
        assert_eq!(default_uses, 1);
    })
}

#[test]
fn file_scope_defs_ac_5_exported_rows_edges_and_purposes_match_base() {
    crate::test_process::run_test(None, || {
        let roots = [
            ("conformance-typescript", "fixtures/conformance/typescript"),
            ("ts-query-edges", "fixtures/ts-query-edges"),
            ("ts-resolution", "fixtures/ts-resolution"),
            ("module-extensions", "fixtures/module-extensions"),
            ("ts-grammar", "fixtures/ts-grammar"),
            ("mixed", "fixtures/file-scope-defs/mixed"),
            ("cross", "fixtures/file-scope-defs/cross"),
            ("cjs-barrel", "fixtures/file-scope-defs/cjs-barrel"),
            (
                "require-exports",
                "fixtures/file-scope-defs/require-exports",
            ),
            ("ties", "fixtures/file-scope-defs/ties"),
        ];
        for (name, path) in roots {
            let fixture = Fixture::build(path);
            let graph = fixture.graph();
            let old = baseline(name);
            let exported: Vec<Value> = graph["defs"].as_array().unwrap().iter().filter(|d| d.get("local").is_none())
            .map(|d| json!({"id": d["id"], "name": d["name"], "namespace": d["namespace"], "kind": d["kind"], "file": d["file"], "line": d["line"], "endLine": d["endLine"]})).collect();
            assert_eq!(
                exported,
                *old["defs"].as_array().unwrap(),
                "{name} exported defs"
            );
            let mut edges = graph["edges"].as_array().unwrap().clone();
            for edge in old["edges"].as_array().unwrap() {
                // The one edge the default-import binding changes: `consumer.ts`
                // now binds `source.ts#hidden` through its default import.
                let replaced = name == "cross"
                    && edge["kind"] == "import"
                    && edge["from_file"] == "consumer.ts"
                    && edge["from_line"] == 2;
                if replaced {
                    let i = edges
                        .iter()
                        .position(|candidate| {
                            candidate["kind"] == "import"
                                && candidate["from_file"] == "consumer.ts"
                                && candidate["from_line"] == 2
                                && candidate["to_file"] == "source.ts"
                        })
                        .unwrap_or_else(|| panic!("{name} missing the default-import edge"));
                    assert_eq!(
                        edges[i]["bound_defs"],
                        json!(["source.ts#hidden"]),
                        "{name}"
                    );
                    edges.remove(i);
                    continue;
                }
                let i = edges
                    .iter()
                    .position(|candidate| candidate == edge)
                    .unwrap_or_else(|| panic!("{name} missing edge {edge}"));
                edges.remove(i);
            }
            assert!(
                edges.iter().all(|e| e["kind"] == "value-use"
                    || e["to"].as_str().is_some_and(|id| graph["defs"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|d| d["id"] == id && d["local"] == true))),
                "{name} unexpected added edges: {edges:?}"
            );
            assert_eq!(
                graph["stats"]["ts"]["unresolved_ref_count"],
                old["tsStats"]["unresolved_ref_count"].as_u64().unwrap()
                    - u64::from(name == "cross")
                    + u64::from(name == "cjs-barrel"),
                "{name}"
            );
            assert_eq!(
                graph["stats"]["ts"]["external_import_count"],
                old["tsStats"]["external_import_count"],
                "{name}"
            );
            let manifest = fixture.manifest();
            for (file, entry) in old["manifest"].as_object().unwrap() {
                assert_eq!(
                    manifest["entries"][file]["purpose"], entry["purpose"],
                    "{name} {file}"
                );
                assert_eq!(
                    manifest["entries"][file]["source"], entry["source"],
                    "{name} {file}"
                );
            }
        }
    })
}

/// The `bound_defs` of the one `import` edge at `from:line -> to`. An edge
/// that binds nothing carries no `bound_defs` key.
fn bound_defs(graph: &Value, from: &str, line: u64, to: &str) -> Vec<String> {
    let edges: Vec<&Value> = graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| {
            e["kind"] == "import"
                && e["from_file"] == from
                && e["from_line"] == line
                && e["to_file"] == to
        })
        .collect();
    assert_eq!(edges.len(), 1, "one import edge {from}:{line} -> {to}");
    edges[0]
        .get("bound_defs")
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .map(|id| id.as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn edge_count(graph: &Value, kind: &str, from: &str, line: u64, to: &str) -> usize {
    graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| {
            e["kind"] == kind && e["from_file"] == from && e["from_line"] == line && e["to"] == to
        })
        .count()
}

fn ids(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn default_import_local_ac_1_statement_form_binds_the_def() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("components");
        let graph = fixture.graph();
        let refs = fixture.ok(&["refs", "AnchorButton"]);
        assert!(refs.contains("dock.tsx:2  import"), "{refs}");
        assert!(refs.contains("dock.tsx:10  jsx-use"), "{refs}");
        assert_eq!(
            bound_defs(&graph, "dock.tsx", 2, "anchorButton.tsx"),
            ids(&["anchorButton.tsx#AnchorButton"])
        );
        assert_eq!(
            def(&graph, "anchorButton.tsx#AnchorButton"),
            &json!({
                "id": "anchorButton.tsx#AnchorButton",
                "name": "AnchorButton",
                "namespace": "",
                "kind": "const",
                "file": "anchorButton.tsx",
                "line": 5,
                "methods": [],
                "endLine": 7,
                "local": true
            })
        );

        let fixture = fresh("default-imports");
        let graph = fixture.graph();
        assert_eq!(
            def(&graph, "spinner.js#spinWheel"),
            &json!({
                "id": "spinner.js#spinWheel",
                "name": "spinWheel",
                "namespace": "",
                "kind": "function",
                "file": "spinner.js",
                "line": 1,
                "methods": [],
                "endLine": 3,
                "local": true
            })
        );
        assert_eq!(
            bound_defs(&graph, "reader.js", 1, "spinner.js"),
            ids(&["spinner.js#spinWheel"])
        );
        assert_eq!(
            edge_count(&graph, "call", "reader.js", 5, "spinner.js#spinWheel"),
            1
        );
        let refs = fixture.ok(&["refs", "spinWheel"]);
        assert!(refs.contains("reader.js:1  import"), "{refs}");
        assert!(refs.contains("reader.js:5  call"), "{refs}");
    })
}

#[test]
fn default_import_local_ac_2_clause_form_binds_the_def() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("default-imports");
        let graph = fixture.graph();
        assert_eq!(
            def(&graph, "dial.ts#dialReading"),
            &json!({
                "id": "dial.ts#dialReading",
                "name": "dialReading",
                "namespace": "",
                "kind": "function",
                "file": "dial.ts",
                "line": 1,
                "methods": [],
                "endLine": 3
            })
        );
        assert_eq!(
            bound_defs(&graph, "reader.js", 2, "dial.ts"),
            ids(&["dial.ts#dialReading"])
        );
        assert_eq!(
            edge_count(&graph, "call", "reader.js", 5, "dial.ts#dialReading"),
            1
        );
        let refs = fixture.ok(&["refs", "dialReading"]);
        assert!(refs.contains("reader.js:2  import"), "{refs}");
        assert!(refs.contains("reader.js:5  call"), "{refs}");
    })
}

#[test]
fn default_import_local_ac_3_barrels_and_namespace_members_reach_the_def() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("default-imports");
        let graph = fixture.graph();
        let spinner = "spinner.js#spinWheel";
        let dial = "dial.ts#dialReading";
        assert_eq!(
            bound_defs(&graph, "barrel-default.js", 1, "spinner.js"),
            ids(&[spinner])
        );
        assert_eq!(
            bound_defs(&graph, "barrel-consumer.ts", 1, "spinner.js"),
            ids(&[spinner])
        );
        assert_eq!(
            bound_defs(&graph, "barrel-bare.js", 1, "dial.ts"),
            ids(&[dial])
        );
        assert_eq!(
            bound_defs(&graph, "barrel-consumer.ts", 2, "dial.ts"),
            ids(&[dial])
        );
        for target in [spinner, dial] {
            assert_eq!(
                edge_count(&graph, "call", "barrel-consumer.ts", 5, target),
                1
            );
            assert_eq!(edge_count(&graph, "call", "namespace.js", 5, target), 1);
        }
    })
}

#[test]
fn default_import_local_ac_4_access_by_the_local_name_stays_file_private() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("default-imports");
        let graph = fixture.graph();
        let local = "spinner.js#spinWheel";
        for edge in graph["edges"].as_array().unwrap() {
            if edge["from_file"] == "private-reader.js" || edge["from_file"] == "private-barrel.js"
            {
                assert_ne!(edge["to"], local, "{edge}");
                assert!(!edge["bound_defs"]
                    .as_array()
                    .is_some_and(|ids| ids.iter().any(|id| id == local)));
            }
        }
        let refs = fixture.ok(&["refs", "spinWheel"]);
        assert!(!refs.contains("private-reader.js"), "{refs}");

        let fixture = fresh("components");
        let graph = fixture.graph();
        assert_eq!(def(&graph, "tideChart.tsx#TideChart")["local"], true);
        for edge in graph["edges"].as_array().unwrap() {
            assert_ne!(edge["to"], "tideChart.tsx#TideChart", "{edge}");
        }
        let refs = fixture.ok(&["refs", "TideChart"]);
        assert!(refs.contains("0 inbound"), "{refs}");
        assert!(!refs.contains("dock.tsx"), "{refs}");
    })
}

#[test]
fn default_import_local_ac_6_unchanged_index_gains_the_binding_on_its_next_map() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("default-imports");
        let dir = fixture.repo.join(".scout/graph");
        fs::rename(
            dir.join("fragments-v66.json"),
            dir.join("fragments-v43.json"),
        )
        .unwrap();
        fs::rename(
            dir.join("fragments-index-v66.json"),
            dir.join("fragments-index-v43.json"),
        )
        .unwrap();
        fixture.ok(&["map", "."]);
        assert!(dir.join("fragments-v66.json").exists());
        assert!(dir.join("fragments-index-v66.json").exists());
        assert!(!dir.join("fragments-v43.json").exists());
        assert!(!dir.join("fragments-index-v43.json").exists());
        let cache = fs::read_to_string(dir.join("fragments-v66.json")).unwrap();
        assert!(cache.contains("\"default\":\"dialReading\""), "{cache}");
        let graph = fixture.graph();
        assert_eq!(
            bound_defs(&graph, "reader.js", 2, "dial.ts"),
            ids(&["dial.ts#dialReading"])
        );
        assert_eq!(
            edge_count(&graph, "call", "reader.js", 5, "dial.ts#dialReading"),
            1
        );
    })
}

#[test]
fn file_scope_defs_ac_6_exported_preference_and_local_ambiguity() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("ties");
        assert!(fixture.ok(&["read", "same"]).starts_with("a.ts#same"));
        assert!(fixture.ok(&["refs", "same"]).starts_with("a.ts#same"));
        assert!(fixture
            .ok(&["tests", "same"])
            .starts_with("tests for a.ts#same"));
        assert!(String::from_utf8(fixture.run(&["impact", "same"]).stdout)
            .unwrap()
            .contains("seed files: a.ts"));
        assert!(fixture
            .ok(&["find", "same"])
            .contains("next: devscout read 'a.ts#same'"));
        assert!(fixture.ok(&["read", "config"]).starts_with("a.ts#Config"));
        assert!(fixture.ok(&["read", "b.ts#same"]).starts_with("b.ts#same"));
        assert!(fixture
            .ok(&["read", "sub/deep.ts#deepLocal"])
            .starts_with("sub/deep.ts#deepLocal"));
        let impact = fixture.run(&["impact", "sub/deep.ts#deepLocal"]);
        assert!(String::from_utf8(impact.stdout)
            .unwrap()
            .contains("seed files: sub/deep.ts"));
        assert!(fixture
            .ok(&["tests", "Save"])
            .starts_with("tests for Demo.Widget"));
        let prior = baseline("ties");
        for (verb, query) in [("read", "config"), ("tests", "Save"), ("impact", "Save")] {
            let result = fixture.run(&[verb, query]);
            let recorded = &prior["queries"][format!("{verb} {query}")];
            assert_eq!(
                result.status.code(),
                recorded["exit"].as_i64().map(|n| n as i32)
            );
            assert_eq!(
                String::from_utf8(result.stdout).unwrap().lines().next(),
                recorded["stdout"].as_str().unwrap().lines().next()
            );
        }
        for (verb, query, ids) in [
            ("read", "many", ["a.ts#many", "b.ts#many", "c.ts#many"]),
            ("read", "alone", ["b.ts#alone", "c.ts#alone", ""]),
        ] {
            let result = fixture.run(&[verb, query]);
            assert_eq!(result.status.code(), Some(1), "{verb} {query}");
            let out = String::from_utf8(result.stdout).unwrap();
            for id in ids.into_iter().filter(|id| !id.is_empty()) {
                assert!(out.contains(id), "{out}");
            }
        }
        let member = fixture.run(&["read", "Save"]);
        assert!(String::from_utf8(member.stdout)
            .unwrap()
            .starts_with("Demo.Widget.Save"));
    })
}

#[test]
fn file_scope_defs_ac_7_find_declaration_rows_and_graph_names() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("mixed");
        let graph = fixture.graph();
        for d in graph["defs"].as_array().unwrap() {
            let matching: Vec<&Value> = graph["names"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|n| {
                    n["name"] == d["name"] && n["file"] == d["file"] && n["line"] == d["line"]
                })
                .collect();
            assert_eq!(matching.len(), 1, "{d}");
            assert!(matching[0].get("owner").is_none());
        }
        let local = fixture.ok(&["find", "localFn"]);
        assert!(local.contains("main.js:2"));
        let public = fixture.ok(&["find", "publicFn"]);
        let declaration = public.find("main.js:1  export function publicFn").unwrap();
        let manifest = public.find("main.js:1:").unwrap();
        assert!(declaration < manifest, "{public}");
    })
}

#[test]
fn file_scope_defs_ac_8_prior_cache_generation_reextracts() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("mixed");
        let dir = fixture.repo.join(".scout/graph");
        fs::rename(
            dir.join("fragments-v66.json"),
            dir.join("fragments-v33.json"),
        )
        .unwrap();
        fs::rename(
            dir.join("fragments-index-v66.json"),
            dir.join("fragments-index-v33.json"),
        )
        .unwrap();
        fixture.ok(&["map", "."]);
        assert!(dir.join("fragments-v66.json").exists());
        assert!(dir.join("fragments-index-v66.json").exists());
        assert!(!dir.join("fragments-v33.json").exists());
        assert!(!dir.join("fragments-index-v33.json").exists());
        assert_eq!(def(&fixture.graph(), "main.js#localFn")["local"], true);
    })
}

#[test]
fn file_scope_defs_ac_8_invalid_local_cache_value_reextracts() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("mixed");
        let cache = fixture.repo.join(".scout/graph/fragments-v66.json");
        let text = fs::read_to_string(&cache).unwrap();
        assert!(text.contains("\"local\":true"));
        fs::write(
            &cache,
            text.replacen("\"local\":true", "\"local\":\"yes\"", 1),
        )
        .unwrap();
        fixture.ok(&["map", "."]);
        assert_eq!(def(&fixture.graph(), "main.js#localFn")["local"], true);
        assert!(fs::read_to_string(cache)
            .unwrap()
            .contains("\"local\":true"));
    })
}

fn component_cases() -> [(
    &'static str,
    &'static str,
    &'static str,
    usize,
    &'static str,
); 4] {
    [
        (
            "TideChart",
            "tideChart.tsx",
            "tideChart.tsx#TideChart",
            12,
            "class TideChart extends",
        ),
        (
            "AnchorButton",
            "anchorButton.tsx",
            "anchorButton.tsx#AnchorButton",
            5,
            "const AnchorButton =",
        ),
        (
            "BuoyBadge",
            "buoyBadge.tsx",
            "buoyBadge.tsx#BuoyBadge",
            1,
            "export default function BuoyBadge",
        ),
        (
            "HarborBanner",
            "harborBanner.tsx",
            "harborBanner.tsx#HarborBanner",
            1,
            "export const HarborBanner",
        ),
    ]
}

fn assert_bare_read(fixture: &Fixture, name: &str, file: &str, id: &str, line: usize) {
    let out = fixture.ok(&["read", name]);
    assert!(out.starts_with(id), "{name}: {out}");
    assert!(
        out.contains(&format!("def: {file}:{line}-")),
        "{name}: {out}"
    );
    assert!(!out.contains("no symbol matches"), "{name}: {out}");
}

#[test]
fn tsx_component_lookups_ac_1_file_local_components_resolve_by_bare_name() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("components");
        let graph = fixture.graph();
        for (name, file, id, line, _) in component_cases().into_iter().take(2) {
            assert_eq!(def(&graph, id)["local"], true, "{id}");
            assert_bare_read(&fixture, name, file, id, line);
        }
    })
}

#[test]
fn tsx_component_lookups_ac_2_exported_components_resolve_by_bare_name() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("components");
        let graph = fixture.graph();
        for (name, file, id, line, _) in component_cases().into_iter().skip(2) {
            assert!(def(&graph, id).get("local").is_none(), "{id}");
            assert_bare_read(&fixture, name, file, id, line);
        }
    })
}

#[test]
fn tsx_component_lookups_ac_3_file_component_form_resolves() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("components");
        for (name, _, id, _, _) in component_cases() {
            for query in [id, name] {
                let out = fixture.ok(&["refs", query]);
                assert!(out.starts_with(id), "{query}: {out}");
                assert!(!out.contains("no symbol matches"), "{query}: {out}");
            }
            let out = fixture.ok(&["read", id]);
            assert!(out.starts_with(id), "{id}: {out}");
            assert!(!out.contains("no symbol matches"), "{id}: {out}");
        }
    })
}

#[test]
fn tsx_component_lookups_ac_4_find_prints_declaration_rows() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("components");
        for (name, file, _, line, source) in component_cases() {
            let out = fixture.ok(&["find", name]);
            assert!(
                out.contains(&format!("{file}:{line}  {source}")),
                "{name}: {out}"
            );
        }
    })
}

#[test]
fn file_scope_defs_ac_9_userscript_wrappers_map_to_local_defs() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("userscript");
        assert!(
            fixture.map_output.contains("3 defs"),
            "{}",
            fixture.map_output
        );
        let graph = fixture.graph();
        assert_eq!(def(&graph, "one.js#issueToken")["local"], true);
        assert!(graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["to"] == "one.js#issueToken" && e["kind"] == "call"));
        assert!(fixture
            .ok(&["read", "one.js#issueToken"])
            .contains("def: one.js:4-4"));
    })
}

#[test]
fn file_scope_defs_ac_10_public_docs_disclose_scope_and_resolution() {
    crate::test_process::run_test(None, || {
        for text in [
            include_str!("../README.md"),
            include_str!("../docs/explanation/resolution.md"),
            include_str!("../docs/limitations.md"),
            include_str!("../CHANGELOG.md"),
        ] {
            let text = text.to_lowercase();
            assert!(text.contains("iife"));
            assert!(text.contains("file-scope") || text.contains("file scope"));
        }
    })
}

/// A projection of the parts of a graph a corrected extraction must reproduce
/// exactly: every definition's identity and span, and every edge's endpoints.
fn graph_projection(graph: &Value) -> Value {
    let mut defs: Vec<Value> = graph["defs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| json!({"id": d["id"], "kind": d["kind"], "line": d["line"], "endLine": d["endLine"], "local": d["local"]}))
        .collect();
    defs.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    let mut edges: Vec<Value> = graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| json!({"kind": e["kind"], "from_file": e["from_file"], "from_line": e["from_line"], "to": e["to"], "to_file": e["to_file"]}))
        .collect();
    edges.sort_by_key(|e| serde_json::to_string(e).unwrap());
    json!({"defs": defs, "edges": edges})
}

#[test]
fn iife_require_shadow_ac_1_recovered_definition_has_its_own_span() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("iife-require-shadow");
        let graph = fixture.graph();
        for (id, line) in [
            ("s.js#helper", 7_u64),
            ("concrete-first.js#helper", 2),
            ("same-line.js#helper", 1),
            ("nested.js#helper", 9),
            ("nested-concrete.js#helper", 5),
            ("program.js#helper", 1),
        ] {
            let d = def(&graph, id);
            assert_eq!(d["kind"], "function", "{id}");
            assert_eq!(d["line"], line, "{id}");
            assert_eq!(d["endLine"], line, "{id}");
            assert_eq!(d["local"], true, "{id}");
        }
        let helpers = graph["defs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["name"] == "helper")
            .count();
        assert_eq!(helpers, 6, "one concrete definition per file");
    })
}

#[test]
fn iife_require_shadow_ac_2_require_bound_calls_never_reach_the_definition() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("iife-require-shadow");
        let graph = fixture.graph();
        for (file, line) in [
            ("s.js", 8_u64),
            ("concrete-first.js", 3),
            ("same-line.js", 1),
            ("nested.js", 10),
        ] {
            let to = format!("{file}#helper");
            assert_eq!(edge_count(&graph, "call", file, line, &to), 1, "{file}");
        }
        for (file, line) in [("s.js", 3_u64), ("concrete-first.js", 8), ("nested.js", 4)] {
            let to = format!("{file}#helper");
            assert_eq!(edge_count(&graph, "call", file, line, &to), 0, "{file}");
        }
        let same_line: Vec<&Value> = graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| {
                e["kind"] == "call"
                    && e["from_file"] == "same-line.js"
                    && e["from_line"] == 1
                    && e["to"] == "same-line.js#helper"
            })
            .collect();
        assert_eq!(same_line.len(), 1, "one call, not both same-line calls");

        let imports: Vec<&Value> = graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "import")
            .collect();
        assert_eq!(
            imports.len(),
            2,
            "only the consumer's own imports: {imports:?}"
        );
        assert!(imports.iter().all(|e| e["from_file"] == "consumer.js"));
        assert!(program_counter_call_is_absent(&graph));
    })
}

fn program_counter_call_is_absent(graph: &Value) -> bool {
    graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| !(e["from_file"] == "program.js" && e["to"] == "program.js#helper"))
}

#[test]
fn iife_require_shadow_ac_3_program_and_export_controls_hold() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("iife-require-shadow");
        let graph = fixture.graph();
        assert_eq!(def(&graph, "program.js#helper")["line"], 1);

        let iife = fresh("iife");
        let graph = iife.graph();
        assert!(graph["defs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["name"] != "boundInside"));
        assert_eq!(def(&graph, "forms.js#programFirst")["local"], true);

        let exports = fresh("require-exports");
        let graph = exports.graph();
        let exported: Vec<String> = graph["defs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d.get("local").is_none())
            .map(|d| d["name"].as_str().unwrap().to_string())
            .collect();
        assert!(!exported.is_empty(), "exported require rows stay exported");
    })
}

#[test]
fn iife_require_shadow_ac_4_queries_expose_the_recovered_local() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("iife-require-shadow");
        let found = fixture.ok(&["find", "helper"]);
        assert!(found.contains("s.js:7"), "{found}");
        assert!(found.contains("program.js:1"), "{found}");

        let read = fixture.ok(&["read", "s.js#helper"]);
        assert!(read.starts_with("s.js#helper"), "{read}");
        assert!(read.contains("def: s.js:7-7"), "{read}");

        let refs = fixture.ok(&["refs", "s.js#helper"]);
        assert!(refs.contains("s.js:8"), "{refs}");
        assert!(!refs.contains("s.js:3"), "{refs}");
        assert!(refs.contains("1 inbound"), "{refs}");
        assert!(!refs.contains("consumer.js"), "{refs}");

        let graph = fixture.graph();
        assert!(graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| !(e["from_file"] == "consumer.js" && e["to"] == "s.js#helper")));
        assert!(graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "import" && e["from_file"] == "consumer.js")
            .all(|e| e.get("bound_defs").is_none()));
    })
}

#[test]
fn iife_require_shadow_ac_5_pre_fix_cache_of_unchanged_source_is_not_reused() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("iife-require-shadow");
        let dir = fixture.repo.join(".scout/graph");
        let payload_path = dir.join("fragments-v66.json");
        let index_path = dir.join("fragments-index-v66.json");
        let cold = fresh("iife-require-shadow");

        let pre_fix: Value = serde_json::from_str(include_str!(
            "../fixtures/file-scope-defs/baseline/iife-require-shadow-v45.json"
        ))
        .unwrap();
        assert!(
            pre_fix["defs"].as_array().unwrap().is_empty(),
            "the captured pre-fix fragment records no definition for the hidden declaration"
        );
        let mut planted: Value =
            serde_json::from_str(&fs::read_to_string(&payload_path).unwrap()).unwrap();
        planted["entries"]["s.js"]["fragment"] = pre_fix;
        let index: Value = serde_json::from_str(&fs::read_to_string(&index_path).unwrap()).unwrap();
        fs::write(
            dir.join("fragments-v45.json"),
            serde_json::to_vec(&planted).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("fragments-index-v45.json"),
            serde_json::to_vec(&index).unwrap(),
        )
        .unwrap();
        fs::remove_file(&payload_path).unwrap();
        fs::remove_file(&index_path).unwrap();

        let source = fs::read(fixture.repo.join("s.js")).unwrap();
        fixture.ok(&["map", "."]);
        assert_eq!(fs::read(fixture.repo.join("s.js")).unwrap(), source);
        assert!(payload_path.exists());
        assert!(index_path.exists());
        assert!(!dir.join("fragments-v45.json").exists());
        assert!(!dir.join("fragments-index-v45.json").exists());
        assert_eq!(
            graph_projection(&fixture.graph()),
            graph_projection(&cold.graph()),
            "an upgraded map matches a cold map"
        );
        assert!(fs::read_to_string(&payload_path)
            .unwrap()
            .contains("\"helper\""));

        fixture.ok(&["map", "."]);
        assert_eq!(
            graph_projection(&fixture.graph()),
            graph_projection(&cold.graph()),
            "a further warm map keeps the corrected result"
        );
    })
}

#[test]
fn nested_iife_binding_ac_4_nested_concrete_definition_and_inbound_call() {
    crate::test_process::run_test(None, || {
        let fixture = fresh("iife-require-shadow");
        let graph = fixture.graph();
        let d = def(&graph, "nested-concrete.js#helper");
        assert_eq!(d["kind"], "function");
        assert_eq!(d["line"], 5);
        assert_eq!(d["endLine"], 5);
        assert_eq!(d["local"], true);
        assert_eq!(
            edge_count(
                &graph,
                "call",
                "nested-concrete.js",
                6,
                "nested-concrete.js#helper"
            ),
            1
        );
        assert_eq!(
            edge_count(
                &graph,
                "call",
                "nested-concrete.js",
                3,
                "nested-concrete.js#helper"
            ),
            0
        );
        assert_eq!(
            edge_count(&graph, "call", "nested.js", 4, "nested.js#helper"),
            0
        );
        let refs = fixture.ok(&["refs", "nested-concrete.js#helper"]);
        assert!(refs.contains("1 inbound"), "{refs}");
        assert!(refs.contains("nested-concrete.js:6"), "{refs}");
        assert!(!refs.contains("nested-concrete.js:3"), "{refs}");
    })
}
