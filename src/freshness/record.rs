//! The index's freshness record: who published it, from which bytes, and which
//! two artifacts it certifies.
//!
//! The record keeps the 0.9.0 file name (`index-state.json`) but not its shape.
//! A 0.9.0 binary reads the new shape as "no freshness record", and a 0.9.0
//! `map` overwrites it with the legacy shape, which this build likewise refuses
//! to certify -- so neither binary can ever certify the other's index, and the
//! recovery on both sides is one `map`. Anything malformed, unrecognised or
//! missing a required field certifies nothing: the safe direction is always
//! `unknown`, never `fresh`.
//!
//! The two artifacts are named by **file identity** (`len`, `modified_ns`, and
//! on Unix `dev`/`ino`) rather than by a token written into them. Every artifact
//! write goes through an atomic rename, which installs a new inode, so a later
//! writer -- an older build, or another worktree -- changes the identity without
//! having to cooperate with this format at all.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::layout;

/// The record's `format` discriminator.
pub const RECORD_FORMAT: &str = "devscout-index-state";
/// The record's on-disk version.
pub const RECORD_VERSION: u32 = 3;
/// The digest table's `format` discriminator.
pub const DIGESTS_FORMAT: &str = "devscout-index-digests";
/// The digest table's own version, bumped only when its shape changes.
pub const DIGESTS_VERSION: u32 = 2;

/// The identity of one artifact file, as the filesystem reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactIdentity {
    /// The file's length in bytes.
    pub len: u64,
    /// The file's modification time in nanoseconds since the Unix epoch.
    pub modified_ns: u64,
    /// Unix device or Windows volume serial number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev: Option<u64>,
    /// Unix inode or Windows file index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ino: Option<u64>,
}

impl ArtifactIdentity {
    /// The identity of the file at `path`, or `None` when it is absent or
    /// unreadable.
    #[must_use]
    #[cfg(not(windows))]
    pub fn of(path: &Path) -> Option<ArtifactIdentity> {
        fs::metadata(path)
            .ok()
            .map(|meta| Self::from_metadata(&meta))
    }

    #[cfg(not(windows))]
    pub(crate) fn from_metadata(meta: &fs::Metadata) -> Self {
        let modified_ns = modified_ns(meta);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Self {
                len: meta.len(),
                modified_ns,
                dev: Some(meta.dev()),
                ino: Some(meta.ino()),
            }
        }
        #[cfg(not(unix))]
        {
            Self {
                len: meta.len(),
                modified_ns,
                dev: None,
                ino: None,
            }
        }
    }

    /// The identity of the file at the path, from the same handle as its times and size.
    #[must_use]
    #[cfg(windows)]
    pub fn of(path: &Path) -> Option<ArtifactIdentity> {
        use std::os::windows::fs::OpenOptionsExt;

        const FILE_READ_ATTRIBUTES: u32 = 0x80;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        // A directory in place of an artifact still has an observable identity.
        let file = fs::OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
            .ok()?;
        Self::from_file(&file)
    }

    #[cfg(windows)]
    pub(crate) fn from_file(file: &fs::File) -> Option<Self> {
        use std::ffi::c_void;
        use std::mem::MaybeUninit;
        use std::os::windows::io::AsRawHandle;

        #[repr(C)]
        struct FileInformation {
            attributes: u32,
            creation_time: [u32; 2],
            last_access_time: [u32; 2],
            last_write_time: [u32; 2],
            volume_serial: u32,
            size_high: u32,
            size_low: u32,
            link_count: u32,
            index_high: u32,
            index_low: u32,
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetFileInformationByHandle(
                handle: *mut c_void,
                information: *mut FileInformation,
            ) -> i32;
        }

        const UNIX_EPOCH_FILETIME: u64 = 116_444_736_000_000_000;
        let mut info = MaybeUninit::uninit();
        // The live file owns the handle and Win32 initializes the buffer on success.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
            return None;
        }
        let info = unsafe { info.assume_init() };
        let [time_low, time_high] = info.last_write_time;
        let filetime = (u64::from(time_high) << 32) | u64::from(time_low);
        Some(Self {
            len: (u64::from(info.size_high) << 32) | u64::from(info.size_low),
            modified_ns: filetime
                .saturating_sub(UNIX_EPOCH_FILETIME)
                .saturating_mul(100),
            dev: Some(u64::from(info.volume_serial)),
            ino: Some((u64::from(info.index_high) << 32) | u64::from(info.index_low)),
        })
    }
}

