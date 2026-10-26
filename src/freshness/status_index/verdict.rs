//! What one read decides about its snapshot.
//!
//! A snapshot is kept only when Git changed nothing but stat data and the
//! extensions on the permitted list. The comparison masks the stat fields and
//! requires every other byte to be equal, so a kept copy differs from the real
//! index in the fields Git may refresh and nowhere else.

use std::path::Path;

use super::frame::{self, Entry, Extension, Frame, Stop};
use super::split;

/// The extensions Git may add to, change or drop in a snapshot.
///
/// The fsmonitor token and the untracked cache are refreshed on each status,
/// and the end-of-entries block is derived from those headers, so it changes
/// whenever one of them does.
pub(super) const PERMITTED: [&[u8; 4]; 3] = [b"FSMN", b"UNTR", b"EOIE"];

/// What one read decided about its snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Only the stat fields differ, so the snapshot stays the kept copy.
    StatOnly,
    /// Only a permitted extension differs, so the snapshot stays the kept
    /// copy.
    PermittedExtension,
    /// Something Git may not refresh differs, so the snapshot is dropped.
    Different,
    /// An input could not be read, so the snapshot is dropped.
    Stop,
}

impl Verdict {
    /// Whether this verdict keeps the snapshot as the worktree's copy.
    pub(super) fn keeps(self) -> bool {
        matches!(self, Verdict::StatOnly | Verdict::PermittedExtension)
    }
}

/// Decides the verdict for one snapshot against the bytes it was made from.
pub(super) fn compare(source: &[u8], snapshot: &[u8], common: &Path) -> Verdict {
    if !sha1_objects(common) {
        return Verdict::Stop;
    }
    match judge(source, snapshot, common) {
        Ok(verdict) => verdict,
        Err(Stop) => Verdict::Stop,
    }
}

fn judge(source: &[u8], snapshot: &[u8], git_dir: &Path) -> Result<Verdict, Stop> {
    let source = split::resolve(frame::parse(source)?, git_dir)?;
    let snapshot = split::resolve(frame::parse(snapshot)?, git_dir)?;
    Ok(decide(&source, &snapshot))
}

/// The comparison itself, over two framed indexes.
fn decide(source: &Frame, snapshot: &Frame) -> Verdict {
    if source.version != snapshot.version || source.entries.len() != snapshot.entries.len() {
        return Verdict::Different;
    }
    if !same_entries(&source.entries, &snapshot.entries) {
        return Verdict::Different;
    }
    let (source_plain, source_permitted) = partition(&source.extensions);
    let (snapshot_plain, snapshot_permitted) = partition(&snapshot.extensions);
    if source_plain != snapshot_plain {
        return Verdict::Different;
    }
    if source_permitted == snapshot_permitted {
        Verdict::StatOnly
    } else {
        Verdict::PermittedExtension
    }
}

/// Whether each entry pair agrees everywhere the mask leaves bytes.
///
/// The pairs are taken in path and stage order on both sides, so a rebuilt
/// split original and the whole index Git wrote for it line up even where the
/// two files lay their entries out differently.
fn same_entries(source: &[Entry], snapshot: &[Entry]) -> bool {
    let mut left: Vec<&Entry> = source.iter().collect();
    let mut right: Vec<&Entry> = snapshot.iter().collect();
    left.sort_by(|a, b| a.key().cmp(&b.key()));
    right.sort_by(|a, b| a.key().cmp(&b.key()));
    left.iter().zip(&right).all(|(a, b)| {
        a.masked_head() == b.masked_head() && a.extended == b.extended && a.path == b.path
    })
}

/// Splits the extensions into the ones compared as bytes and the permitted
/// ones.
fn partition(extensions: &[Extension]) -> (Vec<Extension>, Vec<Extension>) {
    let mut plain = Vec::new();
    let mut permitted = Vec::new();
    for block in extensions {
        if PERMITTED.contains(&block.name()) {
            permitted.push(block.clone());
        } else {
            plain.push(block.clone());
        }
    }
    (plain, permitted)
}

/// Whether the repository's object format is SHA-1.
///
/// A SHA-256 repository names its own index format, which this reader does not
/// frame. Reading the config can only add a `stop`, because a repository
/// without the key is SHA-1.
fn sha1_objects(common: &Path) -> bool {
    let Ok(bytes) = std::fs::read(common.join("config")) else {
        return false;
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return false;
    };
    for line in text.lines() {
        let line = line.split(['#', ';']).next().unwrap_or_default().trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let name = key.trim().rsplit('.').next().unwrap_or_default();
        let value = value.trim().trim_matches('"');
        if name.eq_ignore_ascii_case("objectformat") && !value.eq_ignore_ascii_case("sha1") {
            return false;
        }
    }
    true
}
