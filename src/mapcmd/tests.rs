use super::*;
use crate::freshness::relevance::is_within_scope;

fn temp_dir(label: &str) -> crate::test_process::TestPath {
    crate::test_process::fresh_dir(&format!("scout-mapcmd-test-{label}"))
}

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, contents).expect("write file");
}

#[test]
fn cold_map_source_digest_ac4_counts_successful_reads_and_preserves_warm_keys() {
    crate::test_process::run_test(None, || {
        use crate::freshness::record::SHA256_CALLS;

        let root = temp_dir("source-digest");
        let source = "module.ts";
        fs::write(root.join(source), b"// \xff\nexport const x = 1;\n").unwrap();
        fs::write(root.join("empty.ts"), []).unwrap();

        let key = -5_779_702_527_319_198_532;
        let hex = "afca5f2c6fb634bcd67646995889de04cfcef4ed0b4ba7a1fc7e859a0cbb40c4";
        let mut fragments = graph::OrderedMap::new();
        let mut prior = HashMap::new();
        let no_parse = |_: &str, _: &str| None;

        SHA256_CALLS.with(|count| count.set(0));
        let cold = plan_entry(&root, source, &fragments, &prior, false, &no_parse);
        assert_eq!(SHA256_CALLS.with(std::cell::Cell::get), 1);
        assert_eq!(cold.cache_key, key);
        assert_eq!(cold.digest.as_deref(), Some(hex));
        assert!(!cold.retain_prior);

        fragments.insert(source.into(), key);
        prior.insert(
            source.into(),
            Value::object(vec![
                ("mtime", Value::number(key)),
                ("source", Value::string("ast")),
            ]),
        );
        let warm = plan_entry(&root, source, &fragments, &prior, true, &|_, _| {
            panic!("warm fragment should skip the parser")
        });
        assert_eq!(SHA256_CALLS.with(std::cell::Cell::get), 2);
        assert_eq!(warm.cache_key, key);
        assert_eq!(warm.digest.as_deref(), Some(hex));
        assert!(warm.retain_prior);

        let empty = plan_entry(&root, "empty.ts", &fragments, &prior, true, &no_parse);
        assert_eq!(SHA256_CALLS.with(std::cell::Cell::get), 3);
        assert_eq!(empty.cache_key, -2_039_914_840_885_289_964);
        assert_eq!(
            empty.digest.as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );

        fs::remove_file(root.join(source)).unwrap();
        let missing = plan_entry(&root, source, &fragments, &prior, true, &no_parse);
        assert_eq!(SHA256_CALLS.with(std::cell::Cell::get), 3);
        assert_eq!(missing.cache_key, 0);
        assert_eq!(missing.digest, None);
        assert!(!missing.retain_prior);
    })
}

#[test]
fn cold_map_extraction_ac1_only_evaluates_fallback_for_the_manifest_winner() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("fallback-purpose");
        let with_ast = "namespace Fixture; class Anchor {}";
        let without_ast = "// a fallback purpose\n";
        write_file(&root.join("anchor.cs"), with_ast);
        write_file(&root.join("empty.cs"), without_ast);
        write_file(&root.join("curated.cs"), without_ast);
        write_file(&root.join("appsettings.json"), "{}");
        let key = content_key::cache_key(&freshness::record::sha256_bytes(without_ast.as_bytes()));
        let fragments = graph::OrderedMap::new();
        let prior = HashMap::from([(
            "curated.cs".into(),
            Value::object(vec![
                ("mtime", Value::number(key)),
                ("source", Value::string("agent")),
                ("purpose", Value::string("A curated purpose")),
            ]),
        )]);
        let parsers = std::sync::atomic::AtomicUsize::new(0);
        let reparse = |rel: &str, text: &str| {
            parsers.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            dispatch::reparse(rel, text)
        };
        let plan = |rel| plan_entry(&root, rel, &fragments, &prior, false, &reparse);

        FALLBACK_PURPOSE_CALLS.with(|count| count.set(0));
        let ast = plan("anchor.cs");
        assert!(ast.parsed.is_some());
        assert_eq!(FALLBACK_PURPOSE_CALLS.with(std::cell::Cell::get), 0);

        let fallback = plan("empty.cs");
        assert!(fallback.parsed.is_some());
        assert_eq!(
            fallback.heuristic,
            walk::default_purpose_detailed_in(without_ast).text
        );
        assert_eq!(FALLBACK_PURPOSE_CALLS.with(std::cell::Cell::get), 1);

        let curated = plan("curated.cs");
        assert!(curated.parsed.is_some());
        assert!(curated.retain_prior);
        assert_eq!(FALLBACK_PURPOSE_CALLS.with(std::cell::Cell::get), 1);

        let settings = plan("appsettings.json");
        assert!(settings.parsed.is_none());
        assert_eq!(settings.heuristic, manifest::SETTINGS_PURPOSE);
        assert_eq!(FALLBACK_PURPOSE_CALLS.with(std::cell::Cell::get), 1);
        assert_eq!(parsers.load(std::sync::atomic::Ordering::Relaxed), 3);
    })
}