#[cfg(not(windows))]
fn modified_ns(meta: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let secs = meta.mtime().max(0) as u64;
        let nanos = meta.mtime_nsec().max(0) as u64;
        secs.saturating_mul(1_000_000_000).saturating_add(nanos)
    }
    #[cfg(not(unix))]
    {
        meta.modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos().min(u64::MAX as u128) as u64)
            .unwrap_or(0)
    }
}

/// The two artifacts a published generation certifies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifacts {
    /// `graph.json`'s identity, absent when the index has no graph.
    #[serde(default)]
    pub graph: Option<ArtifactIdentity>,
    /// `manifest.json`'s identity.
    #[serde(default)]
    pub manifest: Option<ArtifactIdentity>,
}

/// A published freshness record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Always [`RECORD_FORMAT`].
    pub format: String,
    /// Always [`RECORD_VERSION`].
    pub version: u32,
    /// Always `"published"`.
    pub state: String,
    /// The publishing worktree's canonical Git administrative directory.
    pub owner: String,
    /// This publication's unique generation token.
    pub generation: String,
    /// The `HEAD` the index was built from, `null` when the map saw no commit.
    pub indexed_head: Option<String>,
    /// The directories this map covered.
    pub scope: Vec<String>,
    /// When the record was published.
    pub indexed_at: String,
    /// How many manifest entries the index holds.
    pub file_count: u64,
    /// The relevant paths already changed when `map` read them. Absent when the
    /// run could not establish them, which makes the record uncertifiable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dirty_at_map: Option<Vec<String>>,
    /// Each configuration input's recorded content digest, or
    /// [`MISSING_INPUT`] or [`UNREADABLE_INPUT`] for a file the run named and
    /// could not read.
    pub config_inputs: BTreeMap<String, String>,
    /// The identities of the artifacts this record certifies.
    pub artifacts: Artifacts,
}

/// The record a `map` leaves behind while it runs, so a query racing it (or
/// reading after a crash) never certifies a half-written generation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    /// Always [`RECORD_FORMAT`].
    pub format: String,
    /// Always [`RECORD_VERSION`].
    pub version: u32,
    /// Always `"in-progress"`.
    pub state: String,
    /// The worktree running the map.
    pub owner: String,
    /// When the map started.
    pub started_at: String,
    /// The interrupted run began with a manifest already owned by its worktree.
    #[serde(default, skip_serializing_if = "is_false")]
    pub retains_manifest: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// What the record file at a root currently holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordState {
    /// No record file at all. Distinct from every other arm because stderr
    /// stays silent for it: a repo that was never mapped says nothing.
    Missing,
    /// A `map` is running, or was interrupted, at this root.
    InProgress(Marker),
    /// A record this build can certify.
    Published(Box<Record>),
    /// A record file that exists but cannot certify anything: the 0.9.0 shape,
    /// another `format`/`version`, a missing required field, or unparseable
    /// bytes.
    Uncertifiable,
}

/// The record's directory, beside the manifest and the graph.
pub fn state_dir(root: &Path) -> io::Result<PathBuf> {
    crate::index_store::directory(root)
}

/// The record file's path.
pub fn record_path(root: &Path) -> io::Result<PathBuf> {
    Ok(state_dir(root)?.join(layout::INDEX_STATE_FILE))
}

/// The digest table's path.
pub fn digest_path(root: &Path) -> io::Result<PathBuf> {
    Ok(state_dir(root)?.join(layout::INDEX_DIGESTS_FILE))
}

/// The publication lock's path.
pub fn lock_path(root: &Path) -> io::Result<PathBuf> {
    Ok(state_dir(root)?.join(layout::MAP_LOCK_FILE))
}

/// The canonical Git administrative directory naming the worktree that owns an
/// index at `root`, or `None` for a root with no Git directory.
///
/// Canonicalized so a symlinked root (macOS `/tmp` against `/private/tmp`)
/// cannot split one worktree's identity in two. No Git process is spawned.
#[must_use]
pub fn owner_of(root: &Path) -> Option<String> {
    crate::index_store::IndexStore::resolve(root)
        .ok()?
        .admin
        .map(|dir| owner_of_git_dir(&dir))
}

/// The name of one Git administrative directory: its canonical path, else the
/// path as given.
///
/// The reader of a worktree and the live-set scan of the repository both key a
/// worktree through this one function, so one worktree has one key.
#[must_use]
pub fn owner_of_git_dir(dir: &Path) -> String {
    let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    crate::repo::git_path(&canonical)
        .to_string_lossy()
        .into_owned()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RawDigests {
    format: String,
    version: u32,
    generation: String,
    #[serde(serialize_with = "crate::repo_path::serialize_source_map")]
    files: BTreeMap<String, String>,
}

/// A map's whole content-digest table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigestTable {
    /// The generation whose record this table belongs to.
    pub generation: String,
    /// Each indexed path's SHA-256, lowercase hex.
    pub files: BTreeMap<String, String>,
}

