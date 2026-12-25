use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::StoreAdmissionError;

mod filename;
mod git;
mod identity;
mod paths;

pub(super) fn admit(store: &Path) -> Result<(), StoreAdmissionError> {
    if store.as_os_str().is_empty() {
        return Ok(());
    }
    check(store).map_err(|error| match error {
        Some(tracked) => StoreAdmissionError::Tracked {
            store: store.to_owned(),
            tracked,
        },
        None => StoreAdmissionError::CheckFailed {
            store: store.to_owned(),
        },
    })
}

fn check(store: &Path) -> Result<(), Option<PathBuf>> {
    let Some(path) = filename::filesystem_path(store).map_err(|()| None)? else {
        return Ok(());
    };
    let candidates = paths::candidates(&path).map_err(|_| None)?;
    let mut owners: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for path in candidates {
        if let Some(owner) = paths::owner(&path).map_err(|_| None)? {
            owners.entry(owner).or_default().push(path);
        }
    }
    for (owner, paths) in owners {
        // Reading all entries also covers case and native filesystem aliases that
        // a literal Git pathspec would not select on a case-insensitive volume.
        let entries = git::entries(&owner).map_err(|()| None)?;
        let paths: Vec<_> = paths.into_iter().map(identity::Identity::new).collect();
        for entry in entries {
            let indexed = owner.join(entry.path);
            let indexed_identity = identity::Identity::new(indexed.clone());
            for path in &paths {
                if path
                    .matches(&indexed_identity, entry.symlink)
                    .map_err(|()| None)?
                {
                    return Err(Some(indexed));
                }
            }
        }
    }
    Ok(())
}
