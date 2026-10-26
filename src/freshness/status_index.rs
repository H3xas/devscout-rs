//! The private index copy behind [`crate::freshness::status::git_status_paths`].
//!
//! [`crate::freshness::status`] states the rule; this module holds its steps.
//! Every step that cannot complete answers [`Outcome::Fallback`], and the
//! caller then runs the shared read on the real index, so a failure here costs
//! time and never changes an answer.
//!
//! The order is what keeps a copy from vanishing under a reader. Git reads a
//! missing `GIT_INDEX_FILE` as an empty index and exits 0, which would report
//! every tracked file as deleted. So a read holds a shared lock on its
//! worktree's reader lock from before it looks for the copy until its Git run
//! exits, and a cleanup removes entries only under the exclusive lock. Every
//! lock is a try: no read ever waits.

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
    Fallback(#[cfg_attr(not(test), allow(dead_code))] Cause),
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
    /// The copy could not be written or published.
    Copy,
    /// The entry at the copy name is not a regular file.
    NotRegular,
    /// The private Git run failed to spawn, exited non-zero, or gave an answer
    /// that does not parse.
    GitRun,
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
        unix::read(root, pathspecs, entry_cap)
    }
    #[cfg(not(unix))]
    {
        let _ = (root, pathspecs, entry_cap);
        Outcome::Fallback(Cause::Platform)
    }
}

#[cfg(unix)]
mod unix {
    use std::fs::{self, File};
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use sha2::{Digest, Sha256};

    use super::{Cause, Outcome};
    use crate::atomic_file;
    use crate::freshness::record::owner_of;
    use crate::freshness::status::{parse_status, StatusError, StatusPaths, STATUS_ARGS};
    use crate::layout;
    use crate::repo::{git_common_dir, git_dir_for};

    /// The hex digits of a worktree key and of an identity key.
    const KEY_LEN: usize = 16;

    pub(super) fn read(root: &Path, pathspecs: &[String], entry_cap: Option<usize>) -> Outcome {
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
        let Some(readers) = open_regular(&dir.join(format!("{worktree}.readers"))) else {
            return Outcome::Fallback(Cause::ReaderLock);
        };
        if readers.try_lock_shared().is_err() {
            return Outcome::Fallback(Cause::ReaderLock);
        }
        let run = private_run(root, pathspecs, entry_cap, &dir, &worktree, &git_dir);
        let _ = readers.unlock();
        let failed = run
            .as_ref()
            .err()
            .and_then(|failure| failure.copy.as_deref());
        cleanup(&readers, &dir, &worktree, &git_dir, failed);
        match run {
            Ok(answer) => Outcome::Private(answer),
            Err(failure) => Outcome::Fallback(failure.cause),
        }
    }