// -- is_within_scope --------------------------------------------------

#[test]
fn dot_scope_covers_everything() {
    crate::test_process::run_test(None, || {
        assert!(is_within_scope("src/a.ts", &[".".to_string()]));
        assert!(is_within_scope("a.ts", &[".".to_string()]));
    })
}

#[test]
fn dir_scope_covers_itself_and_nested_paths_only() {
    crate::test_process::run_test(None, || {
        let scope = vec!["src/Foo".to_string()];
        assert!(is_within_scope("src/Foo/A.cs", &scope));
        assert!(is_within_scope("src/Foo/Sub/B.cs", &scope));
        assert!(!is_within_scope("src/Bar/C.cs", &scope));
        // A same-prefixed SIBLING directory ("src/FooBar") must not match --
        // this is why the check requires the "/" boundary, not a bare
        // `starts_with(d)`.
        assert!(!is_within_scope("src/FooBar/D.cs", &scope));
    })
}

#[test]
fn multiple_scope_dirs_union() {
    crate::test_process::run_test(None, || {
        let scope = vec!["src".to_string(), "docs".to_string()];
        assert!(is_within_scope("src/a.ts", &scope));
        assert!(is_within_scope("docs/readme.md", &scope));
        assert!(!is_within_scope("config/settings.json", &scope));
    })
}

// -- with_ensured_source: source-field position semantics --------------

#[test]
fn ensured_source_is_appended_when_absent() {
    crate::test_process::run_test(None, || {
        let e = Value::object(vec![
            ("purpose", Value::string("p")),
            ("mtime", Value::number(1)),
        ]);
        let out = with_ensured_source(&e);
        let fields = out.as_object().unwrap();
        assert_eq!(fields.last().unwrap().0, "source");
        assert_eq!(out.get("source").and_then(Value::as_str), Some("heuristic"));
    })
}

#[test]
fn ensured_source_overwrites_in_place_preserving_position() {
    crate::test_process::run_test(None, || {
        let e = Value::object(vec![
            ("source", Value::string("agent")),
            ("purpose", Value::string("p")),
            ("mtime", Value::number(1)),
        ]);
        let out = with_ensured_source(&e);
        let fields = out.as_object().unwrap();
        // Position preserved (still first), value untouched (already "agent").
        assert_eq!(fields[0].0, "source");
        assert_eq!(out.get("source").and_then(Value::as_str), Some("agent"));
    })
}

#[test]
fn ensured_source_null_collapses_to_heuristic_in_place() {
    crate::test_process::run_test(None, || {
        let e = Value::object(vec![
            ("purpose", Value::string("p")),
            ("source", Value::Null),
        ]);
        let out = with_ensured_source(&e);
        let fields = out.as_object().unwrap();
        assert_eq!(fields[1].0, "source"); // position preserved (was 2nd key)
        assert_eq!(out.get("source").and_then(Value::as_str), Some("heuristic"));
    })
}

// -- map_repo: full run, reuse, scoped merge -----------------------------

