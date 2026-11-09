//! The live worktree set of one repository, from Git's administrative
//! folders.
//!
//! A worktree is live when Git would keep its administrative folder: the
//! common folder itself, a folder under `worktrees/` that holds a `locked`
//! file, or one whose `gitdir` names a path that exists. Every other entry is
//! dead, which is what lets a cleanup remove a removed worktree's copies.
//!
//! The read only lists and tests Git paths, and reads one bounded regular
//! `gitdir` file for each entry. It starts no Git process and writes nothing.
//! An error other than not-found makes the whole set unreadable, so no caller
//! removes a file on a set it could not read in full.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::unix::key;
use crate::freshness::record::owner_of_git_dir;

/// The largest `gitdir` file the scan reads. A longer one is unreadable, so a
/// planted large file cannot make a read wait.
const MAX_GITDIR: u64 = 64 * 1024;

/// The live set could not be read in full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Unreadable;

/// Every key of a live worktree of the repository whose common Git directory is
/// `common`.
pub(super) fn live_keys(common: &Path) -> Result<BTreeSet<String>, Unreadable> {
    count_scan();
    let mut keys = BTreeSet::new();
    keys.insert(key_of_dir(common));
    let worktrees = common.join("worktrees");
    let entries = match fs::read_dir(&worktrees) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(keys),
        Err(_) => return Err(Unreadable),
    };
    for entry in entries {
        let entry = entry.map_err(|_| Unreadable)?;
        let folder = entry.path();
        match fs::symlink_metadata(&folder) {
            Ok(meta) if meta.file_type().is_dir() => {}
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return Err(Unreadable),
        }
        if is_live_folder(&folder)? {
            keys.insert(key_of_dir(&folder));
        }
    }
    Ok(keys)
}

/// Whether one worktree key is live now. A set that cannot be read counts as
/// live, so a cleanup removes nothing it cannot justify.
pub(super) fn is_live(common: &Path, worktree: &str) -> bool {
    match live_keys(common) {
        Ok(keys) => keys.contains(worktree),
        Err(Unreadable) => true,
    }
}

/// One entry of `worktrees/`: live through its `locked` file or a `gitdir` that
/// names an existing path.
fn is_live_folder(folder: &Path) -> Result<bool, Unreadable> {
    match fs::symlink_metadata(folder.join("locked")) {
        Ok(_) => return Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(Unreadable),
    }
    let gitdir = folder.join("gitdir");
    match fs::symlink_metadata(&gitdir) {
        Ok(meta) if meta.file_type().is_file() && meta.len() <= MAX_GITDIR => {}
        Ok(_) => return Err(Unreadable),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(Unreadable),
    }
    let mut bytes = fs::read(&gitdir).map_err(|_| Unreadable)?;
    while matches!(bytes.last(), Some(b'\n' | b'\r')) {
        bytes.pop();
    }
    if bytes.is_empty() {
        return Ok(false);
    }
    let named = Path::new(OsStr::from_bytes(&bytes));
    let target = if named.is_absolute() {
        named.to_path_buf()
    } else {
        folder.join(named)
    };
    match fs::symlink_metadata(&target) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(Unreadable),
    }
}

/// The key of one Git administrative folder, through the same function the
/// reader uses for its own key.
pub(super) fn key_of_dir(dir: &Path) -> String {
    key(owner_of_git_dir(dir).as_bytes())
}

#[cfg(test)]
thread_local! {
    static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(in crate::freshness) fn scans() -> usize {
    SCANS.with(std::cell::Cell::get)
}

#[cfg(test)]
pub(in crate::freshness) fn reset_scans() {
    SCANS.with(|slot| slot.set(0));
}

#[cfg(test)]
fn count_scan() {
    SCANS.with(|slot| slot.set(slot.get() + 1));
}

#[cfg(not(test))]
fn count_scan() {}
