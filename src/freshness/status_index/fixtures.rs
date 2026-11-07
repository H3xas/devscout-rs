//! The scratch repository, the Git calls and the answer helpers the status
//! index cases share.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use super::unix::{identity_key, kept_name, key};
use super::{read, Cause, Outcome};
use crate::freshness::record::owner_of;
use crate::freshness::status::{git_status_paths, shared_status_paths, StatusPaths};
use crate::layout;

pub(super) static COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) fn scratch(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let wanted = std::env::temp_dir().join(format!(
        "scout-status-copy-{label}-{}-{n}",
        std::process::id()
    ));
    fs::canonicalize(claim(wanted)).unwrap()
}

// A repeated process id and counter must not reopen an earlier run's
// directory, whose copies and locks the test would then count as its own.
pub(super) fn claim(wanted: PathBuf) -> PathBuf {
    let name = wanted
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    for attempt in 0..10_000u32 {
        let candidate = if attempt == 0 {
            wanted.clone()
        } else {
            wanted.with_file_name(format!("{name}-{attempt}"))
        };
        match fs::create_dir(&candidate) {
            Ok(()) => return candidate,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => panic!("create scratch dir {}: {e}", candidate.display()),
        }
    }
    panic!("no free scratch directory name for {}", wanted.display());
}

pub(super) fn git(dir: &Path, args: &[&str]) -> String {
    let out = crate::test_process::git_command()
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "devscout-test")
        .env("GIT_AUTHOR_EMAIL", "devscout-test@example.com")
        .env("GIT_COMMITTER_NAME", "devscout-test")
        .env("GIT_COMMITTER_EMAIL", "devscout-test@example.com")
        .stdin(Stdio::null())
        .output()
        .expect("git must be installed");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

