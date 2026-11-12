use super::*;

#[test]
fn freshness_cause_ac_5_digest_read_transition_overrides_parse_failure() {
    crate::test_process::run_test(None, || {
        let root = super::tests::scratch("digest-parse-transition");
        let path = digest_path(&root).unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{").unwrap();
        assert_eq!(read_digests_strict(&root), Err(DigestReadError::Unreadable));
        assert_eq!(
            read_digests_bracketed(&root, &mut |p| {
                fs::remove_file(p).unwrap();
            }),
            Err(DigestReadError::Changed)
        );
    })
}

#[test]
fn freshness_cause_ac_5_digest_read_transition_overrides_unknown_format() {
    crate::test_process::run_test(None, || {
        let root = super::tests::scratch("digest-format-transition");
        write_digests(&root, "generation", &BTreeMap::new()).unwrap();
        let path = digest_path(&root).unwrap();
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["version"] = serde_json::json!(999);
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(
            read_digests_strict(&root),
            Err(DigestReadError::UnknownFormat)
        );
        assert_eq!(
            read_digests_bracketed(&root, &mut |p| {
                fs::remove_file(p).unwrap();
            }),
            Err(DigestReadError::Changed)
        );
    })
}

#[test]
fn freshness_cause_ac_5_digest_read_replacement_and_creation() {
    crate::test_process::run_test(None, || {
        let root = super::tests::scratch("digest-transition");
        write_digests(&root, "generation", &BTreeMap::new()).unwrap();
        assert_eq!(
            read_digests_bracketed(&root, &mut |p| {
                let copy = p.with_extension("copy");
                fs::copy(p, &copy).unwrap();
                fs::rename(copy, p).unwrap();
            }),
            Err(DigestReadError::Changed)
        );
        fs::remove_file(digest_path(&root).unwrap()).unwrap();
        assert_eq!(read_digests_strict(&root), Err(DigestReadError::Missing));
        assert_eq!(
            read_digests_bracketed(&root, &mut |_| {
                write_digests(&root, "new", &BTreeMap::new()).unwrap();
            }),
            Err(DigestReadError::Changed)
        );
    })
}

#[test]
fn freshness_cause_ac_1_present_unreadable_table_is_not_missing() {
    crate::test_process::run_test(None, || {
        let root = super::tests::scratch("digest-directory");
        fs::create_dir_all(digest_path(&root).unwrap()).unwrap();
        assert_eq!(read_digests_strict(&root), Err(DigestReadError::Unreadable));
    })
}

#[test]
fn freshness_cause_ac_5_digest_read_transition_overrides_read_failure() {
    crate::test_process::run_test(None, || {
        let root = super::tests::scratch("digest-unreadable-transition");
        fs::create_dir_all(digest_path(&root).unwrap()).unwrap();
        assert_eq!(
            read_digests_bracketed(&root, &mut |p| fs::remove_dir(p).unwrap()),
            Err(DigestReadError::Changed)
        );
    })
}

#[test]
fn non_utf8_paths_ac_5_digest_path_failure_keeps_transition_precedence() {
    crate::test_process::run_test(None, || {
        for key in ["\0unix:ff00", "\0unix:666f6f2e6373", "../outside.cs"] {
            let root = super::tests::scratch("digest-path-transition");
            write_digests(&root, "generation", &BTreeMap::new()).unwrap();
            let path = digest_path(&root).unwrap();
            let mut value: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            value["files"][key] = serde_json::json!("digest");
            fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
            assert_eq!(read_digests_strict(&root), Err(DigestReadError::Unreadable));
            assert_eq!(
                read_digests_bracketed(&root, &mut |p| fs::remove_file(p).unwrap()),
                Err(DigestReadError::Changed)
            );
        }
    })
}
