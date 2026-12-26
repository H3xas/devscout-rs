//! The private index copy behind [`crate::freshness::status::git_status_paths`].
//!
//! [`crate::freshness::status`] states the rule; this module holds its steps.
//! Snapshot failures answer [`Outcome::Fallback`], and the caller runs the
//! shared read. An input record that cannot be captured or decoded instead
//! prevents caching while a snapshot of the real index still answers. Each
//! kept pair binds that record to its index bytes in one atomic publication.
//!
//! The order is what keeps a copy from vanishing under a reader. Git reads a
//! missing `GIT_INDEX_FILE` as an empty index and exits 0, which would report
//! every tracked file as deleted. So a read takes a shared lock on its
//! worktree's reader lock from before it looks for the copy until its Git run
//! exits, and checks that the locked file is still the file at the name. The
//! cleanup then takes the same lock exclusively, makes the same check, removes
//! this worktree's stale entries, and last removes the files of every dead
//! worktree key. Every lock is a try: no read ever waits.
//!
//! Git never runs on the copy itself. Each read copies its source to a
//! snapshot of its own, runs Git on that, and then compares the snapshot with
//! the source. A snapshot that differs only in stat data and in the permitted
//! extensions replaces the copy; any other difference drops it and leaves the
//! previous copy in place. A private status run can clear a status-affecting
//! flag, such as the skip-worktree bit of a vivified sparse-checkout file, and
//! that difference is what the comparison refuses to keep.

use std::ffi::OsString;
use std::path::Path;

use super::status::{StatusError, StatusPaths};

/// What the private path produced.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    /// The private run's parsed answer: the paths, or
    /// [`StatusError::BudgetExceeded`], never [`StatusError::GitUnavailable`].
    Private(Result<StatusPaths, StatusError>),
    /// The private path did not answer, for the stated reason.
    Fallback(Cause),
}

/// Why the private path fell back to the shared read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cause {
    /// The platform has no file identity to name a copy by.
    #[cfg_attr(unix, allow(dead_code))]
    Platform,
    /// A Git variable in the environment chooses the index or the Git directory.
    Environment,
    /// The root has no Git directory of its own.
    NoGitDir,
    /// The artifact directory is absent, so devscout never wrote here.
    NoArtifactDir,
    /// The status directory could not be created or is not a real directory.
    StatusDir,
    /// The reader lock could not be opened or shared.
    ReaderLock,
    /// The real index could not be opened or read.
    RealIndex,
    /// A source could not be read or a snapshot could not be written.
    Copy,
    /// The entry at the copy name is not a regular file.
    NotRegular,
    /// The private Git run failed to spawn, exited non-zero, or gave an answer
    /// that does not parse.
    GitRun,
    /// No `status` may run here, because the repository's own programs cannot be
    /// turned off. The shared read is refused too.
    Refused,
    /// The repository has a hook setting of its own, and only a read that writes
    /// no index keeps every configured hook from running.
    HookSettings,
}

/// The Git variables under which the real index is not `index` in the
/// worktree's own Git directory, or under which the caller chose an index.
const OVERRIDES: [&str; 4] = [
    "GIT_INDEX_FILE",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
];

