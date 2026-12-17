//! The `map` side of a published generation: the exclusive lock, the
//! in-progress marker, and the record that certifies the run.
//!
//! The order is what makes a query safe. A `map` takes the lock, reads the
//! prior record once, and replaces it with a marker before it reads HEAD, Git
//! status or any file. Only then does it walk, extract and write every
//! artifact, and it publishes the record that names them last. So from the
//! moment the lock is held until the publication, a query sees either the
//! marker (a run in flight, or one that never finished) or, before the marker
//! lands, the previous generation intact -- never a half-written pair.
//!
//! A run that returns an error before its first artifact write puts the prior
//! record back, byte for byte, still under the lock: nothing it certified was
//! touched, so the prior publication is still true. From the first artifact
//! write on, an error leaves the marker behind deliberately, and so does a
//! killed run: an uncertified index is honest, a certifying record over
//! artifacts this run did not finish is not.
//!
//! The lock is [`std::fs::File::lock`] on `<state dir>/map.lock`, released when
//! the file handle drops or the process exits. The lock file itself is never
//! deleted -- unlinking it would let a second process lock a different inode and
//! run concurrently.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use crate::graph::graph_json_path;
use crate::layout;

use super::record::{
    new_generation, owner_of, read_record_file, record_path, remove_state, restore_record,
    state_dir, write_digests, write_marker_with_manifest, write_record, ArtifactIdentity,
    Artifacts, Record, RecordFile, RecordState, RECORD_FORMAT, RECORD_VERSION,
};

/// A `map` run's claim on a root's index, held for as long as the run lasts.
pub struct MapSession {
    root: PathBuf,
    owner: Option<String>,
    generation: Option<String>,
    retains_manifest: bool,
    artifact_writes_started: bool,
    // The record file as it was before the marker, kept only until the first
    // artifact write; `None` once there is nothing a restore may put back.
    prior: Option<RecordFile>,
    // Held only to keep the lock; dropped with the session.
    _lock: Option<File>,
}

impl MapSession {
    /// The publishing worktree's identity, `None` for a root with no Git
    /// administrative directory (which publishes no record at all).
    #[must_use]
    pub fn owner(&self) -> Option<&str> {
        self.owner.as_deref()
    }

    /// This run's generation token.
    #[must_use]
    pub fn generation(&self) -> &str {
        self.generation.as_deref().unwrap_or("")
    }

    /// Enters the in-progress state, directly after the lock: reads the prior
    /// record once, keeps its bytes, and writes the marker before the run reads
    /// HEAD, Git status or any file. Returns what the prior record certified,
    /// which decides how much of the previous run this one may reuse.
    ///
    /// A root with no owner instead clears whatever record it finds, because it
    /// must never carry a certification, and keeps nothing to restore. A prior
    /// file that cannot be read is not kept either, so an error leaves the
    /// marker.
    ///
    /// # Errors
    ///
    /// The marker write or the state removal error.
    pub fn mark_in_progress(&mut self) -> io::Result<RecordState> {
        let prior = read_record_file(&self.root);
        let state = prior.state();
        match self.owner.as_deref() {
            Some(owner) => {
                self.retains_manifest = owns_prior_manifest(&self.root, owner, &state);
                write_marker_with_manifest(&self.root, owner, self.retains_manifest)?;
                if prior != RecordFile::Unreadable {
                    self.prior = Some(prior);
                }
            }
            None => remove_state(&self.root)?,
        }
        Ok(state)
    }

    pub(crate) fn retains_manifest(&self) -> bool {
        self.owner.is_none() || self.retains_manifest
    }

    pub(crate) fn artifact_writes_started(&self) -> bool {
        self.artifact_writes_started
    }

    pub(crate) fn validate_prior_paths(&self) -> io::Result<()> {
        match &self.prior {
            Some(RecordFile::Bytes(bytes)) => super::record::validate_record_paths(bytes),
            _ => Ok(()),
        }
    }

    /// Marks the point of no return, called right before the first artifact
    /// write: from here an error keeps the marker, because the artifacts the
    /// prior record certified may already be replaced.
    pub fn begin_artifact_writes(&mut self) {
        self.prior = None;
        self.artifact_writes_started = true;
    }

    /// Puts the prior record back after an error before the first artifact
    /// write. Does nothing after [`MapSession::begin_artifact_writes`], or when
    /// no prior bytes were kept, so the marker stays.
    ///
    /// # Errors
    ///
    /// The restore's write error; the marker then stays.
    pub fn restore_prior(&mut self) -> io::Result<()> {
        match self.prior.take() {
            Some(prior) => restore_record(&self.root, &prior),
            None => Ok(()),
        }
    }

    /// Publishes the record that certifies this run, as the last write.
    pub fn publish(
        &self,
        head: Option<String>,
        scope: &[String],
        file_count: u64,
        dirty_at_map: Option<Vec<String>>,
        config_inputs: BTreeMap<String, String>,
    ) -> io::Result<()> {
        let Some(owner) = self.owner.as_deref() else {
            return Ok(());
        };
        let record = Record {
            format: RECORD_FORMAT.to_string(),
            version: RECORD_VERSION,
            state: "published".to_string(),
            owner: owner.to_string(),
            generation: self.generation().to_string(),
            indexed_head: head,
            scope: scope.to_vec(),
            indexed_at: crate::hookio::iso8601_now(),
            file_count,
            dirty_at_map,
            config_inputs,
            artifacts: Artifacts {
                graph: ArtifactIdentity::of(&graph_json_path(&self.root)),
                manifest: ArtifactIdentity::of(&state_dir(&self.root).join(layout::MANIFEST_FILE)),
            },
        };
        write_record(&self.root, &record)
    }