#[test]
fn full_run_builds_entries_with_expected_sources() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("full");
        write_file(
            &root.join("src/A.cs"),
            "namespace Fixtures.MapCmd\n{\n    public class A\n    {\n    }\n}\n",
        );
        // This composes a purpose (`const x`) via the TS AST path instead of
        // falling back to the heuristic -- source is "ast".
        write_file(
            &root.join("src/note.ts"),
            "// a helper\nexport const x = 1;\n",
        );
        // A file with no exported top-level declaration still degrades to
        // the heuristic purpose, same as a C# file with no namespace-level
        // type -- proves the AST-vs-heuristic branch is still live, not
        // just "every TS/JS file is always ast now".
        write_file(
            &root.join("src/internal.ts"),
            "function helper() { return 1; }\n",
        );

        let report = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(report.scoped_file_count, 3);
        assert_eq!(report.total_manifest_entries, 3);
        assert_eq!(report.merged_out_of_scope, 0);
        assert_eq!(report.added, 3);
        assert_eq!(
            report.parsed_ast, 2,
            "A.cs and note.ts both compose a purpose; internal.ts has no exported declaration"
        );
        assert!(report.graph_rebuilt);
        // The local helper in `internal.ts` is a graph def even though the
        // file has no export and keeps its heuristic purpose.
        assert_eq!(
            report.graph_def_count,
            Some(3),
            "class, exported const, and local helper"
        );

        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let entries = manifest.get("entries").unwrap().as_object().unwrap();
        let a = entries
            .iter()
            .find(|(k, _)| k == "src/A.cs")
            .unwrap()
            .1
            .clone();
        assert_eq!(a.get("source").and_then(Value::as_str), Some("ast"));
        let note = entries
            .iter()
            .find(|(k, _)| k == "src/note.ts")
            .unwrap()
            .1
            .clone();
        assert_eq!(note.get("source").and_then(Value::as_str), Some("ast"));
        // note.ts's first line ("// a helper") IS comment-derived under
        // `default_purpose_detailed`, so its AST purpose carries the
        // leading-comment hybrid prefix.
        assert_eq!(
            note.get("purpose").and_then(Value::as_str),
            Some("a helper — const x")
        );
        let internal = entries
            .iter()
            .find(|(k, _)| k == "src/internal.ts")
            .unwrap()
            .1
            .clone();
        // A zero-export TS/JS file is tagged "ast-none", not "heuristic" --
        // carries the same heuristic purpose text, but is recognised as
        // best-obtainable by `carries_best_source` so an unchanged rerun reuses
        // it instead of resending it.
        assert_eq!(
            internal.get("source").and_then(Value::as_str),
            Some("ast-none")
        );
        assert_eq!(
            internal.get("purpose").and_then(Value::as_str),
            Some("function helper() { return 1; }")
        );
    })
}

#[test]
fn ts_purpose_upgrades_from_heuristic_and_then_reuses_unchanged() {
    crate::test_process::run_test(None, || {
        // TS reuse semantics: a TS entry with source "heuristic" upgrades to
        // "ast" on the first map with the AST path; an immediate unchanged rerun
        // then reuses it (no reparse, counted in `parsed_ast` since it already
        // carries "ast").
        let root = temp_dir("ts-reuse");
        write_file(&root.join("src/bar.ts"), "export function bar() {}\n");

        let first = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(first.added, 1);
        assert_eq!(first.parsed_ast, 1);
        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let entries = manifest.get("entries").unwrap().as_object().unwrap();
        let bar = entries
            .iter()
            .find(|(k, _)| k == "src/bar.ts")
            .unwrap()
            .1
            .clone();
        assert_eq!(bar.get("source").and_then(Value::as_str), Some("ast"));
        assert_eq!(
            bar.get("purpose").and_then(Value::as_str),
            Some("function bar")
        );

        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.downgraded, 0);
        assert_eq!(
            second.parsed_ast, 1,
            "reused ast-source TS entry still counts as ast on an unchanged rerun"
        );
    })
}

