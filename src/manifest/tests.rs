use super::*;
use std::env;
use std::sync::Mutex;

// Serializes this module's own SCOUT_REGISTRY-mutating tests against each
// other (process-global env var, tests run as threads within one binary).
// repo.rs's own #[cfg(test)] unit tests never touch this var, so no
// cross-binary race exists -- this lock only needs to cover this module's
// own tests.
static REGISTRY_ENV_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    /// How many manifests this thread read.
    pub(crate) static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn unique_temp_dir(prefix: &str) -> crate::test_process::TestPath {
    crate::test_process::fresh_dir(&format!("scout-manifest-rs-{prefix}"))
}

// -- Value ser/de --------------------------------------------------

#[test]
fn value_round_trips_object_array_scalars_preserving_key_order() {
    crate::test_process::run_test(None, || {
        let text = r#"{"z": 1, "a": [1, -2, "s", true, false, null], "m": {"k1": 1, "k0": 2}}"#;
        let v: Value = serde_json::from_str(text).unwrap();
        match &v {
            Value::Object(fields) => {
                assert_eq!(fields[0].0, "z");
                assert_eq!(fields[1].0, "a");
                assert_eq!(fields[2].0, "m");
            }
            other => panic!("expected object, got {other:?}"),
        }
        // Nested object key order preserved too (not re-sorted "k0","k1").
        let m = v.get("m").unwrap().as_object().unwrap();
        assert_eq!(m[0].0, "k1");
        assert_eq!(m[1].0, "k0");
    })
}

#[test]
fn value_pretty_print_matches_json_stringify_indent_two_shape() {
    crate::test_process::run_test(None, || {
        let v = Value::object(vec![
            ("a", Value::number(1)),
            ("b", Value::array(vec![Value::string("x")])),
        ]);
        let out = serde_json::to_string_pretty(&v).unwrap();
        assert_eq!(out, "{\n  \"a\": 1,\n  \"b\": [\n    \"x\"\n  ]\n}");
    })
}

#[test]
fn value_empty_object_and_array_have_no_interior_whitespace() {
    crate::test_process::run_test(None, || {
        assert_eq!(
            serde_json::to_string_pretty(&Value::object(vec![])).unwrap(),
            "{}"
        );
        assert_eq!(
            serde_json::to_string_pretty(&Value::array(vec![])).unwrap(),
            "[]"
        );
    })
}

#[test]
fn value_unicode_round_trips_unescaped() {
    crate::test_process::run_test(None, || {
        let v: Value = serde_json::from_str(r#""café 😀""#).unwrap();
        assert_eq!(v, Value::string("café 😀"));
        // Ordinary non-ASCII text is not escaped.
        assert_eq!(serde_json::to_string_pretty(&v).unwrap(), "\"café 😀\"");
    })
}

// -- manifest_path / legacy_manifest_path ---------------------------

#[test]
fn a_non_git_root_uses_the_legacy_scout_path() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("plain");
        assert_eq!(manifest_path(&root).unwrap(), legacy_manifest_path(&root));
        assert_eq!(
            legacy_manifest_path(&root),
            root.join(".scout").join("manifest.json")
        );
    })
}

// -- read_manifest / write_manifest ---------------------------------

#[test]
fn read_manifest_is_none_when_nothing_exists() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("missing");
        assert!(read_manifest(&root).unwrap().is_none());
    })
}

#[test]
fn read_manifest_errs_on_corrupt_json() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("corrupt");
        fs::create_dir_all(root.join(".scout")).unwrap();
        fs::write(root.join(".scout").join("manifest.json"), "{not valid json").unwrap();
        assert!(matches!(
            read_manifest(&root),
            Err(ManifestError::InvalidJson { .. })
        ));
    })
}

#[test]
fn write_then_read_round_trips_on_a_plain_root() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("roundtrip");
        let obj = Value::object(vec![
            ("built_at_head", Value::string("abc")),
            ("scoped_dirs", Value::array(vec![Value::string("src")])),
            (
                "entries",
                Value::object(vec![(
                    "src/a.ts",
                    Value::object(vec![
                        ("purpose", Value::string("does A")),
                        ("mtime", Value::number(1)),
                    ]),
                )]),
            ),
        ]);
        write_manifest(&root, &obj).unwrap();
        assert_eq!(read_manifest(&root).unwrap(), Some(obj));
    })
}

