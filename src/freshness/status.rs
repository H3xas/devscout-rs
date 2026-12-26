//! The crate's one `git status` reader.
//!
//! Two callers want the same facts at different costs: `map` wants the complete
//! set of paths Git reports as changed inside its scope, and a query wants the
//! same set bounded by [`STATUS_ENTRY_CAP`] so a pathological tree cannot stall
//! an answer. One parser serves both, always `-z` (NUL-separated), always
//! fail-closed: a spawn failure, a non-zero exit, a truncated answer or a
//! malformed record is [`StatusError::GitUnavailable`], never an empty set, so
//! no caller mistakes "could not check" for "confirmed clean".
//!
//! A record's path is data, not a frame rule. Source candidates retain their
//! exact native bytes through validated artifact keys. Replacement text is
//! kept separately only to identify unsupported configuration shapes, which
//! must not certify a source index.
//!
//! `--no-renames` deliberately: a rename then shows as a deletion plus an
//! addition, which is exactly the pair of paths a content comparison needs, and
//! it removes the `-z` rename record's second path field from the grammar.
//!
//! The read runs on a private copy of the worktree's index, so the stat data
//! Git refreshes is kept and the next read does not hash the same files again.
//! The rule:
//!
//! - Each worktree has at most one kept copy, `<worktree>.<identity>.pair`, in
//!   `<git-common-dir>/scout/status-index/`.
//!   Its name joins a key of the worktree's Git directory and a key of the real
//!   index's file identity (device, inode, size, modification and change
//!   time) and of the Git directory's `sharedindex.*` files (name, inode, size
//!   and mode). Git rewrites the index by a rename, so each rewrite names a new
//!   copy, and a kept copy never receives bytes written for another index.
//!   A copy Git has written no longer reads a shared index, so a removed or
//!   replaced shared file must name a new copy, which then fails as the shared
//!   read does.
//! - A pair binds its index bytes to a record of conversion inputs. The record
//!   holds environment digests, the Git executable and stat data for config
//!   origins, fixed scope paths, include targets, branch HEAD when needed,
//!   info/global/system attributes and `.gitattributes` at the root and each
//!   ancestor directory of a tracked entry. Missing candidates are recorded too.
//!   Links include their target's stat data. System candidates include
//!   `/etc/gitattributes`, the executable prefix's `etc/gitattributes` and
//!   `share/git-core/gitattributes`, plus `git var GIT_ATTR_SYSTEM` when known.
//! - A later read checks only recorded stats and environment. A change or an
//!   input modification time in the record's second or later uses the real
//!   index again. A pair-source read carries its original record unchanged.
//!   Capture consults Git's origin listing rather than parsing configuration.
//!   A failed capture, tree-sourced attributes or an unreadable pair prevents
//!   keeping a pair; the private snapshot still answers from the real index.
//! - Git never runs on the kept copy. Each read writes a snapshot of its source,
//!   `<worktree>.snapshot.<pid>.<n>`, and gives it the source's modification
//!   time, so Git's racy-timestamp rule reads it as it reads the source. The
//!   source is the kept copy, or the real index when no copy is kept.
//! - Git runs with `GIT_INDEX_FILE` set to the snapshot and with split index
//!   off, so the only lock it takes is the snapshot's own and it creates no
//!   file in the Git directory. Like the shared read, a read of a split index
//!   renews the modification time of its shared file. The real index and its
//!   `index.lock` are never written, locked or removed.
//! - The read compares the snapshot with its source and gives one of four
//!   verdicts. `stat-only` means that only the seven stat fields differ, and
//!   `permitted-extension` means that only the fsmonitor (`FSMN`), the
//!   untracked-cache (`UNTR`) or the end-of-entries (`EOIE`) extension differs.
//!   Both verdicts keep the snapshot: an input record and the index bytes are
//!   published as one pair by a single rename. `different` and `stop` drop the snapshot and leave
//!   the previous copy, so a status-affecting flag Git cleared, such as the
//!   skip-worktree bit of a vivified sparse-checkout file, never reaches a
//!   copy. `stop` covers an input the reader cannot frame.
//! - A read holds a shared lock on the worktree's reader lock until its Git run
//!   exits, and checks after the lock that the locked file is the file at its
//!   name. A lock on a file that was unlinked or replaced under the read gives
//!   the shared read. Old copies, snapshots, dead Git locks and temporary files
//!   are removed only under the exclusive lock, which a read only tries for, so
//!   no read waits and no copy is removed under a running read. The cleanup
//!   makes the same check after its own lock.
//! - A worktree key is live while it is the common Git folder, while its
//!   `worktrees/` entry holds a `locked` file, or while that entry's `gitdir`
//!   names an existing path. An entry with neither is dead, even while its
//!   folder stands. A read also removes the files of every dead worktree,
//!   under that key's exclusive lock and after a second check of its liveness,
//!   and it removes that key's reader lock last. A live set that cannot be read
//!   in full removes nothing.
//! - A failed snapshot or status step, a hook setting of the repository, and any
//!   `GIT_INDEX_FILE`, `GIT_DIR`, `GIT_WORK_TREE` or `GIT_COMMON_DIR` in the
//!   environment, gives the shared read on the real index: today's read, with `--no-optional-locks` so it never takes
//!   `index.lock` out from under a user running Git in the same tree. That read
//!   is also the only one on a platform other than Unix. No read runs when the
//!   repository's own programs cannot be turned off.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::status_index::{self, Outcome};