#[test]
fn changed_source_downgrades_a_curated_purpose() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("changed-curated-purpose");
        let source = "module.ts";
        let original = "export function original() {}\n";
        write_file(&root.join(source), original);
        let key = content_key::cache_key(&freshness::record::sha256_bytes(original.as_bytes()));
        let curated = Value::object(vec![
            ("mtime", Value::number(key)),
            ("source", Value::string("agent")),
            ("purpose", Value::string("Curated module")),
        ]);
        manifest::write_manifest(
            &root,
            &Value::object(vec![
                ("path_encoding", Value::string(manifest::PATH_ENCODING)),
                ("scoped_dirs", Value::array(vec![])),
                ("entries", Value::object(vec![(source, curated)])),
            ]),
        )
        .unwrap();

        assert_eq!(
            map_repo(&root, &[], MapOptions::default())
                .unwrap()
                .preserved,
            1
        );
        write_file(&root.join(source), "export function changed() {}\n");
        let changed = map_repo(&root, &[], MapOptions::default()).unwrap();

        assert_eq!(changed.preserved, 0);
        assert_eq!(changed.downgraded, 1);
        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let entry = manifest.get("entries").unwrap().get(source).unwrap();
        assert_eq!(entry.get("source").and_then(Value::as_str), Some("ast"));
        assert_eq!(
            entry.get("purpose").and_then(Value::as_str),
            Some("function changed")
        );
    })
}

#[test]
fn unchanged_second_run_reuses_everything() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("reuse");
        write_file(
            &root.join("src/A.cs"),
            "namespace Fixtures.MapCmd\n{\n    public class A\n    {\n    }\n}\n",
        );

        let first = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(first.added, 1);

        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.downgraded, 0);
        assert_eq!(second.removed, 0);
        assert_eq!(second.parsed_ast, 1, "reused entry keeps its ast source");
        assert!(
            !second.graph_rebuilt,
            "unchanged C# set must not rebuild the graph"
        );
    })
}

#[test]
fn deleted_file_is_pruned_and_counted_removed() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("prune");
        write_file(
            &root.join("src/A.cs"),
            "namespace Fixtures.MapCmd { public class A {} }\n",
        );
        write_file(
            &root.join("src/B.cs"),
            "namespace Fixtures.MapCmd { public class B {} }\n",
        );
        map_repo(&root, &[], MapOptions::default()).unwrap();

        fs::remove_file(root.join("src/B.cs")).unwrap();
        let report = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(report.removed, 1);
        assert_eq!(report.total_manifest_entries, 1);
    })
}

// A `.csproj` is not a `SOURCE_EXT`: adding or editing one moves no
// walked file's mtime, so `index_is_stale` alone can never see it and the
// graph would keep a stale project model forever. The sidecar comparison
// is what closes that hole, and this walks the whole cycle -- no project
// at all, a project added, nothing touched, a reference dropped.
#[test]
fn a_csproj_edit_rebuilds_the_graph_and_lands_its_units_while_no_csproj_changes_nothing() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("csproj-units");
        write_file(
            &root.join("A/A.cs"),
            "namespace Fixtures.MapCmd.A { public class A {} }\n",
        );
        write_file(
            &root.join("B/B.cs"),
            "namespace Fixtures.MapCmd.B { public class B {} }\n",
        );

        let graph_json = graph::graph_json_path(&root).unwrap();
        let sidecar = graph::project_units_path(&root).unwrap();

        // 1. No `.csproj` anywhere: the graph must not grow a `units` key and
        //    the sidecar must not be written at all -- an empty `[]` on disk
        //    would be indistinguishable from "a model that has no projects".
        let first = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(first.graph_rebuilt);
        let json = fs::read_to_string(&graph_json).unwrap();
        assert!(
        !json.contains(r#""units""#),
        "a repo with no csproj must serialize exactly as it did before the project model: {json}"
    );
        assert!(!sidecar.exists(), "no model, no sidecar");

        // 2. A project added, referencing a second one. Not one indexed file
        //    moved, so `index_is_stale` is false here and the rebuild is the
        //    sidecar's doing alone.
        write_file(
        &root.join("A/A.csproj"),
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <ProjectReference Include=\"..\\B\\B.csproj\" />\n  </ItemGroup>\n</Project>\n",
    );
        write_file(
            &root.join("B/B.csproj"),
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n</Project>\n",
        );

        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(
            second.graph_rebuilt,
            "a csproj appearing must rebuild the graph even though no source file changed"
        );
        let json = fs::read_to_string(&graph_json).unwrap();
        assert!(
        json.ends_with(
            r#","units":[{"id":"A/A.csproj","name":"A","refs":["B/B.csproj"]},{"id":"B/B.csproj","name":"B"}]}"#
        ),
        "units are appended LAST, sorted by id, with the ref list normalized to repo-relative ids: {json}"
    );
        assert!(
            sidecar.exists(),
            "the model was written, so was the sidecar"
        );

        // The persisted rows really do rebuild a usable model, closure and
        // all -- that is the whole point of storing them.
        let graph_value = graph::read_graph(&root).unwrap();
        let model =
            project::ProjectModel::from_units(project::units_from_graph(&graph_value.units));
        assert!(model.reachable(0, 1), "A references B");
        assert!(!model.reachable(1, 0), "B does not reference A");
        assert_eq!(model.unit_of_file("A/A.cs"), Some(0));
        assert_eq!(model.unit_of_file("B/B.cs"), Some(1));

        // 3. Nothing touched: the sidecar matches, so no rebuild.
        let third = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(
            !third.graph_rebuilt,
            "an unchanged csproj must not force a rebuild on every run"
        );

        // 4. The reference dropped. Same file count, same mtimes on every
        //    indexed file -- only the csproj's CONTENT changed.
        write_file(
            &root.join("A/A.csproj"),
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n</Project>\n",
        );
        let fourth = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(
            fourth.graph_rebuilt,
            "editing a csproj's references must rebuild the graph"
        );
        let json = fs::read_to_string(&graph_json).unwrap();
        assert!(
            json.ends_with(
                r#","units":[{"id":"A/A.csproj","name":"A"},{"id":"B/B.csproj","name":"B"}]}"#
            ),
            "the dropped reference is gone and `refs` is omitted rather than emitted empty: {json}"
        );
    })
}

