use std::io::{self, Write};
use std::path::Path;

use crate::index_store::IndexStore;
use crate::layout::{MANIFEST_FILE, SCOUT_DIR};

use super::{legacy_manifest_path, manifest_path, read_manifest_at, Value};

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

pub(crate) fn read_manifest_for_map(root: &Path) -> io::Result<Option<Value>> {
    let path = manifest_path(root)?;
    let value = read_manifest_at(&path).map_err(|_| {
        io::Error::other(format!(
            "cannot validate manifest at {}",
            crate::printable::path(&path)
        ))
    })?;
    if value.as_ref().is_some_and(|value| {
        value.get("path_encoding").and_then(Value::as_str) == Some(PATH_ENCODING)
            && !has_current_paths(value)
    }) {
        return Err(io::Error::other(crate::repo_path::INVALID_ENCODING));
    }
    Ok(value)
}

pub(crate) fn notice_retired_manifests(store: &IndexStore) {
    let Some(common) = &store.common else {
        return;
    };
    let paths = [
        legacy_manifest_path(&store.root),
        common.join(SCOUT_DIR).join(MANIFEST_FILE),
    ];
    let present: Vec<_> = paths
        .iter()
        .filter(|path| path.symlink_metadata().is_ok())
        .map(|path| format!("{:?}", crate::repo::git_path(path)))
        .collect();
    if !present.is_empty() {
        let _ = writeln!(
            io::stderr().lock(),
            "devscout map: retired Git manifests may contain settings excerpts. Delete these files to remove the excerpts: {}",
            present.join(", ")
        );
    }
}

#[cfg(test)]
mod tests {
    // The display text represents a raw-byte Unix filename.
    #[cfg(unix)]
    #[test]
    fn native_find_searches_the_display_path_without_searching_storage_keys() {
        use super::Value;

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
