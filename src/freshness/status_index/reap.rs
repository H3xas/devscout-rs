//! Removal of the status files a removed worktree left behind.
//!
//! The cleanup of one read removes the files of every key it can prove dead. It
//! takes the exclusive lock of that key's reader lock before it removes
//! anything, checks that the locked file is still the file at the name, and
//! checks the key's liveness again, so a worktree that comes back, or a read
//! that starts in another process, keeps its files. Every lock is a try: a
//! held lock leaves the key for a later read.
//!
//! A key the live set still holds is never locked, so the cleanup of one
//! worktree never makes a read in a live worktree fall back.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use super::liveness::{is_live, live_keys};
use super::names::{classify, key_of, readers_name};
use super::test_support::{self, Point};
use super::unix::{open_regular, same_file};

/// Removes the files of every dead worktree key that `listing` names, except
/// the reader's own key.
///
/// `listing` is the status directory's own listing, read once by the caller.
/// Nothing is removed when no other key appears, or when the live set cannot be
/// read.
pub(super) fn remove_dead(dir: &Path, listing: &[String], own: &str, common: &Path) {
    let named: BTreeSet<&str> = listing
        .iter()
        .filter_map(|name| key_of(name))
        .filter(|worktree| *worktree != own)
        .collect();
    if named.is_empty() {
        return;
    }
    let Ok(live) = live_keys(common) else {
        return;
    };
    test_support::at(Point::AfterLiveScan);
    for worktree in named {
        if live.contains(worktree) {
            continue;
        }
        remove_one(dir, listing, worktree, common);
    }
}

/// Removes one dead key's files under that key's exclusive lock, or leaves them
/// when the lock is held, when the locked file was replaced, or when the key is
/// live again.
fn remove_one(dir: &Path, listing: &[String], worktree: &str, common: &Path) {
    let readers = dir.join(readers_name(worktree));
    let Some(file) = open_regular(&readers) else {
        return;
    };
    if file.try_lock().is_err() {
        return;
    }
    if same_file(&readers, &file) && !is_live(common, worktree) {
        for name in listing {
            if classify(name, worktree).is_some() {
                let _ = fs::remove_file(dir.join(name));
            }
        }
        let _ = fs::remove_file(&readers);
    }
    let _ = file.unlock();
}