#[test]
fn scoped_run_merges_out_of_scope_entries() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("scoped-merge");
        write_file(
            &root.join("src/Foo/A.cs"),
            "namespace Fixtures.MapCmd.Foo { public class A {} }\n",
        );
        write_file(
            &root.join("src/Bar/C.ts"),
            "// bar helper\nexport const bar = 1;\n",
        );
        write_file(&root.join("docs/readme.md"), "# Fixtures Map Demo\n");

        let full = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(full.total_manifest_entries, 3);

        let scoped = map_repo(&root, &["src/Foo".to_string()], MapOptions::default()).unwrap();
        assert_eq!(scoped.scope, vec!["src/Foo".to_string()]);
        assert_eq!(
            scoped.scoped_file_count, 1,
            "only src/Foo/A.cs is walked this run"
        );
        assert_eq!(
            scoped.merged_out_of_scope, 2,
            "src/Bar/C.ts and docs/readme.md preserved, not destroyed"
        );
        assert_eq!(scoped.total_manifest_entries, 3);
        assert_eq!(scoped.removed, 0, "nothing in scope was actually deleted");

        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let entries = manifest.get("entries").unwrap().as_object().unwrap();
        assert_eq!(entries.len(), 3);
        assert!(
            entries.iter().any(|(k, _)| k == "src/Bar/C.ts"),
            "out-of-scope entry must survive a scoped map"
        );
        assert!(
            entries.iter().any(|(k, _)| k == "docs/readme.md"),
            "out-of-scope entry must survive a scoped map"
        );
    })
}

#[test]
fn scoped_run_still_prunes_in_scope_deletions() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("scoped-prune");
        write_file(
            &root.join("src/Foo/A.cs"),
            "namespace Fixtures.MapCmd.Foo { public class A {} }\n",
        );
        write_file(
            &root.join("src/Foo/B.cs"),
            "namespace Fixtures.MapCmd.Foo { public class B {} }\n",
        );
        write_file(
            &root.join("src/Bar/C.ts"),
            "// bar\nexport const bar = 1;\n",
        );
        map_repo(&root, &[], MapOptions::default()).unwrap();

        fs::remove_file(root.join("src/Foo/B.cs")).unwrap();
        let scoped = map_repo(&root, &["src/Foo".to_string()], MapOptions::default()).unwrap();
        // In-scope deletion IS pruned (not merge-preserved) -- the scoped merge
        // only protects entries this run never looked at, not entries it looked
        // at and found gone.
        assert_eq!(scoped.removed, 1);
        assert_eq!(
            scoped.merged_out_of_scope, 1,
            "src/Bar/C.ts still preserved"
        );
        assert_eq!(scoped.total_manifest_entries, 2);
    })
}

