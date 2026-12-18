use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::layout::{MANIFEST_FILE, SCOUT_DIR};
use crate::repo::{git_common_dir, scout_dir};

use super::{manifest_json, normalize_settings_entry, read_json_value, write_manifest_json, Value};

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

/// Validated replacement destinations and the prior manifest data available to map.
pub(crate) struct MapManifests {
    primary_path: PathBuf,
    primary: Option<Value>,
    legacy_prior: Option<Value>,
    legacy_write: Option<(PathBuf, String)>,
}

impl MapManifests {
    /// Validate both lookup paths under the writer lock.
    pub(crate) fn prepare(root: &Path) -> io::Result<Self> {
        let local = scout_dir(&fs::canonicalize(root)?).join(MANIFEST_FILE);
        let shared = match git_common_dir(root) {
            Some(common) => fs::canonicalize(common)?
                .join(SCOUT_DIR)
                .join(MANIFEST_FILE),
            None => local.clone(),
        };
        let allowed = [shared.as_path(), local.as_path()];
        let primary_error =
            || io::Error::other(format!("cannot validate manifest at {}", shared.display()));
        let legacy_error = || {
            io::Error::other(format!(
                "cannot validate legacy manifest at {}. Both copies may retain settings. \
                 Secure both copies, repair or safely remove the legacy manifest, and retry",
                local.display()
            ))
        };
        let (primary_path, primary_exists) =
            replacement_path(&shared, &allowed).map_err(|_| primary_error())?;
        let legacy = if shared == local {
            None
        } else {
            let (path, exists) = replacement_path(&local, &allowed).map_err(|_| legacy_error())?;
            if exists && path != primary_path {
                let value = read_json_value(&path).map_err(|_| legacy_error())?;
                Some((path, value))
            } else {
                None
            }
        };
        let primary = if primary_exists {
            let value = read_json_value(&primary_path).map_err(|_| primary_error())?;
            if value.get("path_encoding").and_then(Value::as_str) == Some(PATH_ENCODING)
                && !has_current_paths(&value)
            {
                return Err(io::Error::other(crate::repo_path::INVALID_ENCODING));
            }
            Some(value)
        } else {
            None
        };
        let legacy_prior = legacy
            .as_ref()
            .filter(|_| primary.is_none())
            .map(|(_, value)| value.clone());
        let legacy_write = if let Some((path, mut value)) = legacy {
            validate_and_normalize_legacy(&mut value).map_err(|_| legacy_error())?;
            Some((path, manifest_json(&value).map_err(|_| legacy_error())?))
        } else {
            None
        };
        Ok(Self {
            primary_path,
            primary,
            legacy_prior,
            legacy_write,
        })
    }

    pub(crate) fn primary(&self) -> Option<&Value> {
        self.primary.as_ref()
    }

    pub(crate) fn prior(&self) -> Option<&Value> {
        self.primary().or(self.legacy_prior.as_ref())
    }

    pub(crate) fn publish(self, primary: &str) -> io::Result<()> {
        publish_manifest(&self.primary_path, primary)?;
        if let Some((path, json)) = self.legacy_write {
            publish_manifest(&path, &json)?;
        }
        Ok(())
    }
}

fn publish_manifest(path: &Path, json: &str) -> io::Result<()> {
    write_manifest_json(path, json).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "cannot replace manifest at {}: {}",
                path.display(),
                error.kind()
            ),
        )
    })
}

// Resolve replacement names. Hard links have independent names and each needs its own rename.
fn replacement_path(path: &Path, allowed: &[&Path; 2]) -> io::Result<(PathBuf, bool)> {
    let unsafe_path = || io::Error::new(io::ErrorKind::InvalidData, "unsafe manifest path");
    let parent = path.parent().ok_or_else(unsafe_path)?;
    let parent = match fs::symlink_metadata(parent) {
        Ok(_) => fs::canonicalize(parent)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((path.to_owned(), false))
        }
        Err(error) => return Err(error),
    };
    let path = parent.join(MANIFEST_FILE);
    if !allowed.contains(&path.as_path()) {
        return Err(unsafe_path());
    }
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((path, false)),
        Err(error) => return Err(error),
    };
    if metadata.is_file() {
        return Ok((path, true));
    }
    if metadata.is_symlink() {
        let target = fs::canonicalize(path)?;
        if allowed.contains(&target.as_path()) && fs::metadata(&target)?.is_file() {
            return Ok((target, true));
        }
    }
    Err(unsafe_path())
}

fn validate_and_normalize_legacy(value: &mut Value) -> Result<(), ()> {
    if !has_current_paths(value) {
        return Err(());
    }
    let Value::Object(fields) = value else {
        return Err(());
    };
    let unique = |key| fields.iter().filter(|(name, _)| name == key).count() == 1;
    if !unique("path_encoding") || !unique("entries") {
        return Err(());
    }
    let Some((_, Value::Object(entries))) = fields.iter_mut().find(|(name, _)| name == "entries")
    else {
        return Err(());
    };
    let mut keys = HashSet::new();
    for (path, entry) in entries {
        if entry.as_object().is_none() || !keys.insert(path.as_str()) {
            return Err(());
        }
        normalize_settings_entry(path, entry);
    }
    Ok(())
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