/// The most `git status` records a bounded read accepts.
///
/// A tree past it reports [`StatusError::BudgetExceeded`] rather than a
/// truncated set, because a truncated set cannot tell "nothing else changed"
/// from "the rest is unknown".
pub const STATUS_ENTRY_CAP: usize = 5_000;

/// Why a `git status` read produced no usable path set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusError {
    /// Git could not be spawned, exited non-zero, or produced output this
    /// reader cannot parse, or the repository's own programs could not be
    /// turned off for it.
    GitUnavailable,
    /// The read produced more records than the requested cap allows.
    BudgetExceeded,
}

/// The pathspecs that cover a scope: each scope directory literally, `"."`
/// meaning the whole repo.
#[must_use]
pub fn scope_pathspecs(scope: &[String]) -> Vec<String> {
    scope
        .iter()
        .map(|d| {
            if d == "." {
                ".".to_string()
            } else {
                format!(":(literal){d}")
            }
        })
        .collect()
}

/// One status answer's exact UTF-8 and native source keys, plus conservative
/// display-shape information for unsupported configuration inputs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusPaths {
    /// Paths Git reported as valid UTF-8.
    pub utf8: BTreeSet<String>,
    /// Exact artifact keys of non-UTF-8 source candidates.
    pub native: BTreeSet<String>,
    /// The lossy text of the paths Git reported in other bytes.
    pub lossy: BTreeSet<String>,
}

/// One `git status --porcelain -z` run over `pathspecs`, split into the UTF-8
/// paths it reports and the lossy text of the paths it cannot report as UTF-8.
///
/// `entry_cap` bounds the number of records: `None` takes every record (the
/// `map` side, which must see the whole union), `Some(n)` reports
/// [`StatusError::BudgetExceeded`] past `n` (the query side).
///
/// When the repository's own programs cannot be turned off, this repository gets
/// [`StatusError::GitUnavailable`] from then on, for as long as the thread lives.
pub fn git_status_paths(
    root: &Path,
    pathspecs: &[String],
    entry_cap: Option<usize>,
) -> Result<StatusPaths, StatusError> {
    match status_index::read(root, pathspecs, entry_cap, &|name| std::env::var_os(name)) {
        Outcome::Private(answer) => answer,
        Outcome::Fallback(_) => shared_status_paths(root, pathspecs, entry_cap),
    }
}