    /// Writes the content-digest table, which must carry this run's generation
    /// so a query can tell a table from another run apart.
    pub fn write_digests(&self, files: &BTreeMap<String, String>) -> io::Result<()> {
        write_digests(&self.root, self.generation(), files)
    }
}

fn owns_prior_manifest(root: &Path, owner: &str, state: &RecordState) -> bool {
    match state {
        RecordState::Published(record) if record.owner == owner => {
            record.artifacts.manifest.is_some()
                && record.artifacts.manifest
                    == ArtifactIdentity::of(&state_dir(root).join(layout::MANIFEST_FILE))
        }
        RecordState::InProgress(marker) => marker.owner == owner && marker.retains_manifest,
        _ => false,
    }
}

/// Takes the root's exclusive map lock and opens a session.
///
/// A held lock means another `map` of the same repository is running -- in this
/// worktree or a sibling -- so the run waits, announcing itself once on stderr
/// rather than interleaving two writers over one index.
pub fn begin(root: &Path) -> io::Result<MapSession> {
    let lock = acquire_lock(root)?;
    let owner = owner_of(root);
    let generation = owner.as_deref().map(new_generation);
    Ok(MapSession {
        root: root.to_path_buf(),
        owner,
        generation,
        retains_manifest: false,
        artifact_writes_started: false,
        prior: None,
        _lock: Some(lock),
    })
}

fn acquire_lock(root: &Path) -> io::Result<File> {
    let path = super::record::lock_path(root);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // Neither `truncate` nor `append`: the lock rides the handle, and the file's
    // contents carry no meaning.
    let file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&path)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => {
            eprintln!("devscout map: waiting for another map of this repository to finish");
            file.lock()?;
            Ok(file)
        }
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

/// Whether a freshness record file exists at all, distinct from whether it
/// certifies anything.
#[must_use]
pub fn record_exists(root: &Path) -> bool {
    record_path(root).exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::freshness::record::read_record;

    // A root whose `.git` directory gives it an owner, so its session writes a
    // marker rather than clearing the state.
    fn git_root(label: &str) -> crate::test_process::TestPath {
        let dir = crate::test_process::fresh_dir(&format!("scout-freshness-publish-{label}"));
        fs::create_dir(dir.join(".git")).unwrap();
        dir
    }

    fn publish_once(root: &Path) -> Vec<u8> {
        let mut session = begin(root).unwrap();
        session.mark_in_progress().unwrap();
        session.begin_artifact_writes();
        session
            .publish(
                None,
                &[".".to_string()],
                0,
                Some(Vec::new()),
                BTreeMap::new(),
            )
            .unwrap();
        fs::read(record_path(root)).unwrap()
    }

    #[test]
    fn map_in_progress_ac_3_a_session_restores_only_before_its_first_artifact_write() {
        crate::test_process::run_test(None, || {
            let root = git_root("restore");
            let published = publish_once(&root);

            let mut early = begin(&root).unwrap();
            let prior = early.mark_in_progress().unwrap();
            assert!(matches!(prior, RecordState::Published(_)), "{prior:?}");
            assert!(matches!(read_record(&root), RecordState::InProgress(_)));
            early.restore_prior().unwrap();
            assert_eq!(fs::read(record_path(&root)).unwrap(), published);
            drop(early);

            let mut late = begin(&root).unwrap();
            late.mark_in_progress().unwrap();
            late.begin_artifact_writes();
            late.restore_prior().unwrap();
            assert!(matches!(read_record(&root), RecordState::InProgress(_)));
        })
    }

    #[test]
    fn a_root_with_no_owner_clears_its_state_and_keeps_nothing_to_restore() {
        crate::test_process::run_test(None, || {
            let root = git_root("no-owner");
            fs::remove_dir_all(root.join(".git")).unwrap();
            fs::create_dir_all(state_dir(&root)).unwrap();
            fs::write(record_path(&root), b"{}").unwrap();

            let mut session = begin(&root).unwrap();
            assert_eq!(
                session.mark_in_progress().unwrap(),
                RecordState::Uncertifiable
            );
            assert!(!record_path(&root).exists());
            session.restore_prior().unwrap();
            assert!(!record_path(&root).exists());
        })
    }

    #[test]
    fn settings_manifest_ac_4_failed_restore_leaves_the_marker() {
        crate::test_process::run_test(None, || {
            let root = git_root("failed-restore");
            publish_once(&root);
            let mut session = begin(&root).unwrap();
            assert!(matches!(
                session.mark_in_progress().unwrap(),
                RecordState::Published(_)
            ));
            let busy = state_dir(&root).join("unavailable.tmp");
            fs::write(&busy, b"occupied").unwrap();
            let (result, attempts) =
                crate::atomic_file::test_support::with_candidates(vec![busy.clone()], || {
                    session.restore_prior()
                });
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
            assert_eq!(attempts, [busy]);
            assert!(matches!(read_record(&root), RecordState::InProgress(_)));
        })
    }
}