#[test]
fn invalid_utf8_byte_is_read_lossily_not_dropped() {
    crate::test_process::run_test(None, || {
        // Regression: a stray CP1252 byte (0x97, em-dash) inside a `//` comment
        // must not cause the whole file to be silently excluded from extraction
        // (the same rule as the query side's `query::source::LineCache`).
        let root = temp_dir("lossy-utf8");
        let path = root.join("src/Weird.cs");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut bytes = b"namespace Fixtures.MapCmd\n{\n    // note \x97 em dash\n    public class Weird\n    {\n    }\n}\n".to_vec();
        assert!(
            std::str::from_utf8(&bytes).is_err(),
            "fixture must actually contain an invalid UTF-8 byte"
        );
        fs::write(&path, &bytes).unwrap();
        bytes.clear(); // silence "unused" if the assert above is ever removed

        let report = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(report.added, 1);
        assert_eq!(
            report.parsed_ast, 1,
            "the file must still be AST-extracted despite the bad byte"
        );
        assert!(report.graph_rebuilt);
        assert_eq!(report.graph_def_count, Some(1));

        // The regression's OTHER symptom: index_is_stale's length check
        // must not be permanently tripped by a dropped file -- an immediate
        // unchanged rerun must skip the graph rebuild.
        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(
            !second.graph_rebuilt,
            "an unchanged rerun must reuse, not be permanently stale"
        );
    })
}

// -- content-derived reuse -----------------------------------------

#[test]
fn an_mtime_only_touch_still_reuses() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("content-reuse");
        let opts = MapOptions::default();
        let content = "namespace Fixtures.MapCmd { public class A {} }\n";
        write_file(&root.join("src/A.cs"), content);
        let first = map_repo(&root, &[], opts).unwrap();
        assert_eq!(first.added, 1);
        assert!(first.graph_rebuilt);

        // Rewrite with IDENTICAL content -- a real mtime bump (a fresh
        // worktree checkout's own failure mode), but the content hash is
        // unchanged.
        std::thread::sleep(std::time::Duration::from_millis(10));
        write_file(&root.join("src/A.cs"), content);

        let second = map_repo(&root, &[], opts).unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.downgraded, 0);
        assert!(
            !second.graph_rebuilt,
            "same bytes must reuse, however far the mtime moved"
        );
    })
}

#[test]
fn a_real_content_change_reparses() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("content-reparse");
        let opts = MapOptions::default();
        write_file(
            &root.join("src/A.cs"),
            "namespace Fixtures.MapCmd { public class A {} }\n",
        );
        map_repo(&root, &[], opts).unwrap();

        write_file(
            &root.join("src/A.cs"),
            "namespace Fixtures.MapCmd { public class A { public void M() {} } }\n",
        );
        let second = map_repo(&root, &[], opts).unwrap();
        assert!(second.graph_rebuilt, "changed bytes must reparse");
    })
}

#[test]
fn a_same_path_same_mtime_different_bytes_change_is_re_extracted() {
    crate::test_process::run_test(None, || {
        // Reuse is keyed on the bytes, never on the timestamp: a rewrite that
        // restores the modification time must still be seen by the next run.
        let root = temp_dir("content-key");
        let path = root.join("src/A.cs");
        write_file(&path, "namespace Fixtures.MapCmd { public class A {} }\n");
        map_repo(&root, &[], MapOptions::default()).unwrap();

        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        write_file(
            &path,
            "namespace Fixtures.MapCmd { public class A { public void M() {} } }\n",
        );
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();

        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(
            second.graph_rebuilt,
            "the digest decides, not the timestamp: these bytes were never extracted"
        );
    })
}

// -- ast-none manifest + reuse ------------------------------------------

