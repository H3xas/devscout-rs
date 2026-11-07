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
//! A record's path is data, not a frame rule. Git reports a path that is not
//! valid UTF-8 as its own bytes, and the index cannot name such a path, so the
//! reader keeps those records apart from the UTF-8 ones: the UTF-8 paths
//! compare as bytes, and each non-UTF-8 path is judged by the shape of its
//! lossy text. One such record therefore decides only its own path, never the
//! freshness of the whole tree.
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
//! - A failed snapshot or status step, and any `GIT_INDEX_FILE`, `GIT_DIR`, `GIT_WORK_TREE`
//!   or `GIT_COMMON_DIR` in the environment, gives the shared read on the real
//!   index: today's read, with `--no-optional-locks` so it never takes
//!   `index.lock` out from under a user running Git in the same tree. That read
//!   is also the only one on a platform other than Unix.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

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
    /// reader cannot parse.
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

/// A `git status` answer split by whether each path is valid UTF-8.
///
/// [`utf8`](Self::utf8) holds the records Git reported in valid UTF-8, exact
/// and comparable with the record and the digest table. [`lossy`](Self::lossy)
/// holds the replacement-character text of the records it reported in other
/// bytes: the index cannot name those paths, so each caller judges them by
/// their shape instead of comparing their bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusPaths {
    /// Paths Git reported as valid UTF-8.
    pub utf8: BTreeSet<String>,
    /// The lossy text of the paths Git reported in other bytes.
    pub lossy: BTreeSet<String>,
}

/// One `git status --porcelain -z` run over `pathspecs`, split into the UTF-8
/// paths it reports and the lossy text of the paths it cannot report as UTF-8.
///
/// `entry_cap` bounds the number of records: `None` takes every record (the
/// `map` side, which must see the whole union), `Some(n)` reports
/// [`StatusError::BudgetExceeded`] past `n` (the query side).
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
pub(super) const STATUS_ARGS: [&str; 5] = [
    "--porcelain=v1",
    "-z",
    "--untracked-files=all",
    "--no-renames",
    "--",
];

/// The shared read: `git status` on the real index, without optional locks.
pub(super) fn shared_status_paths(
    root: &Path,
    pathspecs: &[String],
    entry_cap: Option<usize>,
) -> Result<StatusPaths, StatusError> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(root)
        .args(["--no-optional-locks", "status"])
        .args(STATUS_ARGS);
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
        match std::str::from_utf8(&record[3..]) {
            Ok(path) => {
                paths.utf8.insert(path.to_string());
            }
            Err(_) => {
                paths
                    .lossy
                    .insert(String::from_utf8_lossy(&record[3..]).into_owned());
            }
        }
    }
    Ok(paths)
}