/// Reads the digest table, `None` when it is absent or in any way unusable.
#[must_use]
pub fn read_digests(root: &Path) -> Option<DigestTable> {
    read_digests_strict(root).ok()
}

/// Why a strict read of the digest table found nothing usable. A caller that
/// republishes what it read needs the three apart: a table that was never
/// written, one that is corrupt, and one of another format all send a reader
/// somewhere different.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DigestReadError {
    /// No digest table file at all.
    Missing,
    /// The file is there but does not parse.
    Unreadable,
    /// The file parses but is not this format and version.
    UnknownFormat,
    /// The file's identity changed between the reads bracketing the parse.
    Changed,
}

mod paths;
pub(crate) use paths::{validate_path_encodings, validate_record_paths};

/// Reads and validates the digest table, naming what stopped it.
pub(crate) fn read_digests_strict(root: &Path) -> Result<DigestTable, DigestReadError> {
    read_digests_bracketed(root, &mut |_| {})
}

fn read_digests_bracketed(
    root: &Path,
    between: &mut dyn FnMut(&Path),
) -> Result<DigestTable, DigestReadError> {
    let path = digest_path(root).map_err(|_| DigestReadError::Unreadable)?;
    let before = ArtifactIdentity::of(&path);
    let result = (|| {
        let text = fs::read_to_string(&path).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                DigestReadError::Missing
            } else {
                DigestReadError::Unreadable
            }
        })?;
        let raw: RawDigests =
            serde_json::from_str(&text).map_err(|_| DigestReadError::Unreadable)?;
        if raw.format != DIGESTS_FORMAT || raw.version != DIGESTS_VERSION {
            return Err(DigestReadError::UnknownFormat);
        }
        if raw
            .files
            .keys()
            .any(|key| crate::repo_path::RepoPath::from_key(key).is_err())
        {
            return Err(DigestReadError::Unreadable);
        }
        Ok(DigestTable {
            generation: raw.generation,
            files: raw.files,
        })
    })();
    between(&path);
    if before != ArtifactIdentity::of(&path) {
        return Err(DigestReadError::Changed);
    }
    result
}

/// Writes the digest table, by atomic rename like every other artifact.
pub fn write_digests(
    root: &Path,
    generation: &str,
    files: &BTreeMap<String, String>,
) -> io::Result<()> {
    let raw = RawDigests {
        format: DIGESTS_FORMAT.to_string(),
        version: DIGESTS_VERSION,
        generation: generation.to_string(),
        files: files.clone(),
    };
    write_atomic(&digest_path(root)?, &raw)
}

// The tolerant view of a record file: every field optional, so a legacy or
// half-written file deserializes and is then judged, rather than failing to
// parse for a reason the caller cannot tell apart from a corrupt file.
#[derive(Debug, Deserialize)]
struct RawRecord {
    format: Option<String>,
    version: Option<u32>,
    state: Option<String>,
    owner: Option<String>,
    generation: Option<String>,
    indexed_head: Option<String>,
    scope: Option<Vec<String>>,
    indexed_at: Option<String>,
    file_count: Option<u64>,
    dirty_at_map: Option<Vec<String>>,
    config_inputs: Option<BTreeMap<String, String>>,
    artifacts: Option<Artifacts>,
    started_at: Option<String>,
    retains_manifest: Option<bool>,
}

mod snapshot;
pub(crate) use snapshot::{read_record_file, restore_record, RecordFile};

/// Reads what the record file at `root` currently holds.
#[must_use]
pub fn read_record(root: &Path) -> RecordState {
    read_record_file(root).state()
}

