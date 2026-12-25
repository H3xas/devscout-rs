use super::*;
use std::fs as test_fs;

fn unique_temp_dir(prefix: &str) -> crate::test_process::TestPath {
    crate::test_process::fresh_dir(&format!("scout-repo-rs-{prefix}"))
}

// -- resolve_path / normalize --------------------------------------

#[test]
fn resolve_path_collapses_dotdot_past_root() {
    crate::test_process::run_test(None, || {
        let cwd = env::current_dir().unwrap();
        let root = cwd.ancestors().last().unwrap();
        assert_eq!(resolve_path(&root.join("a/b/../../../c")), root.join("c"));
    })
}

#[test]
fn resolve_path_is_idempotent_on_absolute_input() {
    crate::test_process::run_test(None, || {
        let path = env::current_dir().unwrap().join("already/absolute/path");
        assert_eq!(resolve_path(&path), path);
    })
}

#[test]
fn dirname_of_root_is_root() {
    crate::test_process::run_test(None, || {
        assert_eq!(dirname(Path::new("/")), PathBuf::from("/"));
    })
}

// -- climb ------------------------------------------------------------

#[test]
fn climb_finds_marker_in_ancestor() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("climb-hit");
        test_fs::create_dir_all(root.join(".scout")).unwrap();
        test_fs::create_dir_all(root.join("src/deep")).unwrap();
        assert_eq!(
            climb(&root.join("src/deep"), ".scout"),
            Some(root.as_path().to_path_buf())
        );
    })
}

#[test]
fn climb_returns_none_without_a_match() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("climb-miss");
        test_fs::create_dir_all(root.join("src/deep")).unwrap();
        assert_eq!(
            climb(&root.join("src/deep"), ".nonexistent-marker-xyz"),
            None
        );
    })
}

// -- rel_path -----------------------------------------------------------

#[test]
fn rel_path_joins_with_forward_slash() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("relpath");
        let abs = root.join("src").join("deep").join("f.ts");
        assert_eq!(rel_path(&root, &abs), "src/deep/f.ts");
    })
}

#[test]
fn rel_path_on_a_path_not_under_root_does_not_panic() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("relpath-mismatch-a");
        let other = unique_temp_dir("relpath-mismatch-b");
        // Must not panic; content is documented as unhardened/unspecified.
        let _ = rel_path(&root, &other);
    })
}

// -- git_dir_for / git_common_dir on a plain (non-git) dir --------------

#[test]
fn git_dir_for_none_without_dot_git() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("nogit");
        assert_eq!(git_dir_for(&root), None);
        assert_eq!(git_common_dir(&root), None);
    })
}

#[test]
fn git_dir_for_a_plain_directory_dot_git() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("plaingit");
        test_fs::create_dir_all(root.join(".git")).unwrap();
        assert_eq!(git_dir_for(&root), Some(root.as_path().join(".git")));
        assert_eq!(git_common_dir(&root), Some(root.as_path().join(".git")));
    })
}

#[test]
fn git_dir_for_parses_gitdir_pointer_file() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("ptrgit");
        let target = unique_temp_dir("ptrgit-target");
        test_fs::write(root.join(".git"), format!("gitdir: {}\n", target.display())).unwrap();
        assert_eq!(git_dir_for(&root), Some(target.as_path().to_path_buf()));
    })
}

#[test]
fn git_common_dir_follows_commondir_file() {
    crate::test_process::run_test(None, || {
        let root = unique_temp_dir("commondir");
        let admin = root.join(".git-admin");
        test_fs::create_dir_all(&admin).unwrap();
        test_fs::write(root.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        let shared = unique_temp_dir("commondir-shared");
        test_fs::write(admin.join("commondir"), format!("{}\n", shared.display())).unwrap();
        assert_eq!(git_common_dir(&root), Some(shared.as_path().to_path_buf()));
    })
}

// -- JSON reader ----------------------------------------------------

#[test]
fn json_parses_object_array_string_number_bool_null() {
    crate::test_process::run_test(None, || {
        let v = json::parse(r#"{"a": [1, -2.5, "s", true, false, null]}"#).unwrap();
        match v {
            json::Value::Object(fields) => {
                assert_eq!(fields.len(), 1);
                assert_eq!(fields[0].0, "a");
                match &fields[0].1 {
                    json::Value::Array(items) => {
                        assert_eq!(items.len(), 6);
                        assert_eq!(items[0], json::Value::Number(1.0));
                        assert_eq!(items[1], json::Value::Number(-2.5));
                        assert_eq!(items[2], json::Value::String("s".to_string()));
                        assert_eq!(items[3], json::Value::Bool(true));
                        assert_eq!(items[4], json::Value::Bool(false));
                        assert_eq!(items[5], json::Value::Null);
                    }
                    other => panic!("expected array, got {other:?}"),
                }
            }
            other => panic!("expected object, got {other:?}"),
        }
    })
}

#[test]
fn json_parses_unicode_escape_and_surrogate_pair() {
    crate::test_process::run_test(None, || {
        // é -> 'e' with acute accent; the astral emoji requires a
        // surrogate pair (😀 -> U+1F600).
        let v = json::parse(r#""café 😀""#).unwrap();
        assert_eq!(v, json::Value::String("caf\u{e9} \u{1F600}".to_string()));
    })
}

#[test]
fn json_rejects_malformed_input() {
    crate::test_process::run_test(None, || {
        assert!(json::parse("{ not json").is_err());
        assert!(json::parse("").is_err());
        assert!(json::parse("{\"a\": }").is_err());
    })
}

#[test]
fn entry_from_json_defaults_missing_fields() {
    crate::test_process::run_test(None, || {
        let v = json::parse(r#"{"root": "/x", "kind": "git"}"#).unwrap();
        let entry = entry_from_json(&v);
        assert_eq!(
            entry,
            RegistryEntry {
                root: "/x".to_string(),
                kind: "git".to_string(),
                label: None,
                scope: vec![],
                initialized: String::new(),
                last_seen: String::new(),
            }
        );
    })
}

#[test]
fn entry_from_json_reads_a_full_entry() {
    crate::test_process::run_test(None, || {
        let v = json::parse(
        r#"{"root": "/x", "kind": "git", "label": "lbl", "scope": ["a", "b"], "initialized": "2026-01-01", "last_seen": "2026-01-02"}"#,
    )
    .unwrap();
        let entry = entry_from_json(&v);
        assert_eq!(entry.root, "/x");
        assert_eq!(entry.label, Some("lbl".to_string()));
        assert_eq!(entry.scope, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(entry.initialized, "2026-01-01");
        assert_eq!(entry.last_seen, "2026-01-02");
    })
}