/// The arguments after `status` that both reads pass, before the pathspecs.
///
/// Git reads a submodule's own edits with a second Git that uses the
/// submodule's settings. `dirty` leaves those edits out and still reports a
/// submodule whose checked-out revision changed.
pub(super) const STATUS_ARGS: [&str; 6] = [
    "--porcelain=v1",
    "-z",
    "--untracked-files=all",
    "--no-renames",
    "--ignore-submodules=dirty",
    "--",
];

/// The shared read: `git status` on the real index, without optional locks.
pub(super) fn shared_status_paths(
    root: &Path,
    pathspecs: &[String],
    entry_cap: Option<usize>,
) -> Result<StatusPaths, StatusError> {
    let mut cmd = crate::git_command::status(crate::repo::git_path(root).as_ref())
        .map_err(|_| StatusError::GitUnavailable)?;
    cmd.arg("status").args(STATUS_ARGS);
    for p in pathspecs {
        cmd.arg(p);
    }
    let output = cmd.output().map_err(|_| StatusError::GitUnavailable)?;
    if !output.status.success() {
        return Err(StatusError::GitUnavailable);
    }
    parse_status(&output.stdout, entry_cap)
}

/// Splits a `git status --porcelain=v1 -z` answer into its paths.
///
/// Git terminates every record, so an answer whose last byte is not that
/// terminator is truncated output, and its tail read as a record would be a
/// path Git never reported. The frame is checked before any record, so a
/// truncated answer is never mistaken for one that is merely over the cap. The
/// empty piece a trailing NUL leaves behind is the only one dropped; an empty
/// record anywhere else fails the record shape check.
///
/// The cap, the frame and the record shape are checked before the UTF-8 split,
/// so a cut answer or an empty record still fails when the rest of the answer
/// holds a non-UTF-8 path.
pub(super) fn parse_status(
    bytes: &[u8],
    entry_cap: Option<usize>,
) -> Result<StatusPaths, StatusError> {
    let records = match bytes.split_last() {
        None => return Ok(StatusPaths::default()),
        Some((0, rest)) => rest.split(|b| *b == 0),
        Some(_) => return Err(StatusError::GitUnavailable),
    };
    let mut paths = StatusPaths::default();
    for (index, record) in records.enumerate() {
        if entry_cap.is_some_and(|cap| index >= cap) {
            return Err(StatusError::BudgetExceeded);
        }
        if record.len() < 4 || record[2] != b' ' {
            return Err(StatusError::GitUnavailable);
        }
        let path = if record.starts_with(b"?? ") {
            record[3..].strip_suffix(b"/").unwrap_or(&record[3..])
        } else {
            &record[3..]
        };
        crate::repo_path::RepoPath::from_bytes(path).map_err(|_| StatusError::GitUnavailable)?;
        match std::str::from_utf8(path) {
            Ok(path) => {
                paths.utf8.insert(path.to_string());
            }
            Err(_) => {
                let native = crate::repo_path::RepoPath::from_bytes(path)
                    .map_err(|_| StatusError::GitUnavailable)?;
                paths.native.insert(native.key());
                paths
                    .lossy
                    .insert(String::from_utf8_lossy(path).into_owned());
            }
        }
    }
    Ok(paths)
}

/// A plain bool over [`git_status_paths`], for callers that only need "is
/// anything dirty in scope".
///
/// A status that cannot be read, of the root or of a submodule, counts as
/// dirty: nothing shows that the tree is clean. So does a tree past the cap.
///
/// `unchanged` holds the hits that `super::unchanged` proved to be none, with
/// their digests. Each is read again here, because it can change before the status.
///
/// A non-UTF-8 record counts here where a query and `map` judge it by shape:
/// this bool only asks whether anything changed, and the bytes of such a path
/// are as changed as any other. Without this count, one such record would hide
/// every dirty path behind it.
#[must_use]
pub fn is_working_tree_dirty(
    root: &Path,
    scope: &[String],
    unchanged: &BTreeMap<String, String>,
) -> bool {
    let status = git_status_paths(root, &scope_pathspecs(scope), Some(STATUS_ENTRY_CAP));
    let clean = status.is_ok_and(|paths| {
        paths.native.is_empty()
            && paths.lossy.is_empty()
            && (paths.utf8.iter()).all(|path| super::still_unchanged(root, unchanged, path))
    });
    !clean || has_dirty_submodule(root)
}