#[test]
fn write_manifest_leaves_no_tmp_file_behind() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("notmp");
        write_manifest(&root, &Value::object(vec![])).unwrap();
        let dir = legacy_manifest_path(&root).parent().unwrap().to_path_buf();
        let stray: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(stray.is_empty(), "stray tmp files: {stray:?}");
    })
}

// -- find_in_manifest -------------------------------------------------

use super::test_support::write_current_manifest;

fn sample_manifest() -> Value {
    Value::object(vec![
        ("built_at_head", Value::string("h")),
        ("scoped_dirs", Value::array(vec![])),
        (
            "entries",
            Value::object(vec![
                (
                    "src/GroupRepository.cs",
                    Value::object(vec![
                        ("purpose", Value::string("Mongo CRUD for groups")),
                        ("mtime", Value::number(1)),
                    ]),
                ),
                (
                    "src/Other.cs",
                    Value::object(vec![
                        ("purpose", Value::string("unrelated")),
                        ("mtime", Value::number(1)),
                    ]),
                ),
            ]),
        ),
    ])
}

#[test]
fn find_matches_path_or_purpose_case_insensitively() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("find-case");
        write_current_manifest(&root, &sample_manifest()).unwrap();
        let hits = find_in_manifest(&root, "group").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "src/GroupRepository.cs");
        assert_eq!(find_in_manifest(&root, "MONGO").unwrap().len(), 1);
    })
}

#[test]
fn find_returns_empty_for_zero_hits_and_missing_manifest() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("find-zero");
        write_current_manifest(&root, &sample_manifest()).unwrap();
        assert!(find_in_manifest(&root, "nonexistentzzz")
            .unwrap()
            .is_empty());
        let missing_root = unique_temp_dir("find-missing");
        assert!(find_in_manifest(&missing_root, "anything")
            .unwrap()
            .is_empty());
    })
}

#[test]
fn find_defaults_missing_source_to_heuristic() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("find-source");
        let m = Value::object(vec![(
            "entries",
            Value::object(vec![(
                "a.ts",
                Value::object(vec![("purpose", Value::string("does A"))]),
            )]),
        )]);
        write_current_manifest(&root, &m).unwrap();
        let hits = find_in_manifest(&root, "does").unwrap();
        assert_eq!(hits[0].source, "heuristic");
    })
}

#[test]
fn find_errs_when_entries_is_missing() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("find-no-entries");
        write_current_manifest(&root, &Value::object(vec![("built_at_head", Value::Null)]))
            .unwrap();
        assert!(matches!(
            find_in_manifest(&root, "x"),
            Err(FindError::EntriesNotObject)
        ));
    })
}

#[test]
fn find_or_pool_sorts_by_hits_descending_stably_on_ties() {
    crate::test_process::run_test(None, || {
        // Three entries with 0, 1, and 2 of the two tokens hitting; two
        // entries tie at 1 hit each -- their relative order must be
        // preserved from manifest key order (insertion order).
        let root = unique_temp_dir("find-tie");
        let m = Value::object(vec![(
            "entries",
            Value::object(vec![
                (
                    "first.ts",
                    Value::object(vec![("purpose", Value::string("alpha only"))]),
                ),
                (
                    "second.ts",
                    Value::object(vec![("purpose", Value::string("alpha beta"))]),
                ),
                (
                    "third.ts",
                    Value::object(vec![("purpose", Value::string("beta only"))]),
                ),
                (
                    "fourth.ts",
                    Value::object(vec![("purpose", Value::string("neither"))]),
                ),
            ]),
        )]);
        write_current_manifest(&root, &m).unwrap();
        let hits = find_in_manifest(&root, "alpha beta").unwrap();
        // full match (both tokens) wins outright: only "second.ts" hits both.
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "second.ts");

        // Force the OR-pool path: a token that ONLY "second.ts" and
        // "third.ts" partially match (one hit each), no entry hits both.
        let hits2 = find_in_manifest(&root, "beta zzz").unwrap();
        // "second.ts" (beta) and "third.ts" (beta) tie at 1 hit; manifest
        // order is second.ts then third.ts -- stable sort must keep it.
        let paths: Vec<&str> = hits2.iter().map(|h| h.path.as_str()).collect();
        assert_eq!(paths, vec!["second.ts", "third.ts"]);
    })
}

