//! Status hits that are no change.
//!
//! `status` compares a file without the repository's own content filter. After
//! a touch, a file that such a filter converts is therefore a hit with the same
//! bytes. The digest table alone cannot clear it: an edit that a `map` already
//! read has an equal digest too. A hit is cleared only when the prior `map` of
//! this worktree read the same bytes at the same HEAD while the file was no hit.
//!
//! Only the compiler facts use this. The record of a `map` keeps every hit, so
//! a query compares the bytes of the file itself.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::record::{read_digests, sha256_hex, Record};
use super::relevance::is_indexed_path;
use super::status::StatusPaths;

/// The hits of `status` that `prior` shows to be unchanged since `head`, each
/// with the digest of the bytes that the running `map` read.
///
/// `prior` is the record of this worktree's last `map`, and `digests` holds
/// the bytes that the running `map` read. It must not have written them yet.
pub(crate) fn unchanged(
    root: &Path,
    prior: Option<&Record>,
    head: Option<&str>,
    status: Option<&StatusPaths>,
    digests: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let proven = || {
        let hits = &status?.utf8;
        let prior = prior.filter(|_| !hits.is_empty())?;
        let changed = prior.dirty_at_map.as_ref()?;
        if head.is_none() || prior.indexed_head.as_deref() != head {
            return None;
        }
        let before = read_digests(root).filter(|table| table.generation == prior.generation)?;
        let same = |path: &String| {
            let now = digests.get(path)?;
            // A record of an earlier version lists no change below a folder that
            // the walk skips, even if that folder is a scope.
            let listed = is_indexed_path(path, &[".".to_string()]);
            let same = before.files.get(path) == Some(now) && !changed.contains(path);
            (listed && same).then(|| (path.clone(), now.clone()))
        };
        Some(hits.iter().filter_map(same).collect())
    };
    proven().unwrap_or_default()
}

/// Whether `path` is one of the `unchanged` hits and still has its bytes. The
/// caller asks after the `status` that reported the hit.
pub(crate) fn still_unchanged(
    root: &Path,
    unchanged: &BTreeMap<String, String>,
    path: &str,
) -> bool {
    let read = || {
        let file = crate::repo_path::source_path(root, path).ok()?;
        fs::symlink_metadata(&file).ok()?.is_file().then_some(())?;
        Some(sha256_hex(&fs::read(file).ok()?))
    };
    unchanged
        .get(path)
        .is_some_and(|digest| read().as_ref() == Some(digest))
}