/// The edits inside checked-out submodules, which [`STATUS_ARGS`] leaves out.
/// The shared read keeps the status index out of a submodule's Git directory.
fn has_dirty_submodule(root: &Path) -> bool {
    let all = scope_pathspecs(&[".".to_string()]);
    crate::walk::submodules(root).map_or(true, |inner| {
        inner.iter().any(|inner| {
            shared_status_paths(inner, &all, Some(STATUS_ENTRY_CAP))
                .map_or(true, |paths| paths != StatusPaths::default())
                || has_dirty_submodule(inner)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use std::process::Stdio;

    fn scratch(label: &str) -> crate::test_process::TestPath {
        (crate::test_process::fresh_dir(&format!("scout-freshness-status-{label}")))
            .canonicalize()
            .unwrap()
    }

    fn git(dir: &Path, args: &[&str]) {
        let out = crate::test_process::git_command()
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::null())
            .output()
            .expect("git must be installed");
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    // Commits the working tree the way the integration fixtures do. `commit-tree`
    // still needs an identity, and a CI runner sets none, so `capture` supplies it.
    fn commit_all(dir: &Path) {
        git(dir, &["add", "-A"]);
        let tree = capture(dir, &["write-tree"]);
        let sha = capture(dir, &["commit-tree", &tree, "-m", "init"]);
        git(dir, &["update-ref", "refs/heads/master", &sha]);
        git(dir, &["symbolic-ref", "HEAD", "refs/heads/master"]);
    }

    fn capture(dir: &Path, args: &[&str]) -> String {
        let out = crate::test_process::git_command()
            .args(args)
            .env("GIT_AUTHOR_NAME", "devscout-test")
            .env("GIT_AUTHOR_EMAIL", "devscout-test@example.com")
            .env("GIT_COMMITTER_NAME", "devscout-test")
            .env("GIT_COMMITTER_EMAIL", "devscout-test@example.com")
            .current_dir(dir)
            .stdin(Stdio::null())
            .output()
            .expect("git must be installed");
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn repo(label: &str) -> crate::test_process::TestPath {
        let dir = scratch(label);
        git(&dir, &["init", "-q", "."]);
        dir
    }

    #[test]
    fn scope_pathspecs_marks_each_dir_literal() {
        crate::test_process::run_test(None, || {
            assert_eq!(
                scope_pathspecs(&["src".to_string(), "app".to_string()]),
                vec![":(literal)src".to_string(), ":(literal)app".to_string()]
            );
            assert_eq!(scope_pathspecs(&[".".to_string()]), vec![".".to_string()]);
        })
    }

    #[test]
    fn a_clean_repo_reads_as_an_empty_set_not_a_failure() {
        crate::test_process::run_test(None, || {
            let dir = repo("clean");
            fs::write(dir.join("a.cs"), "class A {}\n").unwrap();
            commit_all(&dir);
            let set = git_status_paths(&dir, &[".".to_string()], None).unwrap();
            assert_eq!(set, StatusPaths::default());
        })
    }

    #[test]
    fn untracked_files_and_paths_with_spaces_quotes_and_non_ascii_parse() {
        crate::test_process::run_test(None, || {
            let dir = repo("names");
            let names = [
                "has space.cs",
                // Windows forbids double quotes in filenames.
                #[cfg(unix)]
                "has\"quote.cs",
                "café.cs",
                "plain.cs",
            ];
            for name in names {
                fs::write(dir.join(name), "class A {}\n").unwrap();
            }
            let set = git_status_paths(&dir, &[".".to_string()], None).unwrap();
            for name in names {
                assert!(set.utf8.contains(name), "{name} missing from {set:?}");
            }
        })
    }

    #[test]
    fn pathspecs_bound_the_read_to_the_scope() {
        crate::test_process::run_test(None, || {
            let dir = repo("scope");
            fs::create_dir_all(dir.join("src")).unwrap();
            fs::create_dir_all(dir.join("other")).unwrap();
            fs::write(dir.join("src/in.cs"), "class A {}\n").unwrap();
            fs::write(dir.join("other/out.cs"), "class B {}\n").unwrap();
            let set = git_status_paths(&dir, &scope_pathspecs(&["src".to_string()]), None).unwrap();
            assert!(set.utf8.contains("src/in.cs"));
            assert!(!set.utf8.contains("other/out.cs"), "{set:?}");
        })
    }

    #[test]
    fn a_cap_reports_budget_rather_than_a_truncated_set() {
        crate::test_process::run_test(None, || {
            let dir = repo("cap");
            for i in 0..3 {
                fs::write(dir.join(format!("f{i}.cs")), "class A {}\n").unwrap();
            }
            let at_cap = git_status_paths(&dir, &[".".to_string()], Some(3)).unwrap();
            assert_eq!(at_cap.utf8.len(), 3);
            assert_eq!(
                git_status_paths(&dir, &[".".to_string()], Some(2)),
                Err(StatusError::BudgetExceeded)
            );
        })
    }

    #[test]
    fn a_status_that_cannot_be_read_is_not_clean() {
        crate::test_process::run_test(None, || {
            let dir = scratch("norepo");
            fs::write(dir.join("a.cs"), "class A {}\n").unwrap();
            assert_eq!(
                git_status_paths(&dir, &[".".to_string()], None),
                Err(StatusError::GitUnavailable)
            );
            assert!(is_working_tree_dirty(
                &dir,
                &[".".to_string()],
                &BTreeMap::new()
            ));
        })
    }

    #[test]
    fn a_dirty_tree_reports_true() {
        crate::test_process::run_test(None, || {
            let dir = repo("dirty");
            fs::write(dir.join("a.cs"), "class A {}\n").unwrap();
            commit_all(&dir);
            fs::write(dir.join("a.cs"), "class A { int X; }\n").unwrap();
            assert!(is_working_tree_dirty(
                &dir,
                &[".".to_string()],
                &BTreeMap::new()
            ));
        })
    }

    /// A committed repository with a committed submodule at `sub`.
    fn with_submodule(label: &str) -> crate::test_process::TestPath {
        let inner = repo(&format!("{label}-inner"));
        fs::write(inner.join("a.cs"), "class A {}\n").unwrap();
        commit_all(&inner);
        let dir = repo(label);
        let from = inner.to_str().unwrap();
        let allow = "protocol.file.allow=always";
        git(&dir, &["-c", allow, "submodule", "add", from, "sub"]);
        commit_all(&dir);
        dir
    }

    #[test]
    fn git_settings_ac_2_submodule_commit() {
        crate::test_process::run_test(None, || {
            let dir = with_submodule("moved");
            let all = [".".to_string()];
            assert!(git_status_paths(&dir, &all, None).unwrap().utf8.is_empty());
            fs::write(dir.join("sub/b.cs"), "class B {}\n").unwrap();
            assert!(git_status_paths(&dir, &all, None).unwrap().utf8.is_empty());
            commit_all(&dir.join("sub"));
            git(&dir.join("sub"), &["reset", "-q", "--hard", "master"]);
            let moved = git_status_paths(&dir, &all, None).unwrap();
            assert!(moved.utf8.contains("sub"), "{moved:?}");
        })
    }

    #[test]
    fn git_settings_ac_2_compiler_facts_see_inner_edits() {
        crate::test_process::run_test(None, || {
            let dir = with_submodule("inner-edit");
            let all = [".".to_string()];
            assert!(!is_working_tree_dirty(&dir, &all, &BTreeMap::new()));
            let marker = dir.join(".git/monitor-ran");
            let monitor = format!("echo ran >> '{}'; false", marker.display());
            git(&dir.join("sub"), &["config", "core.fsmonitor", &monitor]);
            fs::write(dir.join("sub/a.cs"), "class A { int X; }\n").unwrap();
            assert!(is_working_tree_dirty(&dir, &all, &BTreeMap::new()));
            assert!(!marker.exists(), "the submodule's monitor ran");
        })
    }

    #[test]
    fn git_settings_ac_2_an_unreadable_submodule_is_not_clean() {
        crate::test_process::run_test(None, || {
            let dir = with_submodule("inner-unreadable");
            let all = [".".to_string()];
            assert!(!is_working_tree_dirty(&dir, &all, &BTreeMap::new()));
            let index = dir.join(".git/modules/sub/index");
            fs::write(index, b"no index").unwrap();
            assert!(git_status_paths(&dir, &all, None).unwrap().utf8.is_empty());
            assert!(is_working_tree_dirty(&dir, &all, &BTreeMap::new()));
        })
    }

    #[test]
    fn git_settings_ac_2_only_a_named_hit_is_cleared() {
        crate::test_process::run_test(None, || {
            let dir = repo("cleared");
            for name in ["a.cs", "b.cs"] {
                fs::write(dir.join(name), "class A {}\n").unwrap();
            }
            commit_all(&dir);
            let all = [".".to_string()];
            let text = "class A { int X; }\n";
            let digest = super::super::record::sha256_hex(text.as_bytes());
            let cleared = BTreeMap::from([("a.cs".to_string(), digest)]);
            fs::write(dir.join("a.cs"), text).unwrap();
            assert!(!is_working_tree_dirty(&dir, &all, &cleared));
            // Edited after the bytes were read, or no longer there.
            fs::write(dir.join("a.cs"), "class A { int Y; }\n").unwrap();
            assert!(is_working_tree_dirty(&dir, &all, &cleared));
            fs::remove_file(dir.join("a.cs")).unwrap();
            assert!(is_working_tree_dirty(&dir, &all, &cleared));
            #[cfg(unix)]
            {
                fs::write(dir.join(".git/copy"), text).unwrap();
                std::os::unix::fs::symlink(".git/copy", dir.join("a.cs")).unwrap();
                assert!(is_working_tree_dirty(&dir, &all, &cleared));
                fs::remove_file(dir.join("a.cs")).unwrap();
            }
            fs::write(dir.join("a.cs"), text).unwrap();
            fs::write(dir.join("b.cs"), "class B {}\n").unwrap();
            assert!(is_working_tree_dirty(&dir, &all, &cleared));
        })
    }

    const CAPS: [Option<usize>; 3] = [None, Some(1), Some(10)];

    fn refused(bytes: &[u8], caps: &[Option<usize>]) {
        for cap in caps {
            assert_eq!(
                parse_status(bytes, *cap),
                Err(StatusError::GitUnavailable),
                "{:?} with cap {cap:?}",
                String::from_utf8_lossy(bytes)
            );
        }
    }

    fn status(paths: &[&str]) -> StatusPaths {
        StatusPaths {
            native: BTreeSet::new(),
            utf8: paths.iter().map(|p| (*p).to_string()).collect(),
            lossy: BTreeSet::new(),
        }
    }

    #[cfg(unix)]
    fn native(bytes: &[u8]) -> StatusPaths {
        StatusPaths {
            native: [crate::repo_path::RepoPath::from_bytes(bytes).unwrap().key()]
                .into_iter()
                .collect(),
            utf8: BTreeSet::new(),
            lossy: [String::from_utf8_lossy(bytes).into_owned()]
                .into_iter()
                .collect(),
        }
    }

    #[test]
    fn status_framing_ac_1_a_lone_cut_record_is_refused() {
        crate::test_process::run_test(None, || {
            refused(b" M src/WidgetImpl.cs", &CAPS);
            refused(b" M src/WidgetImpl.c", &CAPS);
        })
    }

    #[test]
    fn status_framing_ac_1_complete_records_then_a_cut_record_are_refused() {
        crate::test_process::run_test(None, || {
            refused(b" M src/IWidget.cs\0 M src/Widget", &[None, Some(10)]);
            refused(b" M a.cs\0?? b.cs\0 M c", &[None, Some(10)]);
        })
    }

    #[test]
    fn status_framing_ac_1_a_cut_inside_the_status_letters_is_refused() {
        crate::test_process::run_test(None, || {
            refused(b" ", &CAPS);
            refused(b"?", &CAPS);
            refused(b" M a.cs\0?", &[None, Some(10)]);
            refused(b" M a.cs\0 M", &[None, Some(10)]);
        })
    }

    #[test]
    fn status_framing_ac_1_a_cut_answer_past_the_cap_is_refused_not_over_budget() {
        crate::test_process::run_test(None, || {
            refused(
                b" M a.cs\0 M b.cs\0 M c.cs\0 M d",
                &[Some(1), Some(2), Some(3)],
            );
        })
    }

    #[test]
    fn status_framing_ac_2_a_lone_nul_is_refused() {
        crate::test_process::run_test(None, || {
            refused(b"\0", &[None, Some(10)]);
        })
    }

    #[test]
    fn status_framing_ac_2_an_empty_first_record_is_refused() {
        crate::test_process::run_test(None, || {
            refused(b"\0 M src/WidgetImpl.cs\0", &[None, Some(10)]);
        })
    }

    #[test]
    fn status_framing_ac_2_an_empty_record_between_records_is_refused() {
        crate::test_process::run_test(None, || {
            refused(b" M a.cs\0\0 M b.cs\0", &[None, Some(10)]);
        })
    }

    #[test]
    fn status_framing_ac_2_a_second_nul_at_the_end_is_refused() {
        crate::test_process::run_test(None, || {
            refused(b" M src/WidgetImpl.cs\0\0", &[None, Some(10)]);
        })
    }

    #[test]
    fn status_framing_ac_3_an_empty_answer_is_the_empty_set() {
        crate::test_process::run_test(None, || {
            for cap in [None, Some(0), Some(10)] {
                assert_eq!(
                    parse_status(b"", cap),
                    Ok(StatusPaths::default()),
                    "cap {cap:?}"
                );
            }
        })
    }

    #[test]
    fn status_framing_ac_3_terminated_records_give_their_paths() {
        crate::test_process::run_test(None, || {
            let answer =
            " M has space.cs\0?? has\"quote.cs\0 D café.cs\0AM plain.cs\0?? new\nline.cs\0 M -dash.cs\0"
                .as_bytes();
            let want = status(&[
                "has space.cs",
                "has\"quote.cs",
                "café.cs",
                "plain.cs",
                "new\nline.cs",
                "-dash.cs",
            ]);
            for cap in [None, Some(6), Some(10)] {
                assert_eq!(parse_status(answer, cap), Ok(want.clone()), "cap {cap:?}");
            }
        })
    }

    #[test]
    fn status_framing_ac_3_a_well_formed_answer_past_the_cap_is_over_budget() {
        crate::test_process::run_test(None, || {
            let answer = b" M a.cs\0 M b.cs\0 M c.cs\0";
            assert_eq!(
                parse_status(answer, Some(2)),
                Err(StatusError::BudgetExceeded)
            );
            assert_eq!(
                parse_status(answer, Some(3)),
                Ok(status(&["a.cs", "b.cs", "c.cs"]))
            );
            // The cap is still checked before the shape of the record it stops at.
            assert_eq!(
                parse_status(b" M a.cs\0 M b.cs\0x\0", Some(2)),
                Err(StatusError::BudgetExceeded)
            );
        })
    }

    // The Git record contains a raw Unix filename byte.
    #[cfg(unix)]
    #[test]
    fn non_utf8_status_ac_1_a_lone_non_utf8_record_is_kept_apart() {
        crate::test_process::run_test(None, || {
            for cap in [None, Some(1), Some(10)] {
                assert_eq!(
                    parse_status(b"?? caf\xe9.cs\0", cap),
                    Ok(native(b"caf\xe9.cs")),
                    "cap {cap:?}"
                );
            }
        })
    }

    // The middle Git record names a raw-byte Unix file.
    #[cfg(unix)]
    #[test]
    fn non_utf8_status_ac_1_a_non_utf8_record_between_utf8_records_is_kept_apart() {
        crate::test_process::run_test(None, || {
            let answer = b" M src/IWidget.cs\0?? src/caf\xe9.cs\0 D src/Widget.cs\0";
            let want = StatusPaths {
                native: [crate::repo_path::RepoPath::from_bytes(b"src/caf\xe9.cs")
                    .unwrap()
                    .key()]
                .into_iter()
                .collect(),
                utf8: ["src/IWidget.cs".to_string(), "src/Widget.cs".to_string()]
                    .into_iter()
                    .collect(),
                lossy: ["src/caf\u{fffd}.cs".to_string()].into_iter().collect(),
            };
            for cap in [None, Some(3), Some(10)] {
                assert_eq!(parse_status(answer, cap), Ok(want.clone()), "cap {cap:?}");
            }
        })
    }

    // The status variants refer to a raw-byte Unix name.
    #[cfg(unix)]
    #[test]
    fn non_utf8_status_ac_1_each_status_letter_keeps_the_record_apart() {
        crate::test_process::run_test(None, || {
            for letters in [&b"??"[..], b" M", b" D"] {
                let mut answer = letters.to_vec();
                answer.extend_from_slice(b" src/caf\xe9.cs\0");
                for cap in [None, Some(1), Some(10)] {
                    assert_eq!(
                        parse_status(&answer, cap),
                        Ok(native(b"src/caf\xe9.cs")),
                        "{letters:?} with cap {cap:?}"
                    );
                }
            }
        })
    }

    // The cap includes a valid raw-byte Unix path.
    #[cfg(unix)]
    #[test]
    fn non_utf8_status_ac_1_the_cap_counts_a_non_utf8_record() {
        crate::test_process::run_test(None, || {
            let answer = b" M a.cs\0?? caf\xe9.cs\0";
            assert_eq!(
                parse_status(answer, Some(1)),
                Err(StatusError::BudgetExceeded)
            );
            assert_eq!(
                parse_status(answer, Some(2)),
                Ok(StatusPaths {
                    native: [crate::repo_path::RepoPath::from_bytes(b"caf\xe9.cs")
                        .unwrap()
                        .key()]
                    .into_iter()
                    .collect(),
                    utf8: ["a.cs".to_string()].into_iter().collect(),
                    lossy: ["caf\u{fffd}.cs".to_string()].into_iter().collect(),
                })
            );
        })
    }

    #[test]
    fn non_utf8_status_ac_1_a_cut_answer_or_empty_record_still_refuses() {
        crate::test_process::run_test(None, || {
            refused(b"?? caf\xe9.cs\0 M a", &[None, Some(10)]);
            refused(b"?? caf\xe9.cs\0\0 M a.cs\0", &[None, Some(10)]);
        })
    }

    #[test]
    fn worktree_index_ac_2_git_directory_status_records_remain_well_framed() {
        assert_eq!(
            parse_status(b"?? worktrees/nested/\0", None),
            Ok(status(&["worktrees/nested"]))
        );
        refused(b"?? /\0", &CAPS);
        refused(b" M worktrees/nested/\0", &CAPS);
    }

    #[test]
    fn a_scratch_directory_left_by_an_earlier_run_is_never_reopened() {
        crate::test_process::run_test(None, || {
            let base = scratch("reuse");
            let stale = base.join("stale");
            fs::create_dir(&stale).unwrap();
            fs::write(stale.join("a.cs"), "class A { }\n").unwrap();

            let claimed = crate::test_process::claim_dir(stale.clone());

            assert_ne!(
                claimed, stale,
                "a directory an earlier run holds is not reused"
            );
            assert!(
                !claimed.join("a.cs").exists(),
                "a claimed scratch directory holds no earlier run's file"
            );
        })
    }
}