#[test]
fn zero_export_ts_file_is_tagged_ast_none_not_heuristic() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("ast-none-tag");
        write_file(
            &root.join("src/internal.ts"),
            "function helper() { return 1; }\n",
        );

        let report = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(report.added, 1);
        assert_eq!(
            report.parsed_ast, 0,
            "ast-none never counts toward parsed_ast"
        );

        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let entries = manifest.get("entries").unwrap().as_object().unwrap();
        let entry = entries
            .iter()
            .find(|(k, _)| k == "src/internal.ts")
            .unwrap()
            .1
            .clone();
        assert_eq!(
            entry.get("source").and_then(Value::as_str),
            Some("ast-none")
        );
    })
}

#[test]
fn unchanged_rerun_does_not_recompute_ast_none_purposes() {
    crate::test_process::run_test(None, || {
        // The resend trap: plant a sentinel purpose a fresh recompute could never
        // produce, at the SAME cache key/source ("ast-none"). If the file is
        // resent for recompute on the next map (ast-none miscategorised as
        // not-best), the real heuristic text overwrites the sentinel; correct
        // reuse leaves it intact. A byte-identical manifest.json alone would NOT
        // prove this -- a resent file recomputes to the same deterministic text --
        // so this is the direct evidence for "rerun resends 0 TS files".
        let root = temp_dir("ast-none-resend-trap");
        write_file(
            &root.join("src/internal.ts"),
            "function helper() { return 1; }\n",
        );
        map_repo(&root, &[], MapOptions::default()).unwrap();

        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let built_at_head = manifest
            .get("built_at_head")
            .cloned()
            .unwrap_or(Value::Null);
        let scoped_dirs = manifest
            .get("scoped_dirs")
            .cloned()
            .unwrap_or_else(|| Value::array(vec![]));
        let mut entries: Vec<(String, Value)> = manifest
            .get("entries")
            .and_then(Value::as_object)
            .unwrap()
            .to_vec();
        for (k, v) in entries.iter_mut() {
            if k == "src/internal.ts" {
                assert_eq!(
                    v.get("source").and_then(Value::as_str),
                    Some("ast-none"),
                    "precondition"
                );
                let cache_key = v.get("mtime").cloned().expect("mtime present");
                *v = Value::object(vec![
                    ("purpose", Value::string("__SENTINEL_DO_NOT_RECOMPUTE__")),
                    ("mtime", cache_key),
                    ("source", Value::string("ast-none")),
                ]);
            }
        }
        manifest::write_manifest(
            &root,
            &Value::object(vec![
                ("built_at_head", built_at_head),
                ("scoped_dirs", scoped_dirs),
                ("entries", Value::Object(entries)),
                ("path_encoding", Value::string(manifest::PATH_ENCODING)),
            ]),
        )
        .unwrap();

        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.downgraded, 0);

        let after = manifest::read_manifest(&root).unwrap().unwrap();
        let after_entries = after.get("entries").and_then(Value::as_object).unwrap();
        let reused = after_entries
            .iter()
            .find(|(k, _)| k == "src/internal.ts")
            .unwrap()
            .1
            .clone();
        assert_eq!(
            reused.get("purpose").and_then(Value::as_str),
            Some("__SENTINEL_DO_NOT_RECOMPUTE__"),
            "unchanged rerun must not resend this file for recompute"
        );
        assert_eq!(
            reused.get("source").and_then(Value::as_str),
            Some("ast-none")
        );
    })
}

// -- non-git root (no manifest yet) ------------------------------------

#[test]
fn empty_dir_maps_to_zero_entries_without_erroring() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("empty");
        fs::create_dir_all(&root).unwrap();
        let report = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(report.scoped_file_count, 0);
        assert_eq!(report.total_manifest_entries, 0);
        // First run always writes an initial (empty) graph.json -- the graph
        // rebuild only skips when `!changed` AND a graph.json already exists; on a
        // fresh repo neither is true yet.
        assert!(report.graph_rebuilt);
        assert_eq!(report.graph_def_count, Some(0));

        // A SECOND run against the same (still empty) root has an existing,
        // unchanged (0 == 0 C# files) graph.json -- this is the case that
        // actually exercises the "skip" path.
        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(!second.graph_rebuilt);
    })
}