/// Runs the status read on the worktree's private index copy.
///
/// `env` looks up an environment variable, so a test can supply one without
/// changing the process environment.
pub(super) fn read(
    root: &Path,
    pathspecs: &[String],
    entry_cap: Option<usize>,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Outcome {
    if OVERRIDES.iter().any(|name| env(name).is_some()) {
        return Outcome::Fallback(Cause::Environment);
    }
    #[cfg(unix)]
    {
        unix::read(root, pathspecs, entry_cap, env)
    }
    #[cfg(not(unix))]
    {
        let _ = (root, pathspecs, entry_cap);
        Outcome::Fallback(Cause::Platform)
    }
}

#[cfg(unix)]
mod frame;
#[cfg(unix)]
mod inputs;
#[cfg(unix)]
mod listing;
#[cfg(unix)]
mod liveness;
#[cfg(unix)]
mod names;
#[cfg(unix)]
mod pair;
#[cfg(unix)]
mod reap;
#[cfg(unix)]
mod split;
#[cfg(unix)]
mod test_support;
#[cfg(unix)]
mod verdict;

#[cfg(unix)]
mod unix {
    use std::fs::{self, File};
    use std::io::{self, Read, Write};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::SystemTime;

    use sha2::{Digest, Sha256};

    pub(super) use super::names::{classify, kept_name, readers_name, Entry};
    use super::reap;
    use super::test_support::{self, Point, Step};
    use super::verdict::{self, Verdict};
    use super::{inputs, pair, Cause, Outcome};
    use crate::atomic_file;
    use crate::freshness::record::owner_of_git_dir;
    use crate::freshness::status::{parse_status, StatusError, StatusPaths, STATUS_ARGS};
    use crate::layout;
    use crate::repo::{git_common_dir, git_dir_for};
    use std::ffi::OsString;

    fn owner_of(root: &Path) -> Option<String> {
        git_dir_for(root).map(|dir| owner_of_git_dir(&dir))
    }

    /// The hex digits of a worktree key and of an identity key.
    const KEY_LEN: usize = 16;

    /// How many snapshot names one read tries before it gives up.
    const SNAPSHOT_ATTEMPTS: u32 = 64;

    pub(super) fn read(
        root: &Path,
        pathspecs: &[String],
        entry_cap: Option<usize>,
        env: &dyn Fn(&str) -> Option<OsString>,
    ) -> Outcome {
        let (Some(git_dir), Some(common), Some(owner)) =
            (git_dir_for(root), git_common_dir(root), owner_of(root))
        else {
            return Outcome::Fallback(Cause::NoGitDir);
        };
        let dir = match status_dir(&common) {
            Ok(dir) => dir,
            Err(cause) => return Outcome::Fallback(cause),
        };
        let worktree = key(owner.as_bytes());
        let readers_path = dir.join(readers_name(&worktree));
        let Some(readers) = open_regular(&readers_path) else {
            return Outcome::Fallback(Cause::ReaderLock);
        };
        test_support::at(Point::BeforeReaderLock);
        if readers.try_lock_shared().is_err() {
            return Outcome::Fallback(Cause::ReaderLock);
        }
        if !same_file(&readers_path, &readers) {
            let _ = readers.unlock();
            return Outcome::Fallback(Cause::ReaderLock);
        }
        let context = Context {
            root,
            dir: &dir,
            worktree: &worktree,
            git_dir: &git_dir,
            common: &common,
            env,
        };
        let run = private_run(&context, pathspecs, entry_cap);
        let _ = readers.unlock();
        let unusable = match &run {
            Ok((_, drop)) => drop.as_ref(),
            Err(failure) => failure.copy.as_ref(),
        };
        cleanup(
            &readers,
            &readers_path,
            &dir,
            &worktree,
            &git_dir,
            &common,
            unusable,
        );
        match run {
            Ok((answer, _)) => Outcome::Private(answer),
            Err(failure) => Outcome::Fallback(failure.cause),
        }
    }

    /// A failed private step, with the copy name the cleanup must drop when
    /// the copy itself is suspect.
    struct Failure {
        cause: Cause,
        copy: Option<Unusable>,
    }

    impl From<Cause> for Failure {
        fn from(cause: Cause) -> Self {
            Failure { cause, copy: None }
        }
    }

    /// `<common>/scout/status-index`, created inside an existing artifact
    /// directory only.
    fn status_dir(common: &Path) -> Result<PathBuf, Cause> {
        let scout = common.join(layout::SCOUT_DIR);
        if !is_real_dir(&scout) {
            return Err(Cause::NoArtifactDir);
        }
        let dir = scout.join(layout::STATUS_INDEX_DIR);
        if test_support::forced(Step::StatusDir) {
            return Err(Cause::StatusDir);
        }
        match fs::create_dir(&dir) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(Cause::StatusDir),
        }
        if !is_real_dir(&dir) {
            return Err(Cause::StatusDir);
        }
        Ok(dir)
    }

    fn is_real_dir(path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir())
    }

    /// Opens or creates the regular file at `path` for locking.
    ///
    /// A symlink or other entry at the name is refused before the open, so a
    /// create never follows it, and so is an entry swapped in between the
    /// check and the open: the opened file must be the one at the name.
    pub(super) fn open_regular(path: &Path) -> Option<File> {
        match fs::symlink_metadata(path) {
            Ok(meta) if !meta.file_type().is_file() => return None,
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .ok()?;
        same_file(path, &file).then_some(file)
    }

    /// Whether the entry at `path` is the regular file `file`.
    ///
    /// A read, a cleanup and the removal of a dead key's files each check this
    /// after they take a lock, so a lock on a file that was unlinked or
    /// replaced under them never stands for the entry at the name.
    pub(super) fn same_file(path: &Path, file: &File) -> bool {
        let Ok(seen) = fs::symlink_metadata(path) else {
            return false;
        };
        let Ok(opened) = file.metadata() else {
            return false;
        };
        seen.file_type().is_file()
            && opened.is_file()
            && seen.dev() == opened.dev()
            && seen.ino() == opened.ino()
    }

    /// Opens the kept copy for reading, only when the entry at the name is the
    /// regular file that was opened.
    fn open_kept(path: &Path) -> Option<File> {
        let file = fs::OpenOptions::new().read(true).open(path).ok()?;
        same_file(path, &file).then_some(file)
    }

    /// The first [`KEY_LEN`] lowercase hex digits of the SHA256 of `bytes`.
    pub(super) fn key(bytes: &[u8]) -> String {
        let digest = Sha256::digest(bytes);
        let mut hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        hex.truncate(KEY_LEN);
        hex
    }

    /// The key of a copy's inputs: the real index's file identity, then each
    /// `sharedindex.*` file of the Git directory by name, inode, size and
    /// mode. Git replaces the index by a rename, so every rewrite gives a new
    /// key. A copy Git has written no longer reads its shared index, so
    /// without those files in the key a removed one would leave the copy
    /// answering where the shared read fails. Their times stay out because
    /// every read renews them. `None` when the Git directory cannot be listed.
    pub(super) fn identity_key(meta: &fs::Metadata, git_dir: &Path) -> Option<String> {
        let mut input = format!(
            "{} {} {} {} {} {} {}",
            meta.dev(),
            meta.ino(),
            meta.size(),
            meta.mtime(),
            meta.mtime_nsec(),
            meta.ctime(),
            meta.ctime_nsec()
        )
        .into_bytes();
        let mut shared = fs::read_dir(git_dir)
            .ok()?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<io::Result<Vec<_>>>()
            .ok()?;
        shared.retain(|name| name.as_bytes().starts_with(b"sharedindex."));
        shared.sort();
        for name in shared {
            input.push(b'\n');
            input.extend_from_slice(name.as_bytes());
            let found = fs::metadata(git_dir.join(&name))
                .map(|file| format!(" {} {} {}", file.ino(), file.size(), file.mode()));
            input.extend_from_slice(found.as_deref().unwrap_or(" missing").as_bytes());
        }
        Some(key(&input))
    }

    struct Context<'a> {
        root: &'a Path,
        dir: &'a Path,
        worktree: &'a str,
        git_dir: &'a Path,
        common: &'a Path,
        env: &'a dyn Fn(&str) -> Option<OsString>,
    }

    struct Unusable {
        name: String,
        dev: u64,
        ino: u64,
    }

    struct Source {
        bytes: Vec<u8>,
        modified: SystemTime,
        record: Option<Vec<u8>>,
        capture: bool,
        drop: Option<Unusable>,
    }

    fn source(context: &Context<'_>, mut real: File, name: &str) -> Result<Source, Failure> {
        let path = context.dir.join(name);
        let mut unusable = None;
        let mut capture = true;
        match fs::symlink_metadata(&path) {
            Ok(found) if found.file_type().is_file() => {
                let drop = Unusable {
                    name: name.to_owned(),
                    dev: found.dev(),
                    ino: found.ino(),
                };
                let loaded = (|| {
                    let mut file = open_kept(&path)?;
                    let meta = file.metadata().ok()?;
                    let mut bytes = Vec::new();
                    file.read_to_end(&mut bytes).ok()?;
                    let (body, index) = pair::decode(&bytes)?;
                    let record = inputs::Record::decode(body)?;
                    Some((record, body.to_vec(), index.to_vec(), meta.modified().ok()?))
                })();
                if let Some((record, body, index, modified)) = loaded {
                    if record.matches(context.root, context.env) {
                        return Ok(Source {
                            bytes: index,
                            modified,
                            record: Some(body),
                            capture: false,
                            drop: None,
                        });
                    }
                } else {
                    capture = false;
                }
                unusable = Some(drop);
            }
            Ok(_) => return Err(Cause::NotRegular.into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(Cause::Copy.into()),
        }
        let modified = real
            .metadata()
            .and_then(|m| m.modified())
            .map_err(|_| Cause::Copy)?;
        let mut bytes = Vec::new();
        real.read_to_end(&mut bytes).map_err(|_| Cause::Copy)?;
        Ok(Source {
            bytes,
            modified,
            record: None,
            capture,
            drop: unusable,
        })
    }

    fn private_run(
        context: &Context<'_>,
        pathspecs: &[String],
        entry_cap: Option<usize>,
    ) -> Result<(Result<StatusPaths, StatusError>, Option<Unusable>), Failure> {
        let status = crate::git_command::status_on_copy(context.root)
            .map_err(|_| Cause::Refused)?
            .ok_or(Cause::HookSettings)?;
        let real = File::open(context.git_dir.join("index")).map_err(|_| Cause::RealIndex)?;
        let meta = real.metadata().map_err(|_| Cause::RealIndex)?;
        let identity = identity_key(&meta, context.git_dir).ok_or(Cause::RealIndex)?;
        let name = kept_name(context.worktree, &identity);
        let source = source(context, real, &name)?;
        let from_pair = source.record.is_some();
        let snapshot = write_snapshot(
            context.dir,
            context.worktree,
            &source.bytes,
            source.modified,
        )?;
        let body = match source.record {
            Some(body) => Some(body),
            None if source.capture => fs::metadata(&snapshot).ok().and_then(|meta| {
                if test_support::forced(Step::Record) {
                    return None;
                }
                inputs::capture(
                    context.root,
                    context.git_dir,
                    context.common,
                    &source.bytes,
                    &meta,
                    context.env,
                )
                .map(|record| record.encode())
            }),
            None => None,
        };
        test_support::source(if from_pair {
            test_support::Source::Pair
        } else if body.is_some() {
            test_support::Source::Captured
        } else {
            test_support::Source::Refused
        });
        let answer = match run_git(status, pathspecs, entry_cap, &snapshot) {
            Ok(answer) => answer,
            Err(cause) => {
                drop_snapshot(&snapshot);
                let copy = fs::symlink_metadata(context.dir.join(&name))
                    .ok()
                    .map(|m| Unusable {
                        name: name.clone(),
                        dev: m.dev(),
                        ino: m.ino(),
                    });
                return Err(Failure { cause, copy });
            }
        };
        let decided = decide(&snapshot, &source.bytes, context.common);
        if let Some(body) = body {
            if decided.keeps() && !test_support::forced(Step::Publish) {
                publish(context, &name, &snapshot, &body);
            }
        }
        drop_snapshot(&snapshot);
        Ok((answer, source.drop))
    }

    fn publish(context: &Context<'_>, name: &str, snapshot: &Path, body: &[u8]) {
        let prepared = (|| {
            let bytes = fs::read(snapshot).ok()?;
            let modified = fs::metadata(snapshot).ok()?.modified().ok()?;
            let bytes = pair::encode(body, &bytes);
            let pid = std::process::id();
            let names = (0..SNAPSHOT_ATTEMPTS).map(|n| {
                context
                    .dir
                    .join(format!("{}.publish.{pid}.{n}", context.worktree))
            });
            atomic_file::create_exclusive_with(names, |file| {
                file.write_all(&bytes)?;
                file.set_modified(modified)
            })
            .ok()
        })();
        if let Some(path) = prepared {
            let _ = fs::rename(&path, context.dir.join(name));
            let _ = fs::remove_file(path);
        }
    }

    /// Writes `bytes` under a free snapshot name, with `modified` for its
    /// modification time so Git's racy-timestamp rule reads it as it reads the
    /// source.
    fn write_snapshot(
        dir: &Path,
        worktree: &str,
        bytes: &[u8],
        modified: SystemTime,
    ) -> Result<PathBuf, Cause> {
        let pid = std::process::id();
        let names =
            (0..SNAPSHOT_ATTEMPTS).map(|n| dir.join(format!("{worktree}.snapshot.{pid}.{n}")));
        atomic_file::create_exclusive_with(names, |file| {
            if test_support::forced(Step::Copy) {
                return Err(io::Error::other("forced copy failure"));
            }
            file.write_all(bytes)?;
            file.set_modified(modified)
        })
        .map_err(|_| Cause::Copy)
    }

    /// Removes a snapshot and Git's lock on it.
    fn drop_snapshot(snapshot: &Path) {
        let _ = fs::remove_file(snapshot);
        let mut lock = snapshot.as_os_str().to_owned();
        lock.push(".lock");
        let _ = fs::remove_file(PathBuf::from(lock));
    }

    /// The verdict for one snapshot, over the bytes Git left there.
    fn decide(snapshot: &Path, source: &[u8], common: &Path) -> Verdict {
        let Ok(mut bytes) = fs::read(snapshot) else {
            return Verdict::Stop;
        };
        test_support::mutate_snapshot(&mut bytes);
        let verdict = test_support::forced_verdict()
            .unwrap_or_else(|| verdict::compare(source, &bytes, common));
        test_support::record(verdict, &bytes);
        verdict
    }

    /// The status read with Git pointed at `snapshot`. A lock Git takes is the
    /// snapshot's own, and the split-index setting keeps Git from writing a
    /// shared index file into the Git directory.
    fn run_git(
        mut status: Command,
        pathspecs: &[String],
        entry_cap: Option<usize>,
        snapshot: &Path,
    ) -> Result<Result<StatusPaths, StatusError>, Cause> {
        let snapshot = std::path::absolute(snapshot).map_err(|_| Cause::GitRun)?;
        let output = status
            .args(["-c", "core.splitIndex=false", "status"])
            .args(STATUS_ARGS)
            .args(pathspecs)
            .env("GIT_INDEX_FILE", &snapshot)
            .env("GIT_OPTIONAL_LOCKS", "1")
            .output()
            .map_err(|_| Cause::GitRun)?;
        if !output.status.success() {
            return Err(Cause::GitRun);
        }
        match parse_status(&output.stdout, entry_cap) {
            Err(StatusError::GitUnavailable) => Err(Cause::GitRun),
            answer => Ok(answer),
        }
    }

    /// Removes this worktree's kept copies of other identities, a copy this
    /// read found unusable, every snapshot and its lock, every earlier form,
    /// and the files of every dead worktree key, under the exclusive lock only.
    ///
    /// While that lock is held no private run and no snapshot step of this
    /// worktree is active, so each snapshot and lock found is dead. A lock on a
    /// file that is no longer at the reader's name removes nothing. Errors are
    /// ignored: a cleanup never changes an answer.
    fn cleanup(
        readers: &File,
        readers_path: &Path,
        dir: &Path,
        worktree: &str,
        git_dir: &Path,
        common: &Path,
        unusable: Option<&Unusable>,
    ) {
        test_support::at(Point::BeforeCleanupLock);
        if readers.try_lock().is_err() {
            return;
        }
        if !same_file(readers_path, readers) {
            let _ = readers.unlock();
            return;
        }
        let current = fs::metadata(git_dir.join("index"))
            .ok()
            .and_then(|meta| identity_key(&meta, git_dir));
        let listing: Vec<String> = fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|entry| {
                        let file_name = entry.file_name();
                        file_name.to_str().map(str::to_owned)
                    })
                    .collect()
            })
            .unwrap_or_default();
        for name in &listing {
            let remove = match classify(name, worktree) {
                None => false,
                Some(
                    Entry::Snapshot
                    | Entry::Publish
                    | Entry::SnapshotLock
                    | Entry::EarlierCopy
                    | Entry::EarlierLock
                    | Entry::EarlierTemp,
                ) => true,
                Some(Entry::Pair(identity)) => {
                    let found = fs::symlink_metadata(dir.join(name));
                    current.as_deref() != Some(identity)
                        || unusable.is_some_and(|drop| {
                            drop.name == *name
                                && found
                                    .as_ref()
                                    .is_ok_and(|m| m.dev() == drop.dev && m.ino() == drop.ino)
                        })
                        || !found.is_ok_and(|m| m.file_type().is_file())
                }
            };
            if remove {
                let _ = fs::remove_file(dir.join(name));
            }
        }
        reap::remove_dead(dir, &listing, worktree, common);
        let _ = readers.unlock();
    }
}

#[cfg(all(test, unix))]
mod fixtures;
#[cfg(all(test, unix))]
mod snapshot_tests;
#[cfg(all(test, unix))]
mod tests;
#[cfg(all(test, unix))]
mod verdict_tests;

#[cfg(all(test, unix))]
mod attribute_tests;

#[cfg(all(test, unix))]
mod input_change_tests;
#[cfg(all(test, unix))]
mod input_record_tests;
#[cfg(all(test, unix))]
mod removed_worktree_tests;

#[cfg(all(test, unix))]
mod ewah_tests;
