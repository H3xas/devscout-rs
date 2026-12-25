use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{claim::Claim, identity::Identity, metadata, unreadable, IndexStore};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Claimed,
    ArtifactsRemoved,
    LockUnlinked,
}

#[derive(PartialEq, Eq)]
struct Dead {
    admin: Identity,
    gitdir: String,
    pointer: Identity,
    common_pointer: Identity,
    scout: Identity,
    namespace: Identity,
}

fn dead(admin: &Path, common: &Path) -> io::Result<Option<Dead>> {
    match fs::symlink_metadata(admin.join("locked")) {
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    if metadata::common(admin)? != common || admin == common {
        return Ok(None);
    }
    let gitdir = metadata::declaration(&admin.join("gitdir"))?;
    let target = admin.join(&gitdir);
    if target.file_name() != Some(std::ffi::OsStr::new(".git")) {
        return Err(unreadable());
    }
    match fs::symlink_metadata(&target) {
        Ok(_) => Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let namespace = admin
                .join(crate::layout::SCOUT_DIR)
                .join(crate::layout::INDEX_DIR);
            metadata::optional_directory(&admin.join(crate::layout::SCOUT_DIR))?;
            if !metadata::optional_directory(&namespace)? {
                return Ok(None);
            }
            Ok(Some(Dead {
                admin: Identity::named(admin)?,
                gitdir,
                pointer: Identity::named(&admin.join("gitdir"))?,
                common_pointer: Identity::named(&admin.join("commondir"))?,
                scout: Identity::named(&admin.join(crate::layout::SCOUT_DIR))?,
                namespace: Identity::named(&namespace)?,
            }))
        }
        Err(e) => Err(e),
    }
}

struct Entry {
    path: PathBuf,
    identity: Identity,
    directory: bool,
}

fn inventory(directory: &Path, entries: &mut Vec<Entry>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let meta = fs::symlink_metadata(&path)?;
        if metadata::indirect(&meta) || !(meta.is_dir() || meta.is_file()) {
            return Err(unreadable());
        }
        if meta.is_dir() {
            inventory(&path, entries)?;
        }
        entries.push(Entry {
            identity: Identity::named(&path)?,
            path,
            directory: meta.is_dir(),
        });
    }
    Ok(())
}

fn remove(
    admin: &Path,
    common: &Path,
    observed: &Dead,
    checkpoint: &mut dyn FnMut(&Path, Step) -> io::Result<()>,
) -> io::Result<()> {
    let namespace = admin
        .join(crate::layout::SCOUT_DIR)
        .join(crate::layout::INDEX_DIR);
    let mut entries = Vec::new();
    inventory(&namespace, &mut entries)?;
    let claim = Claim::try_existing(&namespace)?;
    checkpoint(admin, Step::Claimed)?;
    if dead(admin, common)?.as_ref() != Some(observed) {
        return Err(unreadable());
    }
    claim.validate()?;
    let lock = namespace.join(crate::layout::MAP_LOCK_FILE);
    for entry in entries {
        if entry.path == lock {
            continue;
        }
        if Identity::named(&entry.path)? != entry.identity {
            return Err(unreadable());
        }
        if entry.directory {
            fs::remove_dir(entry.path)?;
        } else {
            fs::remove_file(entry.path)?;
        }
    }
    checkpoint(admin, Step::ArtifactsRemoved)?;
    claim.validate()?;
    if dead(admin, common)?.as_ref() != Some(observed) {
        return Err(unreadable());
    }
    claim.unlink_dead()?;
    checkpoint(admin, Step::LockUnlinked)?;
    fs::remove_dir(namespace)?;
    drop(claim);
    Ok(())
}

pub(crate) fn sweep(store: &IndexStore) {
    let _ = sweep_with(store, &mut |_, _| Ok(()));
}

pub(super) fn sweep_with(
    store: &IndexStore,
    checkpoint: &mut dyn FnMut(&Path, Step) -> io::Result<()>,
) -> Vec<io::Result<()>> {
    let Some(common) = &store.common else {
        return Vec::new();
    };
    let worktrees = common.join("worktrees");
    let Ok(true) = metadata::optional_directory(&worktrees) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(worktrees) else {
        return Vec::new();
    };
    let candidates = entries
        .map(|entry| {
            let path = entry?.path();
            if !metadata::optional_directory(&path)? {
                return Err(unreadable());
            }
            Ok(path)
        })
        .collect::<io::Result<Vec<_>>>();
    let Ok(candidates) = candidates else {
        return Vec::new();
    };
    let candidates = candidates
        .into_iter()
        .map(|admin| {
            let state = dead(&admin, common);
            (admin, state)
        })
        .collect::<Vec<_>>();
    let mut outcomes = Vec::new();
    for (admin, state) in candidates {
        if let Ok(Some(state)) = state {
            outcomes.push(remove(&admin, common, &state, checkpoint));
        }
    }
    outcomes
}