fn parse_record(text: &str) -> RecordState {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return RecordState::Uncertifiable;
    };
    // `indexed_head` is legitimately null in a repository with no commit, so
    // presence has to be read off the raw object: `Option` cannot tell an
    // absent key from a null one.
    if value.get("state").and_then(|s| s.as_str()) == Some("published")
        && value.get("indexed_head").is_none()
    {
        return RecordState::Uncertifiable;
    }
    let Ok(raw) = serde_json::from_value::<RawRecord>(value) else {
        return RecordState::Uncertifiable;
    };
    if raw.format.as_deref() != Some(RECORD_FORMAT) || raw.version != Some(RECORD_VERSION) {
        return RecordState::Uncertifiable;
    }
    match raw.state.as_deref() {
        Some("in-progress") => match (raw.owner, raw.started_at) {
            (Some(owner), Some(started_at)) => RecordState::InProgress(Marker {
                format: RECORD_FORMAT.to_string(),
                version: RECORD_VERSION,
                state: "in-progress".to_string(),
                owner,
                started_at,
                retains_manifest: raw.retains_manifest.unwrap_or(false),
            }),
            _ => RecordState::Uncertifiable,
        },
        Some("published") => {
            let indexed_head = raw.indexed_head;
            let (Some(owner), Some(generation), Some(scope), Some(indexed_at)) =
                (raw.owner, raw.generation, raw.scope, raw.indexed_at)
            else {
                return RecordState::Uncertifiable;
            };
            let (Some(file_count), Some(dirty_at_map)) = (raw.file_count, raw.dirty_at_map) else {
                return RecordState::Uncertifiable;
            };
            let (Some(config_inputs), Some(artifacts)) = (raw.config_inputs, raw.artifacts) else {
                return RecordState::Uncertifiable;
            };
            if dirty_at_map
                .iter()
                .any(|key| crate::repo_path::RepoPath::from_key(key).is_err())
                || config_inputs.keys().any(|key| {
                    key.contains('\0') || crate::repo_path::RepoPath::from_key(key).is_err()
                })
            {
                return RecordState::Uncertifiable;
            }
            RecordState::Published(Box::new(Record {
                format: RECORD_FORMAT.to_string(),
                version: RECORD_VERSION,
                state: "published".to_string(),
                owner,
                generation,
                indexed_head,
                scope,
                indexed_at,
                file_count,
                dirty_at_map: Some(dirty_at_map),
                config_inputs,
                artifacts,
            }))
        }
        _ => RecordState::Uncertifiable,
    }
}

/// Writes the in-progress marker, by atomic rename.
pub fn write_marker(root: &Path, owner: &str) -> io::Result<()> {
    write_marker_with_manifest(root, owner, false)
}

pub(super) fn write_marker_with_manifest(
    root: &Path,
    owner: &str,
    retains_manifest: bool,
) -> io::Result<()> {
    let marker = Marker {
        format: RECORD_FORMAT.to_string(),
        version: RECORD_VERSION,
        state: "in-progress".to_string(),
        owner: owner.to_string(),
        started_at: crate::hookio::iso8601_now(),
        retains_manifest,
    };
    write_atomic(&record_path(root)?, &marker)
}

/// Publishes a record, by atomic rename. Always the last artifact `map` writes.
pub fn write_record(root: &Path, record: &Record) -> io::Result<()> {
    write_atomic(&record_path(root)?, record)
}

/// Removes the record and the digest table, for a root that must not carry a
/// certification (a root with no Git administrative directory, or a map that
/// finds its record no longer its own).
pub fn remove_state(root: &Path) -> io::Result<()> {
    for path in [record_path(root)?, digest_path(root)?] {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

static GENERATION_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A fresh generation token: 32 lowercase hex characters, unique per
/// publication because the publication time, the pid and a process counter all
/// feed the digest.
#[must_use]
pub fn new_generation(owner: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let counter = GENERATION_COUNTER.fetch_add(1, Ordering::Relaxed);
    let seed = format!("{nanos}:{}:{counter}:{owner}", std::process::id());
    let digest = Sha256::digest(seed.as_bytes());
    let mut out = String::with_capacity(32);
    for byte in digest.iter().take(16) {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// The `config_inputs` value of a file the run looked for and did not find.
pub const MISSING_INPUT: &str = "missing";

/// The `config_inputs` value of a file the run found and could not read.
pub const UNREADABLE_INPUT: &str = "unreadable";

/// Whether a recorded value is a content digest rather than a marker.
#[must_use]
pub fn is_content_digest(value: &str) -> bool {
    value != MISSING_INPUT && value != UNREADABLE_INPUT
}

/// The lowercase-hex SHA-256 of `bytes`.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    sha256_hex_digest(&sha256_bytes(bytes))
}

pub(crate) fn sha256_hex_digest(digest: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(crate) fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    #[cfg(test)]
    SHA256_CALLS.with(|calls| calls.set(calls.get() + 1));
    Sha256::digest(bytes).into()
}

#[cfg(test)]
thread_local! {
    pub(crate) static SHA256_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// Atomic write through the crate's one exclusive writer: a uniquely named
// temporary file in the target's own directory, then a rename, so a concurrent
// reader sees either the old file or the new one and never a partial write.
fn write_atomic<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let mut bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    bytes.push(b'\n');
    crate::atomic_file::replace(path, &bytes)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod cause_tests;
