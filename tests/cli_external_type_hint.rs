//! Source-evidenced advice preserves the query command contract.
mod test_process;

use std::fs;
use std::path::Path;
use std::process::Output;

struct Fixture {
    root: test_process::TestPath,
}

impl Fixture {
    fn new(source: &str) -> Self {
        let base = test_process::fresh_dir("outside-index");
        let root = base.join("repo");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Use.cs"), source).unwrap();
        git(&root, &["init", "-q"]);
        git(&root, &["add", "."]);
        let tree = git(&root, &["write-tree"]);
        let head = git(&root, &["commit-tree", tree.trim(), "-m", "initial"]);
        git(&root, &["update-ref", "HEAD", head.trim()]);
        let fixture = Self { root };
        assert!(fixture
            .run(&["init", "--no-hooks", "--no-map"])
            .status
            .success());
        assert!(fixture.run(&["map", "."]).status.success());
        fixture
    }

    fn run(&self, args: &[&str]) -> Output {
        let home = test_process::fresh_dir("outside-index-home");
        fs::create_dir_all(&home).unwrap();
        test_process::devscout_command()
            .current_dir(&self.root)
            .args(args)
            .env("HOME", &home)
            .env("SCOUT_REGISTRY", home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", home.join("content.db"))
            .output()
            .unwrap()
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = test_process::git_command()
        .current_dir(root)
        .args(args)
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

#[test]
fn external_type_hint_ac1_named_uses_and_member_owners() {
    test_process::run_test(None, || {
        let fx = Fixture::new("class Holder : AbsentBase {\n Remote.Widget field;\n void Use(AbsentParameter value) {}\n}\n");
        for verb in ["read", "refs"] {
            for name in [
                "AbsentBase",
                "AbsentParameter",
                "Widget",
                "Widget.Save",
                "Remote.Widget",
                "Remote.Widget.Save",
            ] {
                let out = fx.run(&[verb, name]);
                assert_eq!(out.status.code(), Some(3), "{out:?}");
                assert!(
                    stderr(&out).contains("outside this index"),
                    "{verb} {name}: {out:?}"
                );
                assert_eq!(stderr(&out).matches("Use.cs:").count(), 1, "{out:?}");
                assert!(!stderr(&out).contains("did you mean"), "{out:?}");
            }
        }
    })
}

#[test]
fn external_type_hint_ac2_generic_method_bindings_exchange_without_suppressing_ordinary_uses() {
    test_process::run_test(None, || {
        for (bound, absent) in [("Alpha", "Bravo"), ("Bravo", "Alpha")] {
            let fx = Fixture::new(&format!("class Holder {{ void Use<{bound}>() {{ var a = typeof(Alpha); var b = typeof(Bravo); }} }}"));
            for verb in ["read", "refs"] {
                assert!(!stderr(&fx.run(&[verb, bound])).contains("outside this index"));
                assert!(stderr(&fx.run(&[verb, absent])).contains("outside this index"));
            }
        }
    })
}

#[test]
fn external_type_hint_ac2_no_evidence_or_indexed_owner_declines() {
    test_process::run_test(None, || {
        let fx = Fixture::new("using ImportOnly; class Holder<T> { Local field; T item; void Use() { var text = \"StringOnly\"; } } class Local {} // CommentOnly");
        for name in [
            "NoEvidence",
            "ImportOnly",
            "StringOnly",
            "CommentOnly",
            "T",
            "Local.Missing",
            "local",
            "Other.Local",
            "Holder<T>",
            "Bad..Name",
        ] {
            assert!(
                !stderr(&fx.run(&["read", name])).contains("outside this index"),
                "{name}"
            );
        }
    })
}

#[test]
fn external_type_hint_ac3_stdout_and_exit_shapes_and_other_commands() {
    test_process::run_test(None, || {
        let fx = Fixture::new("class Holder { Absent field; }");
        for verb in ["read", "refs"] {
            for flag in [None, Some("--compact"), Some("--json")] {
                let mut args = vec![verb, "Absent"];
                if let Some(flag) = flag {
                    args.push(flag);
                }
                let out = fx.run(&args);
                assert_eq!(out.status.code(), Some(3));
                assert_eq!(stderr(&out).matches("zero hits").count(), 1);
                assert!(stderr(&out).contains("outside this index"));
                if flag == Some("--json") {
                    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
                    assert_eq!(json["outcome"], "fallback-advised");
                    assert!(json.get("external_type_uses").is_none());
                } else {
                    assert_eq!(out.stdout, b"no symbol matches \"Absent\"\n");
                }
            }
        }
        for verb in ["find", "impact", "tests"] {
            assert!(!stderr(&fx.run(&[verb, "Absent"])).contains("outside this index"));
        }
    })
}

fn graph_value(fx: &Fixture) -> serde_json::Value {
    serde_json::from_slice(
        &fs::read(devscout_rs::graph::graph_json_path(&fx.root).unwrap()).unwrap(),
    )
    .unwrap()
}

fn write_graph(fx: &Fixture, value: &serde_json::Value) {
    fs::write(
        devscout_rs::graph::graph_json_path(&fx.root).unwrap(),
        serde_json::to_vec(value).unwrap(),
    )
    .unwrap();
}

#[test]
fn external_type_hint_ac1_sites_sort_by_path_then_line() {
    test_process::run_test(None, || {
        let fx = Fixture::new("class Holder { Absent field; }");
        fs::write(
            fx.root.join("Alpha.cs"),
            "class Alpha {\n Absent first;\n Absent second;\n}",
        )
        .unwrap();
        assert!(fx.run(&["map", "."]).status.success());
        let out = fx.run(&["read", "Absent"]);
        assert!(stderr(&out).contains("source use: Alpha.cs:2"), "{out:?}");
        assert_eq!(stderr(&out).matches("source use:").count(), 1);
    })
}

#[test]
fn external_type_hint_ac2_qualification_and_source_identity_refusals() {
    test_process::run_test(None, || {
        let fx = Fixture::new("class Holder { One.Widget a; Two.Widget b; WidgetOwner c; Other.Owner.Member d; Other.Owner e; }");
        for name in [
            "Widget",
            "Widget.Save",
            "Wrong.Widget",
            "Wrong.Widget.Save",
            "Other.Owner.Member",
            "widget",
            "WidgetOwner<T>",
            "\nWidgetOwner",
            "IWidgetOwner",
        ] {
            let out = fx.run(&["refs", name]);
            assert!(
                !stderr(&out).contains("outside this index"),
                "{name}: {out:?}"
            );
        }
        for name in ["One.Widget", "Two.Widget.Save", "WidgetOwner"] {
            let out = fx.run(&["refs", name]);
            assert!(
                stderr(&out).contains("outside this index"),
                "{name}: {out:?}"
            );
        }
    })
}

#[test]
fn external_type_hint_ac3_freshness_and_batch_capture_are_isolated() {
    test_process::run_test(None, || {
        use std::io::Write;
        use std::process::Stdio;
        let fx = Fixture::new("class Holder { Absent field; }");
        let direct = fx.run(&["read", "Absent"]);
        let home = test_process::fresh_dir("outside-index-batch-home");
        let mut child = test_process::devscout_command()
            .current_dir(&fx.root)
            .arg("batch")
            .env("SCOUT_EXPERIMENTAL", "batch")
            .env("HOME", &home)
            .env("SCOUT_REGISTRY", home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", home.join("content.db"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"[\"read\",\"Absent\"]\n[\"read\",\"NoEvidence\"]\n[\"refs\",\"Absent\"]\n")
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let rows: Vec<serde_json::Value> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[0]["stdout"],
            String::from_utf8(direct.stdout.clone()).unwrap()
        );
        assert_eq!(rows[0]["stderr"], stderr(&direct));
        assert!(!rows[1]["stderr"]
            .as_str()
            .unwrap()
            .contains("outside this index"));
        assert!(rows[2]["stderr"]
            .as_str()
            .unwrap()
            .contains("outside this index"));
        fs::write(fx.root.join("Use.cs"), "class Holder { Changed field; }").unwrap();
        let stale = fx.run(&["read", "Absent"]);
        assert!(!stderr(&stale).contains("outside this index"), "{stale:?}");
        assert!(stderr(&stale).contains("stale"), "{stale:?}");
    })
}

#[test]
fn external_type_hint_ac4_legacy_optional_corruption_and_schema_admission() {
    test_process::run_test(None, || {
        let fx = Fixture::new("class Holder { Absent field; }");
        let original = graph_value(&fx);
        for version in [4, 5, 6, 7] {
            let mut graph = original.clone();
            graph["schema_version"] = version.into();
            graph.as_object_mut().unwrap().remove("external_type_uses");
            write_graph(&fx, &graph);
            let read = devscout_rs::graph::read_graph(&fx.root);
            assert_eq!(read.is_some(), version == 5 || version == 6);
            if let Some(read) = read {
                assert!(read.external_type_uses.is_empty());
            }
        }
        let mut baseline = original.clone();
        baseline
            .as_object_mut()
            .unwrap()
            .remove("external_type_uses");
        write_graph(&fx, &baseline);
        let plain = fx.run(&["read", "Absent", "--json"]);
        for evidence in [
            serde_json::json!(null),
            serde_json::json!({}),
            serde_json::json!([{"name":"Absent","file":"../escape.cs","line":1}]),
            serde_json::json!([{"name":"Absent","file":"Use.cs","line":0}]),
            serde_json::json!([{"name":"Absent","file":"Use.cs","line":1},{"name":"Absent","file":"Use.cs","line":"bad"}]),
        ] {
            let mut graph = baseline.clone();
            graph["external_type_uses"] = evidence;
            write_graph(&fx, &graph);
            let out = fx.run(&["read", "Absent", "--json"]);
            assert_eq!(out.status.code(), plain.status.code());
            assert_eq!(out.stdout, plain.stdout);
            assert!(!stderr(&out).contains("outside this index"));
            assert!(serde_json::from_value::<devscout_rs::graph::Graph>(graph).is_err());
        }
        let mut legacy = original.clone();
        legacy["schema_version"] = 5.into();
        write_graph(&fx, &legacy);
        assert!(devscout_rs::graph::read_graph(&fx.root)
            .unwrap()
            .external_type_uses
            .is_empty());
    })
}

#[test]
fn external_type_hint_ac4_incompatible_old_fragments_reextract_then_stay_warm() {
    test_process::run_test(None, || {
        let fx =
            Fixture::new("class Holder { Absent field; void Use<T>() { var a = typeof(T); } }");
        let graph_path = devscout_rs::graph::graph_json_path(&fx.root).unwrap();
        let dir = graph_path.parent().unwrap();
        let cache_path = dir.join("fragments-v65.json");
        let index_path = dir.join("fragments-index-v65.json");
        let old_mtime = fs::metadata(fx.root.join("Use.cs"))
            .unwrap()
            .modified()
            .unwrap();
        let mut cache: serde_json::Value =
            serde_json::from_slice(&fs::read(&cache_path).unwrap()).unwrap();
        for reference in cache["entries"]["Use.cs"]["fragment"]["refs"]
            .as_array_mut()
            .unwrap()
        {
            reference.as_object_mut().unwrap().remove("typeParameter");
        }
        for (path, mut value) in [
            (cache_path.clone(), cache),
            (
                index_path.clone(),
                serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap(),
            ),
        ] {
            value["build_identity"] = "0".repeat(64).into();
            fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
        }
        let mut legacy = graph_value(&fx);
        legacy["schema_version"] = 5.into();
        legacy.as_object_mut().unwrap().remove("external_type_uses");
        write_graph(&fx, &legacy);
        assert!(!stderr(&fx.run(&["read", "Absent"])).contains("outside this index"));
        let cold = fx.run(&["map", "."]);
        assert!(cold.status.success(), "{cold:?}");
        assert_eq!(
            old_mtime,
            fs::metadata(fx.root.join("Use.cs"))
                .unwrap()
                .modified()
                .unwrap()
        );
        let new_cache = fs::read(&cache_path).unwrap();
        let current: serde_json::Value = serde_json::from_slice(&new_cache).unwrap();
        assert_ne!(current["build_identity"], "0".repeat(64));
        let refs = current["entries"]["Use.cs"]["fragment"]["refs"]
            .as_array()
            .unwrap();
        assert!(refs
            .iter()
            .any(|r| r["name"] == "Absent" && r["typeParameter"] == false));
        assert!(refs
            .iter()
            .any(|r| r["name"] == "T" && r["typeParameter"] == true));
        assert!(stderr(&fx.run(&["refs", "Absent"])).contains("outside this index"));
        let warm = fx.run(&["map", "."]);
        assert!(warm.status.success(), "{warm:?}");
        assert_eq!(fs::read(&cache_path).unwrap(), new_cache);
        assert!(stderr(&fx.run(&["read", "Absent"])).contains("outside this index"));
        let mut old_graph = graph_value(&fx);
        old_graph["schema_version"] = 5.into();
        old_graph
            .as_object_mut()
            .unwrap()
            .remove("external_type_uses");
        write_graph(&fx, &old_graph);
        assert!(fx.run(&["map", "."]).status.success());
        assert_eq!(graph_value(&fx)["schema_version"], 6);
        assert_eq!(fs::read(&cache_path).unwrap(), new_cache);
        assert!(stderr(&fx.run(&["read", "Absent"])).contains("outside this index"));
    })
}

#[test]
fn external_type_hint_ac5_classification_does_not_change_resolution() {
    test_process::run_test(None, || {
        use devscout_rs::{extract, graph, resolve};
        let root = test_process::fresh_dir("outside-index-resolution");
        let source = "class Holder<T> { Local field; Absent other; T generic; void Use<X>() { var a = typeof(X); var b = typeof(Absent); } } class Local {}";
        let fragment = graph::fragment_from_extraction(&extract::extract(source));
        let mut unknown = fragment.clone();
        for r in &mut unknown.refs {
            r.type_parameter = None;
        }
        let mut known_graph = resolve::resolve_graph(&root, &[("Use.cs".into(), fragment)]);
        let old_graph = resolve::resolve_graph(&root, &[("Use.cs".into(), unknown)]);
        assert!(!known_graph.external_type_uses.is_empty());
        assert!(old_graph.external_type_uses.is_empty());
        known_graph.external_type_uses.clear();
        assert_eq!(known_graph, old_graph);
        let ts =
            extract::extract_ts_file("class Absent {}", devscout_rs::parse::TsGrammar::Typescript)
                .unwrap()
                .fragment;
        let mixed = resolve::resolve_graph_with_ts(&root, &[], &[("Only.ts".into(), ts)]);
        assert!(mixed.external_type_uses.is_empty());
    })
}

#[test]
fn external_type_hint_ac5_generic_parameter_identity_is_the_only_new_fragment_fact() {
    test_process::run_test(None, || {
        use devscout_rs::{extract, graph};
        let a =
            "class Holder { void Use<Alpha>() { var a = typeof(Alpha); var b = typeof(Bravo); } }";
        let b =
            "class Holder { void Use<Bravo>() { var a = typeof(Alpha); var b = typeof(Bravo); } }";
        let mut left = graph::fragment_from_extraction(&extract::extract(a));
        let mut right = graph::fragment_from_extraction(&extract::extract(b));
        assert_ne!(left, right);
        for f in [&mut left, &mut right] {
            for r in &mut f.refs {
                r.type_parameter = None;
            }
        }
        assert_eq!(left, right);
    })
}

#[test]
fn external_type_hint_ac2_aliases_constructed_types_and_nested_bindings_decline() {
    test_process::run_test(None, || {
        let fx = Fixture::new("using Alias = Remote.Widget; class Holder<Outer> { Alias field; Missing<int> generic; global::Absent global; void Use<Inner>() { void Local<Bound>() { var a = typeof(Outer); var b = typeof(Inner); var c = typeof(Bound); var d = typeof(Ordinary); } } }");
        for name in ["Alias", "Missing", "Absent", "Outer", "Inner", "Bound"] {
            let out = fx.run(&["read", name]);
            assert!(
                !stderr(&out).contains("outside this index"),
                "{name}: {out:?}"
            );
        }
        assert!(stderr(&fx.run(&["read", "Ordinary"])).contains("outside this index"));
    })
}