/// A plain bool over [`git_status_paths`], for callers that only need "is
/// anything dirty in scope".
///
/// Fail-open to `false` on unavailable Git, the same default the compiler-fact
/// freshness path persisted before this moved: a root Git cannot answer for is
/// not "dirty", it is unknown. A tree past the cap is dirty by any reading, so
/// the bounded arm answers `true` rather than pretending it is clean.
///
/// A non-UTF-8 record counts here where a query and `map` judge it by shape:
/// this bool only asks whether anything changed, and the bytes of such a path
/// are as changed as any other. Without this count, one such record would hide
/// every dirty path behind it.
#[must_use]
pub fn is_working_tree_dirty(root: &Path, scope: &[String]) -> bool {
    match git_status_paths(root, &scope_pathspecs(scope), Some(STATUS_ENTRY_CAP)) {
        Ok(paths) => !paths.utf8.is_empty() || !paths.lossy.is_empty(),
        Err(StatusError::BudgetExceeded) => true,
        Err(StatusError::GitUnavailable) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Stdio;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn scratch(label: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let wanted = std::env::temp_dir().join(format!(
            "scout-freshness-status-{label}-{}-{n}",
            std::process::id()
        ));
        fs::canonicalize(claim(wanted)).unwrap()
    }

    // Claims a new directory at `wanted`, or at the first free `-<n>` variant: a
    // repeated process id and counter must not reopen an earlier run's directory
    // and with it the files a test expects to have created itself.
    fn claim(wanted: PathBuf) -> PathBuf {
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

    fn repo(label: &str) -> PathBuf {
        let dir = scratch(label);
        git(&dir, &["init", "-q", "."]);
        dir
    }

    #[test]
    fn scope_pathspecs_marks_each_dir_literal() {
        assert_eq!(
            scope_pathspecs(&["src".to_string(), "app".to_string()]),
            vec![":(literal)src".to_string(), ":(literal)app".to_string()]
        );
        assert_eq!(scope_pathspecs(&[".".to_string()]), vec![".".to_string()]);
    }

    #[test]
    fn a_clean_repo_reads_as_an_empty_set_not_a_failure() {
        let dir = repo("clean");
        fs::write(dir.join("a.cs"), "class A {}\n").unwrap();
        commit_all(&dir);
        let set = git_status_paths(&dir, &[".".to_string()], None).unwrap();
        assert_eq!(set, StatusPaths::default());
    }

    #[test]
    fn untracked_files_and_paths_with_spaces_quotes_and_non_ascii_parse() {
        let dir = repo("names");
        for name in ["has space.cs", "has\"quote.cs", "café.cs", "plain.cs"] {
            fs::write(dir.join(name), "class A {}\n").unwrap();
        }
        let set = git_status_paths(&dir, &[".".to_string()], None).unwrap();
        for name in ["has space.cs", "has\"quote.cs", "café.cs", "plain.cs"] {
            assert!(set.utf8.contains(name), "{name} missing from {set:?}");
        }
    }

    #[test]
    fn pathspecs_bound_the_read_to_the_scope() {
        let dir = repo("scope");
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::create_dir_all(dir.join("other")).unwrap();
        fs::write(dir.join("src/in.cs"), "class A {}\n").unwrap();
        fs::write(dir.join("other/out.cs"), "class B {}\n").unwrap();
        let set = git_status_paths(&dir, &scope_pathspecs(&["src".to_string()]), None).unwrap();
        assert!(set.utf8.contains("src/in.cs"));
        assert!(!set.utf8.contains("other/out.cs"), "{set:?}");
    }

    #[test]
    fn a_cap_reports_budget_rather_than_a_truncated_set() {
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
    }

    #[test]
    fn a_non_repo_is_git_unavailable_and_false() {
        let dir = scratch("norepo");
        fs::write(dir.join("a.cs"), "class A {}\n").unwrap();
        assert_eq!(
            git_status_paths(&dir, &[".".to_string()], None),
            Err(StatusError::GitUnavailable)
        );
        assert!(!is_working_tree_dirty(&dir, &[".".to_string()]));
    }

    #[test]
    fn a_dirty_tree_reports_true() {
        let dir = repo("dirty");
        fs::write(dir.join("a.cs"), "class A {}\n").unwrap();
        commit_all(&dir);
        fs::write(dir.join("a.cs"), "class A { int X; }\n").unwrap();
        assert!(is_working_tree_dirty(&dir, &[".".to_string()]));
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
            utf8: paths.iter().map(|p| (*p).to_string()).collect(),
            lossy: BTreeSet::new(),
        }
    }

    fn lossy(paths: &[&str]) -> StatusPaths {
        StatusPaths {
            utf8: BTreeSet::new(),
            lossy: paths.iter().map(|p| (*p).to_string()).collect(),
        }
    }

    #[test]
    fn status_framing_ac_1_a_lone_cut_record_is_refused() {
        refused(b" M src/WidgetImpl.cs", &CAPS);
        refused(b" M src/WidgetImpl.c", &CAPS);
    }

    #[test]
    fn status_framing_ac_1_complete_records_then_a_cut_record_are_refused() {
        refused(b" M src/IWidget.cs\0 M src/Widget", &[None, Some(10)]);
        refused(b" M a.cs\0?? b.cs\0 M c", &[None, Some(10)]);
    }

    #[test]
    fn status_framing_ac_1_a_cut_inside_the_status_letters_is_refused() {
        refused(b" ", &CAPS);
        refused(b"?", &CAPS);
        refused(b" M a.cs\0?", &[None, Some(10)]);
        refused(b" M a.cs\0 M", &[None, Some(10)]);
    }

    #[test]
    fn status_framing_ac_1_a_cut_answer_past_the_cap_is_refused_not_over_budget() {
        refused(
            b" M a.cs\0 M b.cs\0 M c.cs\0 M d",
            &[Some(1), Some(2), Some(3)],
        );
    }

    #[test]
    fn status_framing_ac_2_a_lone_nul_is_refused() {
        refused(b"\0", &[None, Some(10)]);
    }

    #[test]
    fn status_framing_ac_2_an_empty_first_record_is_refused() {
        refused(b"\0 M src/WidgetImpl.cs\0", &[None, Some(10)]);
    }

    #[test]
    fn status_framing_ac_2_an_empty_record_between_records_is_refused() {
        refused(b" M a.cs\0\0 M b.cs\0", &[None, Some(10)]);
    }

    #[test]
    fn status_framing_ac_2_a_second_nul_at_the_end_is_refused() {
        refused(b" M src/WidgetImpl.cs\0\0", &[None, Some(10)]);
    }

    #[test]
    fn status_framing_ac_3_an_empty_answer_is_the_empty_set() {
        for cap in [None, Some(0), Some(10)] {
            assert_eq!(
                parse_status(b"", cap),
                Ok(StatusPaths::default()),
                "cap {cap:?}"
            );
        }
    }

    #[test]
    fn status_framing_ac_3_terminated_records_give_their_paths() {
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
    }

    #[test]
    fn status_framing_ac_3_a_well_formed_answer_past_the_cap_is_over_budget() {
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
    }

    #[test]
    fn non_utf8_status_ac_1_a_lone_non_utf8_record_is_kept_apart() {
        for cap in [None, Some(1), Some(10)] {
            assert_eq!(
                parse_status(b"?? caf\xe9.cs\0", cap),
                Ok(lossy(&["caf\u{fffd}.cs"])),
                "cap {cap:?}"
            );
        }
    }

    #[test]
    fn non_utf8_status_ac_1_a_non_utf8_record_between_utf8_records_is_kept_apart() {
        let answer = b" M src/IWidget.cs\0?? src/caf\xe9.cs\0 D src/Widget.cs\0";
        let want = StatusPaths {
            utf8: ["src/IWidget.cs".to_string(), "src/Widget.cs".to_string()]
                .into_iter()
                .collect(),
            lossy: ["src/caf\u{fffd}.cs".to_string()].into_iter().collect(),
        };
        for cap in [None, Some(3), Some(10)] {
            assert_eq!(parse_status(answer, cap), Ok(want.clone()), "cap {cap:?}");
        }
    }

    #[test]
    fn non_utf8_status_ac_1_each_status_letter_keeps_the_record_apart() {
        for letters in [&b"??"[..], b" M", b" D"] {
            let mut answer = letters.to_vec();
            answer.extend_from_slice(b" src/caf\xe9.cs\0");
            for cap in [None, Some(1), Some(10)] {
                assert_eq!(
                    parse_status(&answer, cap),
                    Ok(lossy(&["src/caf\u{fffd}.cs"])),
                    "{letters:?} with cap {cap:?}"
                );
            }
        }
    }

    #[test]
    fn non_utf8_status_ac_1_the_cap_counts_a_non_utf8_record() {
        let answer = b" M a.cs\0?? caf\xe9.cs\0";
        assert_eq!(
            parse_status(answer, Some(1)),
            Err(StatusError::BudgetExceeded)
        );
        assert_eq!(
            parse_status(answer, Some(2)),
            Ok(StatusPaths {
                utf8: ["a.cs".to_string()].into_iter().collect(),
                lossy: ["caf\u{fffd}.cs".to_string()].into_iter().collect(),
            })
        );
    }

    #[test]
    fn non_utf8_status_ac_1_a_cut_answer_or_empty_record_still_refuses() {
        refused(b"?? caf\xe9.cs\0 M a", &[None, Some(10)]);
        refused(b"?? caf\xe9.cs\0\0 M a.cs\0", &[None, Some(10)]);
    }

    #[test]
    fn a_scratch_directory_left_by_an_earlier_run_is_never_reopened() {
        let base = scratch("reuse");
        let stale = base.join("stale");
        fs::create_dir(&stale).unwrap();
        fs::write(stale.join("a.cs"), "class A { }\n").unwrap();

        let claimed = claim(stale.clone());

        assert_ne!(
            claimed, stale,
            "a directory an earlier run holds is not reused"
        );
        assert!(
            !claimed.join("a.cs").exists(),
            "a claimed scratch directory holds no earlier run's file"
        );
    }
}
