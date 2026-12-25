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
//! the file handle drops or the process exits. A live lock is never unlinked,
//! because another process could then lock a different object. Only orphan
//! collection removes a proven-dead store's lock; waited publishers revalidate
//! the named object and checkout association before writing.

use std::collections::BTreeMap;
#[cfg(test)]
use std::fs;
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
    _lock: crate::index_store::claim::Claim,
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
                graph: ArtifactIdentity::of(&graph_json_path(&self.root)?),
                manifest: ArtifactIdentity::of(&state_dir(&self.root)?.join(layout::MANIFEST_FILE)),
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
                    == state_dir(root)
                        .ok()
                        .map(|dir| dir.join(layout::MANIFEST_FILE))
                        .filter(|path| path.symlink_metadata().is_ok_and(|meta| meta.is_file()))
                        .and_then(|path| ArtifactIdentity::of(&path))
        }
        RecordState::InProgress(marker) => marker.owner == owner && marker.retains_manifest,
        _ => false,
    }
}

/// Takes the root's exclusive map lock and opens a session.
///
/// A held lock waits for the prior publication before reading inputs or
/// writing a marker, announcing that wait once on stderr.
pub fn begin(root: &Path) -> io::Result<MapSession> {
    let store = crate::index_store::IndexStore::resolve(root)?;
    let lock = crate::index_store::claim::Claim::acquire(&store)?;
    let owner = owner_of(root);
    let generation = owner.as_deref().map(new_generation);
    Ok(MapSession {
        root: root.to_path_buf(),
        owner,
        generation,
        retains_manifest: false,
        artifact_writes_started: false,
        prior: None,
        _lock: lock,
    })
}

/// Whether a freshness record file exists at all, distinct from whether it
/// certifies anything.
#[must_use]
pub fn record_exists(root: &Path) -> bool {
    record_path(root).is_ok_and(|path| path.exists())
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
        fs::read(record_path(root).unwrap()).unwrap()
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
            assert_eq!(fs::read(record_path(&root).unwrap()).unwrap(), published);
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
            fs::create_dir_all(state_dir(&root).unwrap()).unwrap();
            fs::write(record_path(&root).unwrap(), b"{}").unwrap();

            let mut session = begin(&root).unwrap();
            assert_eq!(
                session.mark_in_progress().unwrap(),
                RecordState::Uncertifiable
            );
            assert!(!record_path(&root).unwrap().exists());
            session.restore_prior().unwrap();
            assert!(!record_path(&root).unwrap().exists());
        })
    }

    #[test]
    fn worktree_index_ac_8_a_foreign_record_cannot_retain_the_manifest() {
        crate::test_process::run_test(None, || {
            let root = git_root("local-owner");
            let foreign = git_root("foreign-owner");
            let foreign_owner = owner_of(&foreign).unwrap();
            let dir = state_dir(&root).unwrap();
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(layout::MANIFEST_FILE), b"local manifest").unwrap();
            publish_once(&root);
            let RecordState::Published(mut record) = read_record(&root) else {
                panic!("expected a published record");
            };
            let owner = owner_of(&root).unwrap();
            assert!(owns_prior_manifest(
                &root,
                &owner,
                &RecordState::Published(record.clone())
            ));

            record.owner = foreign_owner.clone();
            write_record(&root, &record).unwrap();
            let mut session = begin(&root).unwrap();
            assert!(matches!(
                session.mark_in_progress().unwrap(),
                RecordState::Published(_)
            ));
            assert!(!session.retains_manifest());
            session.restore_prior().unwrap();

            write_marker_with_manifest(&root, &foreign_owner, true).unwrap();
            assert!(matches!(
                session.mark_in_progress().unwrap(),
                RecordState::InProgress(_)
            ));
            assert!(!session.retains_manifest());
        });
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
            let busy = state_dir(&root).unwrap().join("unavailable.tmp");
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