    /// A failed private step, with the copy name the cleanup must drop when
    /// the copy itself is suspect.
    struct Failure {
        cause: Cause,
        copy: Option<String>,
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
        if test_support::forced(test_support::Step::StatusDir) {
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
    fn open_regular(path: &Path) -> Option<File> {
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
        let seen = fs::symlink_metadata(path).ok()?;
        let opened = file.metadata().ok()?;
        let same = seen.file_type().is_file()
            && opened.is_file()
            && seen.dev() == opened.dev()
            && seen.ino() == opened.ino();
        same.then_some(file)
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

    fn private_run(
        root: &Path,
        pathspecs: &[String],
        entry_cap: Option<usize>,
        dir: &Path,
        worktree: &str,
        git_dir: &Path,
    ) -> Result<Result<StatusPaths, StatusError>, Failure> {
        let mut real = File::open(git_dir.join("index")).map_err(|_| Cause::RealIndex)?;
        let meta = real.metadata().map_err(|_| Cause::RealIndex)?;
        let identity = identity_key(&meta, git_dir).ok_or(Cause::RealIndex)?;
        let name = format!("{worktree}.{identity}.index");
        let copy = dir.join(&name);
        let suspect = |cause| Failure {
            cause,
            copy: Some(name.clone()),
        };
        ensure_copy(&mut real, &meta, &copy).map_err(suspect)?;
        run_git(root, pathspecs, entry_cap, &copy).map_err(suspect)
    }

    /// Makes `copy` hold the real index's bytes and modification time, unless
    /// a regular file is already there.
    pub(super) fn ensure_copy(
        real: &mut File,
        meta: &fs::Metadata,
        copy: &Path,
    ) -> Result<(), Cause> {
        match fs::symlink_metadata(copy) {
            Ok(found) if found.file_type().is_file() => return Ok(()),
            Ok(_) => return Err(Cause::NotRegular),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(Cause::Copy),
        }
        let modified = meta.modified().map_err(|_| Cause::Copy)?;
        let created = atomic_file::create_exclusive_with(atomic_file::tmp_names(copy), |file| {
            if test_support::forced(test_support::Step::Copy) {
                return Err(io::Error::other("forced copy failure"));
            }
            io::copy(real, file)?;
            file.set_modified(modified)
        })
        .map_err(|_| Cause::Copy)?;
        if test_support::forced(test_support::Step::Publish) {
            let _ = fs::remove_file(&created);
            return Err(Cause::Copy);
        }
        atomic_file::publish_if_absent(&created, copy).map_err(|_| Cause::Copy)?;
        match fs::symlink_metadata(copy) {
            Ok(found) if found.file_type().is_file() => Ok(()),
            _ => Err(Cause::NotRegular),
        }
    }

    /// The status read with Git pointed at `copy`. A lock Git takes is the
    /// copy's own, and the split-index setting keeps Git from writing a shared
    /// index file into the Git directory.
    fn run_git(
        root: &Path,
        pathspecs: &[String],
        entry_cap: Option<usize>,
        copy: &Path,
    ) -> Result<Result<StatusPaths, StatusError>, Cause> {
        let copy = std::path::absolute(copy).map_err(|_| Cause::GitRun)?;
        let output = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["-c", "core.splitIndex=false", "status"])
            .args(STATUS_ARGS)
            .args(pathspecs)
            .env("GIT_INDEX_FILE", &copy)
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

    /// The names a cleanup may remove, for one worktree key.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Entry<'a> {
        /// `<worktree>.<identity>.index`
        Copy(&'a str),
        /// `<worktree>.<identity>.index.lock`, Git's lock on a copy.
        GitLock,
        /// `.<worktree>.<identity>.index.tmp.<pid>.<n>`, a copy step's file.
        Temp,
    }

    pub(super) fn classify<'a>(name: &'a str, worktree: &str) -> Option<Entry<'a>> {
        if let Some(rest) = name.strip_prefix('.') {
            let (identity, tail) = split_key(rest, worktree)?;
            let numbers = tail.strip_prefix(".index.tmp.")?;
            let (pid, counter) = numbers.split_once('.')?;
            let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            return (is_key(identity) && digits(pid) && digits(counter)).then_some(Entry::Temp);
        }
        let (identity, tail) = split_key(name, worktree)?;
        if !is_key(identity) {
            return None;
        }
        match tail {
            ".index" => Some(Entry::Copy(identity)),
            ".index.lock" => Some(Entry::GitLock),
            _ => None,
        }
    }

    /// Splits `<worktree>.<identity><tail>` into the identity and the tail.
    fn split_key<'a>(name: &'a str, worktree: &str) -> Option<(&'a str, &'a str)> {
        let rest = name.strip_prefix(worktree)?.strip_prefix('.')?;
        rest.split_at_checked(KEY_LEN)
    }

    fn is_key(text: &str) -> bool {
        text.len() == KEY_LEN && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    /// Removes this worktree's copies of other identities, a copy this read
    /// found unusable, and every Git lock and temporary file, under the
    /// exclusive lock only.
    ///
    /// While that lock is held no private run and no copy step of this
    /// worktree is active, so each lock and temporary file found is dead.
    /// Errors are ignored: a cleanup never changes an answer.
    fn cleanup(readers: &File, dir: &Path, worktree: &str, git_dir: &Path, failed: Option<&str>) {
        if readers.try_lock().is_err() {
            return;
        }
        let current = fs::metadata(git_dir.join("index"))
            .ok()
            .and_then(|meta| identity_key(&meta, git_dir));
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let file_name = entry.file_name();
                let Some(name) = file_name.to_str() else {
                    continue;
                };
                let remove = match classify(name, worktree) {
                    None => false,
                    Some(Entry::GitLock | Entry::Temp) => true,
                    Some(Entry::Copy(identity)) => {
                        current.as_deref() != Some(identity)
                            || failed == Some(name)
                            || !entry.file_type().is_ok_and(|kind| kind.is_file())
                    }
                };
                if remove {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        let _ = readers.unlock();
    }

    /// The step-failure switch: a test forces a step to fail that the
    /// filesystem cannot make fail reliably. The cargo test runner gives each
    /// test its own thread, and the read runs on its caller's thread, so a
    /// forced step reaches exactly one test.
    pub(super) mod test_support {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(in crate::freshness) enum Step {
            StatusDir,
            Copy,
            Publish,
        }

        #[cfg(test)]
        thread_local! {
            static FORCED: std::cell::Cell<Option<Step>> = const { std::cell::Cell::new(None) };
        }

        #[cfg(test)]
        pub(in crate::freshness) fn force(step: Option<Step>) {
            FORCED.with(|slot| slot.set(step));
        }

        #[cfg(test)]
        pub(super) fn forced(step: Step) -> bool {
            FORCED.with(|slot| slot.get() == Some(step))
        }

        #[cfg(not(test))]
        pub(super) fn forced(_: Step) -> bool {
            false
        }
    }
}

#[cfg(all(test, unix))]
mod tests;