fn find_ranked(root: &Path, query: &str, inbound: &[(&str, usize)]) -> Vec<String> {
    let map: HashMap<String, usize> = inbound.iter().map(|(p, n)| (p.to_string(), *n)).collect();
    find_in_manifest_detailed(root, query, &map)
        .unwrap()
        .hits
        .into_iter()
        .map(|h| h.path)
        .collect()
}

#[test]
fn find_and_pool_ranks_by_inbound_count_on_the_constant_token_key() {
    crate::test_process::run_test(None, || {
        // Both entries match BOTH tokens of the query -- the AND pool's primary
        // key is constant by construction -- so the inbound tie-break does all
        // the work: the widely referenced file outranks the island despite its
        // later manifest position.
        let root = unique_temp_dir("find-and-inbound");
        let m = Value::object(vec![(
            "entries",
            Value::object(vec![
                (
                    "src/Island.cs",
                    Value::object(vec![("purpose", Value::string("widget ledger store"))]),
                ),
                (
                    "src/Hub.cs",
                    Value::object(vec![("purpose", Value::string("widget ledger hub"))]),
                ),
            ]),
        )]);
        write_current_manifest(&root, &m).unwrap();
        let paths = find_ranked(&root, "widget ledger", &[("src/Hub.cs", 7)]);
        assert_eq!(paths, vec!["src/Hub.cs", "src/Island.cs"]);

        // The ranking reads the map, not the manifest: flipping which file
        // carries the references flips the order.
        let flipped = find_ranked(&root, "widget ledger", &[("src/Island.cs", 3)]);
        assert_eq!(flipped, vec!["src/Island.cs", "src/Hub.cs"]);
    })
}

#[test]
fn find_or_pool_ranks_tokens_matched_before_inbound_count() {
    crate::test_process::run_test(None, || {
        // OR pool: a three-token query no entry matches completely.
        // "rich.cs" matched TWO tokens but carries zero references;
        // "hub.cs" matched one token but is referenced 99 times. Tokens are
        // the primary key, so the extra text match wins and popularity cannot
        // buy the weaker text match the top row.
        let root = unique_temp_dir("find-or-tokens-first");
        let m = Value::object(vec![(
            "entries",
            Value::object(vec![
                (
                    "src/hub.cs",
                    Value::object(vec![("purpose", Value::string("alpha only"))]),
                ),
                (
                    "src/rich.cs",
                    Value::object(vec![("purpose", Value::string("alpha beta"))]),
                ),
            ]),
        )]);
        write_current_manifest(&root, &m).unwrap();
        let r = find_in_manifest_detailed(
            &root,
            "alpha beta zeta",
            &[("src/hub.cs".to_string(), 99)].into_iter().collect(),
        )
        .unwrap();
        assert!(
            r.fallback,
            "no entry matches every token: the OR pool answers"
        );
        let paths: Vec<&str> = r.hits.iter().map(|h| h.path.as_str()).collect();
        assert_eq!(paths, vec!["src/rich.cs", "src/hub.cs"], "tokens primary");

        // Same pool, equal hit counts: NOW inbound decides.
        let m2 = Value::object(vec![(
            "entries",
            Value::object(vec![
                (
                    "src/plain.cs",
                    Value::object(vec![("purpose", Value::string("alpha here"))]),
                ),
                (
                    "src/popular.cs",
                    Value::object(vec![("purpose", Value::string("alpha too"))]),
                ),
            ]),
        )]);
        write_current_manifest(&root, &m2).unwrap();
        let paths2 = find_ranked(
            &root,
            "alpha zeta",
            &[("src/popular.cs", 9), ("src/plain.cs", 1)],
        );
        assert_eq!(paths2, vec!["src/popular.cs", "src/plain.cs"]);
    })
}

#[test]
fn find_full_tie_keeps_manifest_order() {
    crate::test_process::run_test(None, || {
        // Every key equal -- tokens AND a populated inbound map reading the
        // same count everywhere -- so the comparator returns Equal throughout
        // and stability must hand back exactly the manifest's on-disk order.
        let root = unique_temp_dir("find-full-tie");
        let m = Value::object(vec![(
            "entries",
            Value::object(vec![
                (
                    "src/first.cs",
                    Value::object(vec![("purpose", Value::string("twin widget"))]),
                ),
                (
                    "src/second.cs",
                    Value::object(vec![("purpose", Value::string("twin widget"))]),
                ),
                (
                    "src/third.cs",
                    Value::object(vec![("purpose", Value::string("twin widget"))]),
                ),
            ]),
        )]);
        write_current_manifest(&root, &m).unwrap();
        let tied = [
            ("src/first.cs", 4usize),
            ("src/second.cs", 4),
            ("src/third.cs", 4),
        ];
        let paths = find_ranked(&root, "twin widget", &tied);
        assert_eq!(paths, vec!["src/first.cs", "src/second.cs", "src/third.cs"]);
    })
}

