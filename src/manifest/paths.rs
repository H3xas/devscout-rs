use super::Value;

/// The canonical source-path key representation in current manifests.
pub const PATH_ENCODING: &str = "unix-hex-v1";

/// Whether all source entries declare the current validated path representation.
#[must_use]
pub fn has_current_paths(value: &Value) -> bool {
    value.get("path_encoding").and_then(Value::as_str) == Some(PATH_ENCODING)
        && value
            .get("entries")
            .and_then(Value::as_object)
            .is_some_and(|entries| {
                entries
                    .iter()
                    .all(|(key, _)| crate::repo_path::RepoPath::from_key(key).is_ok())
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_find_searches_the_display_path_without_searching_storage_keys() {
        crate::test_process::run_test(None, || {
            let root = crate::test_process::fresh_dir("manifest-native-find");
            let key = crate::repo_path::RepoPath::from_bytes(b"src/collide-\xff.cs")
                .unwrap()
                .key();
            super::super::test_support::write_current_manifest(
                &root,
                &Value::object(vec![(
                    "entries",
                    Value::object(vec![(&key, Value::object(vec![]))]),
                )]),
            )
            .unwrap();
            let hits = crate::manifest::find_in_manifest(&root, "collide").unwrap();
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].path, key);
            assert!(crate::manifest::find_in_manifest(&root, "636f6c6c696465")
                .unwrap()
                .is_empty());
        })
    }
}