pub(super) fn git_with_index(dir: &Path, index: &Path, args: &[&str]) -> String {
    let out = crate::test_process::git_command()
        .args(args)
        .current_dir(dir)
        .env("GIT_INDEX_FILE", index)
        .stdin(Stdio::null())
        .output()
        .expect("git must be installed");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

pub(super) const FILES: [&str; 3] = ["a.txt", "src/b.txt", "src/c.txt"];

/// A committed repository with an artifact directory, as `map` leaves one.
pub(super) fn repo(label: &str) -> PathBuf {
    let dir = scratch(label);
    git(&dir, &["init", "-q", "-b", "main", "."]);
    for name in FILES {
        write(&dir, name, &format!("{name} v1\n"));
    }
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    fs::create_dir(dir.join(".git").join(layout::SCOUT_DIR)).unwrap();
    settle(&dir);
    dir
}

pub(super) fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// A detached linked worktree of `root`, at a path beside it.
pub(super) fn linked(root: &Path, label: &str) -> PathBuf {
    let path = root.with_file_name(format!(
        "{}-{label}",
        root.file_name().unwrap().to_string_lossy()
    ));
    git(
        root,
        &["worktree", "add", "-q", "--detach", path.to_str().unwrap()],
    );
    path
}

/// The shared Git directory of `root`.
pub(super) fn common(root: &Path) -> PathBuf {
    crate::repo::git_common_dir(root).unwrap()
}

/// The key the status directory names one worktree's files by.
pub(super) fn worktree_key(root: &Path) -> String {
    key(owner_of(root).unwrap().as_bytes())
}

/// Every worktree key the names of `dir` carry.
pub(super) fn keys_in(dir: &Path) -> BTreeSet<String> {
    entries(dir)
        .iter()
        .filter_map(|name| super::names::key_of(name).map(str::to_owned))
        .collect()
}

/// The names of `dir` that belong to one worktree key.
pub(super) fn names_of(dir: &Path, worktree: &str) -> Vec<String> {
    entries(dir)
        .into_iter()
        .filter(|name| super::names::key_of(name) == Some(worktree))
        .collect()
}

/// Writes one name of each form the cleanup removes for `worktree`.
pub(super) fn plant(dir: &Path, worktree: &str) -> Vec<String> {
    let identity = "0123456789abcdef";
    let names = vec![
        format!("{worktree}.{identity}.pair"),
        format!("{worktree}.publish.7.0"),
        format!("{worktree}.snapshot.7.0"),
        format!("{worktree}.snapshot.7.0.lock"),
        format!("{worktree}.{identity}.index"),
        format!("{worktree}.{identity}.index.lock"),
        format!(".{worktree}.{identity}.index.tmp.7.0"),
        format!("{worktree}.readers"),
    ];
    fs::create_dir_all(dir).unwrap();
    for name in &names {
        fs::write(dir.join(name), b"planted").unwrap();
    }
    names
}

/// Gives every file in `names` a new modification time and the same bytes.
///
/// The time lies seconds in the past, so a copy Git writes now is newer than
/// every touched file and Git's racy-timestamp rule never smudges them.
pub(super) fn touch(root: &Path, names: &[&str]) {
    touch_ago(root, names, 30);
}

// Some Git builds compare stat times in whole seconds, so two touches of one
// file inside a test lie whole seconds apart.
pub(super) fn touch_ago(root: &Path, names: &[&str], seconds: u64) {
    let past = SystemTime::now() - Duration::from_secs(seconds);
    for name in names {
        let file = fs::File::options()
            .write(true)
            .open(root.join(name))
            .unwrap();
        file.set_modified(past).unwrap();
    }
}

pub(super) fn all() -> Vec<String> {
    vec![".".to_string()]
}

pub(super) fn process_env_without_index_overrides(name: &str) -> Option<OsString> {
    if super::OVERRIDES.contains(&name) {
        None
    } else {
        std::env::var_os(name)
    }
}

pub(super) fn settle(root: &Path) {
    touch(root, &[".git/config"]);
    if root.join(".git/config.worktree").exists() {
        touch(root, &[".git/config.worktree"]);
    }
}

pub(super) fn private(root: &Path, cap: Option<usize>) -> Outcome {
    read(root, &all(), cap, &process_env_without_index_overrides)
}

pub(super) fn status_dir(root: &Path) -> PathBuf {
    root.join(".git")
        .join(layout::SCOUT_DIR)
        .join(layout::STATUS_INDEX_DIR)
}

pub(super) fn entries(dir: &Path) -> BTreeSet<String> {
    match fs::read_dir(dir) {
        Ok(read) => read
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => BTreeSet::new(),
    }
}

pub(super) fn copies(root: &Path) -> Vec<PathBuf> {
    entries(&status_dir(root))
        .into_iter()
        .filter(|name| name.ends_with(".pair"))
        .map(|name| status_dir(root).join(name))
        .collect()
}

pub(super) fn the_copy(root: &Path) -> PathBuf {
    let found = copies(root);
    assert_eq!(found.len(), 1, "one copy: {found:?}");
    found.into_iter().next().unwrap()
}

/// Every entry of the status directory that is not a copy or a reader lock.
pub(super) fn leftovers(root: &Path) -> Vec<String> {
    entries(&status_dir(root))
        .into_iter()
        .filter(|name| !name.ends_with(".pair") && !name.ends_with(".readers"))
        .collect()
}

/// The name the read gives the copy of `root`'s current real index.
pub(super) fn copy_name(root: &Path) -> PathBuf {
    let worktree = key(owner_of(root).unwrap().as_bytes());
    let meta = fs::metadata(root.join(".git/index")).unwrap();
    let identity = identity_key(&meta, &root.join(".git")).unwrap();
    status_dir(root).join(kept_name(&worktree, &identity))
}

pub(super) fn shared_indexes(root: &Path) -> Vec<PathBuf> {
    entries(&root.join(".git"))
        .into_iter()
        .filter(|name| name.starts_with("sharedindex."))
        .map(|name| root.join(".git").join(name))
        .collect()
}

/// A split-index repository whose tracked files are all stale.
pub(super) fn split_repo(label: &str) -> PathBuf {
    let root = repo(label);
    git(&root, &["update-index", "--split-index"]);
    touch(&root, &FILES);
    settle(&root);
    root
}

pub(super) fn diff_files(root: &Path, index: &Path) -> String {
    if index.extension().is_some_and(|e| e == "pair") {
        let bytes = fs::read(index).unwrap();
        let (_, index) = super::pair::decode(&bytes).unwrap();
        let snapshot = scratch("pair-diff").join("index");
        fs::write(&snapshot, index).unwrap();
        git_with_index(root, &snapshot, &["diff-files", "--name-only"])
    } else {
        git_with_index(root, index, &["diff-files", "--name-only"])
    }
}

pub(super) fn utf8(paths: &[&str]) -> StatusPaths {
    StatusPaths {
        utf8: paths.iter().map(|p| (*p).to_string()).collect(),
        lossy: BTreeSet::new(),
    }
}

/// Asserts that the private read answers, twice, what the shared read answers.
pub(super) fn same_answer(root: &Path, cap: Option<usize>, state: &str) {
    for round in ["new copy", "refreshed copy"] {
        let shared = shared_status_paths(root, &all(), cap);
        assert_eq!(
            private(root, cap),
            Outcome::Private(shared),
            "{state}, {round}"
        );
    }
}

pub(super) fn falls_back(root: &Path, outcome: Outcome, cause: Cause) {
    assert_eq!(outcome, Outcome::Fallback(cause));
    assert_eq!(
        git_status_paths(root, &all(), None),
        shared_status_paths(root, &all(), None)
    );
}

/// The real index's bytes and file identity.
pub(super) fn real_index_state(root: &Path) -> (Vec<u8>, [i64; 7]) {
    let path = root.join(".git/index");
    let meta = fs::metadata(&path).unwrap();
    let identity = [
        meta.dev() as i64,
        meta.ino() as i64,
        meta.size() as i64,
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec(),
    ];
    (fs::read(path).unwrap(), identity)
}

/// Every path under the Git directory, outside the artifact directory.
pub(super) fn git_dir_listing(root: &Path) -> BTreeSet<PathBuf> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeSet<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(base).unwrap().to_path_buf();
            if rel == Path::new(layout::SCOUT_DIR) {
                continue;
            }
            if fs::symlink_metadata(&path).unwrap().is_dir() {
                walk(base, &path, out);
            }
            out.insert(rel);
        }
    }
    let base = root.join(".git");
    let mut out = BTreeSet::new();
    walk(&base, &base, &mut out);
    out
}