#[test]
fn find_with_an_empty_map_returns_todays_order() {
    crate::test_process::run_test(None, || {
        // No graph, no ranking: the AND pool keeps manifest iteration order,
        // and the OR pool still sorts by hits alone with manifest-order ties --
        // byte for byte what `find_in_manifest` answered before the map
        // existed.
        let root = unique_temp_dir("find-empty-map");

        // AND pool: both full matches sit on equal keys (every count reads 0),
        // so stability hands back manifest order -- "second" stays ahead of
        // "first", as on disk.
        let m = Value::object(vec![(
            "entries",
            Value::object(vec![
                (
                    "src/second.cs",
                    Value::object(vec![("purpose", Value::string("alpha beta"))]),
                ),
                (
                    "src/first.cs",
                    Value::object(vec![("purpose", Value::string("beta alpha"))]),
                ),
                (
                    "src/partial.cs",
                    Value::object(vec![("purpose", Value::string("alpha only"))]),
                ),
            ]),
        )]);
        write_current_manifest(&root, &m).unwrap();
        assert_eq!(
            find_ranked(&root, "alpha beta", &[]),
            vec!["src/second.cs", "src/first.cs"]
        );

        // OR pool: no entry matches every token of the three-token query.
        // Hits primary: the two-hit entry leads; the one-hit ties keep
        // manifest order behind it; the zero-hit entry stays out. Paths carry
        // no token substrings -- the haystack includes the path, and this
        // test wants the PURPOSE text deciding every hit count.
        let m2 = Value::object(vec![(
            "entries",
            Value::object(vec![
                (
                    "src/a.cs",
                    Value::object(vec![("purpose", Value::string("alpha four"))]),
                ),
                (
                    "src/b.cs",
                    Value::object(vec![("purpose", Value::string("beta five"))]),
                ),
                (
                    "src/c.cs",
                    Value::object(vec![("purpose", Value::string("alpha beta six"))]),
                ),
                (
                    "src/d.cs",
                    Value::object(vec![("purpose", Value::string("seven"))]),
                ),
            ]),
        )]);
        write_current_manifest(&root, &m2).unwrap();
        assert_eq!(
            find_ranked(&root, "alpha beta gamma", &[]),
            vec!["src/c.cs", "src/a.cs", "src/b.cs"]
        );
    })
}

// -- git_head -----------------------------------------------------

#[test]
fn git_head_is_none_outside_a_repo() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("nogit-head");
        assert_eq!(git_head(&root), None);
    })
}

// -- scope_for ------------------------------------------------------

#[test]
fn scope_for_prefers_explicit_dirs_then_registry_then_dot() {
    crate::test_process::run_test(None, || {
        let _guard = REGISTRY_ENV_LOCK.lock().unwrap();
        let scoped = unique_temp_dir("scope-scoped");
        let unscoped = unique_temp_dir("scope-unscoped");
        let reg_dir = unique_temp_dir("scope-reg");
        let reg_path = reg_dir.join("repos.json");
        fs::write(
            &reg_path,
            serde_json::json!({
                "roots": [{
                    "root": scoped.to_str().unwrap(),
                    "kind": "git",
                    "scope": ["src", "app"],
                }],
            })
            .to_string(),
        )
        .unwrap();

        env::set_var("SCOUT_REGISTRY", &reg_path);
        {
            assert_eq!(
                scope_for(&scoped, None).unwrap(),
                vec!["src".to_string(), "app".to_string()]
            );
            assert_eq!(scope_for(&unscoped, None).unwrap(), vec![".".to_string()]);
            let explicit = vec!["a".to_string(), "b".to_string()];
            assert_eq!(scope_for(&scoped, Some(&explicit)).unwrap(), explicit);
        }
        env::remove_var("SCOUT_REGISTRY");
    })
}
