//! The read side of the kept copy: the sequences that expose a status-affecting
//! flag, the states that keep their snapshot, and the invariants around the
//! real index.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use super::fixtures::{
    all, copies, copy_name, diff_files, entries, git, git_dir_listing, leftovers, private,
    real_index_state, scratch, settle, status_dir, the_copy, touch, touch_ago, write,
};
use super::test_support::{force, force_verdict, mutate_with, take_record, Step};
use super::verdict::Verdict;
use super::{Cause, Outcome};
use crate::freshness::status::{shared_status_paths, StatusPaths};
use crate::layout;

fn shared(root: &Path) -> StatusPaths {
    shared_status_paths(root, &all(), None).expect("the shared read answers")
}

/// One read that must answer privately, with the verdict it recorded.
fn read_privately(root: &Path, label: &str) -> Outcome {
    let outcome = private(root, None);
    assert!(
        matches!(outcome, Outcome::Private(Ok(_))),
        "{label}: {outcome:?}"
    );
    outcome
}

/// One read that must answer privately and equal the shared read.
fn agrees(root: &Path, label: &str) {
    let expected = shared(root);
    let outcome = read_privately(root, label);
    assert_eq!(outcome, Outcome::Private(Ok(expected)), "{label}");
}

fn repo_with(label: &str, files: &[(&str, &str)]) -> crate::test_process::TestPath {
    let root = scratch(label);
    git(&root, &["init", "-q", "-b", "main", "."]);
    for (name, body) in files {
        write(&root, name, body);
    }
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    fs::create_dir(root.join(".git").join(layout::SCOUT_DIR)).unwrap();
    settle(&root);
    root
}

/// A sparse checkout whose excluded file is committed.
fn sparse_committed(label: &str) -> crate::test_process::TestPath {
    let root = repo_with(label, &[("keep/a.ts", "a\n"), ("outside/b.ts", "b v1\n")]);
    git(&root, &["sparse-checkout", "set", "keep"]);
    settle(&root);
    root
}

/// A sparse checkout whose excluded file is staged and not committed.
fn sparse_staged(label: &str) -> crate::test_process::TestPath {
    let root = repo_with(label, &[("keep/a.ts", "a\n")]);
    write(&root, "outside/b.ts", "b v1\n");
    git(&root, &["add", "outside/b.ts"]);
    git(&root, &["sparse-checkout", "set", "keep"]);
    settle(&root);
    root
}

/// A sparse checkout that holds its excluded entries as one directory entry.
fn sparse_index(label: &str) -> crate::test_process::TestPath {
    let root = repo_with(label, &[("keep/a.ts", "a\n"), ("outside/b.ts", "b v1\n")]);
    git(&root, &["sparse-checkout", "set", "--sparse-index", "keep"]);
    settle(&root);
    root
}

/// The index's own bytes for a path.
fn index_bytes(root: &Path, path: &str) -> Vec<u8> {
    let out = crate::test_process::git_command()
        .args(["show", &format!(":{path}")])
        .current_dir(root)
        .output()
        .expect("git must run");
    assert!(out.status.success(), "{out:?}");
    out.stdout
}

/// Gives a tracked file beside the sparse entry a fresh stat value, so Git's
/// refresh has data to write back. Without a stat change to persist, a cleared
/// skip-worktree bit may stay only in memory.
fn refresh_stat(root: &Path, seconds: u64) {
    let inside = ["keep/a.ts", "a.txt"]
        .into_iter()
        .find(|name| root.join(name).exists());
    if let Some(name) = inside {
        touch_ago(root, &[name], seconds);
    }
}

/// One sparse-checkout sequence: read, vivify, change, remove.
fn sparse_sequence(root: &Path, label: &str) {
    agrees(root, &format!("{label}: the first read keeps a copy"));
    assert_eq!(copies(root).len(), 1, "{label}: one kept copy");

    let bytes = index_bytes(root, "outside/b.ts");
    write(root, "outside/b.ts", &String::from_utf8(bytes).unwrap());
    agrees(root, &format!("{label}: vivified"));

    write(root, "outside/b.ts", "b v2\n");
    agrees(root, &format!("{label}: changed"));

    fs::remove_file(root.join("outside/b.ts")).unwrap();
    agrees(root, &format!("{label}: removed"));
}

#[test]
fn stat_only_refresh_ac_1_a_committed_sparse_file_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = sparse_committed("snap-ac1-committed");
        sparse_sequence(&root, "committed");
    })
}

#[test]
fn stat_only_refresh_ac_1_a_staged_sparse_file_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = sparse_staged("snap-ac1-staged");
        sparse_sequence(&root, "staged");
    })
}

#[test]
fn stat_only_refresh_ac_1_a_sparse_index_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = sparse_index("snap-ac1-sparse-index");
        sparse_sequence(&root, "sparse index");
    })
}

#[test]
fn stat_only_refresh_ac_1_an_intent_to_add_file_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo_with("snap-ac1-ita", &[("a.txt", "a\n")]);
        write(&root, "ita.txt", "first\n");
        git(&root, &["add", "-N", "ita.txt"]);
        agrees(&root, "intent to add: the first read keeps a copy");
        write(&root, "ita.txt", "second\n");
        agrees(&root, "intent to add: changed");
        fs::remove_file(root.join("ita.txt")).unwrap();
        agrees(&root, "intent to add: removed");
    })
}

#[test]
fn stat_only_refresh_ac_1_an_assume_unchanged_file_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo_with("snap-ac1-assume", &[("a.txt", "a\n")]);
        git(&root, &["update-index", "--assume-unchanged", "a.txt"]);
        agrees(&root, "assume unchanged: the first read keeps a copy");
        write(&root, "a.txt", "a v2\n");
        agrees(&root, "assume unchanged: changed");
        fs::remove_file(root.join("a.txt")).unwrap();
        agrees(&root, "assume unchanged: removed");
    })
}

#[test]
fn stat_only_refresh_ac_1_a_manual_skip_worktree_file_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo_with("snap-ac1-skip", &[("a.txt", "a\n")]);
        git(&root, &["update-index", "--skip-worktree", "a.txt"]);
        agrees(&root, "skip worktree: the first read keeps a copy");
        write(&root, "a.txt", "a v2\n");
        agrees(&root, "skip worktree: changed");
        fs::remove_file(root.join("a.txt")).unwrap();
        agrees(&root, "skip worktree: removed");
    })
}

/// The committed sparse shape answers with no paths at all once the vivified
/// file is gone. A kept snapshot that carries Git's cleared skip-worktree bit
/// answers with that one path instead, which is the difference this ticket
/// removes.
#[test]
fn stat_only_refresh_ac_2_a_forced_stat_only_verdict_loses_the_shared_answer() {
    crate::test_process::run_test(None, || {
        let root = sparse_committed("snap-ac2-forced");
        agrees(&root, "the first read keeps a copy");
        let bytes = index_bytes(&root, "outside/b.ts");
        write(&root, "outside/b.ts", &String::from_utf8(bytes).unwrap());
        touch_ago(&root, &["outside/b.ts"], 40);
        agrees(&root, "vivified");

        force_verdict(Some(Verdict::StatOnly));
        write(&root, "outside/b.ts", "b v2 changed\n");
        touch_ago(&root, &["outside/b.ts"], 30);
        refresh_stat(&root, 130);
        let private_changed = private(&root, None);
        fs::remove_file(root.join("outside/b.ts")).unwrap();
        refresh_stat(&root, 120);
        let private_removed = private(&root, None);
        force_verdict(None);

        assert!(matches!(private_changed, Outcome::Private(Ok(_))));
        assert!(matches!(private_removed, Outcome::Private(Ok(_))));
        assert_eq!(shared(&root), StatusPaths::default(), "the shared read");
        assert_eq!(
            private_removed,
            Outcome::Private(Ok(StatusPaths {
                native: Default::default(),
                utf8: ["outside/b.ts".to_string()].into_iter().collect(),
                lossy: Default::default(),
            })),
            "the forced verdict keeps a copy that reports the removed file"
        );
    })
}

#[test]
fn stat_only_refresh_ac_4_an_unreadable_snapshot_stops_and_keeps_the_copy() {
    crate::test_process::run_test(None, || {
        let root = sparse_committed("snap-ac4-cut");
        agrees(&root, "the first read keeps a copy");
        let copy = the_copy(&root);
        let before = fs::read(&copy).unwrap();

        mutate_with(Box::new(|bytes: &mut Vec<u8>| {
            let keep = bytes.len() / 2;
            bytes.truncate(keep);
        }));
        let outcome = read_privately(&root, "a cut snapshot");
        let record = take_record().expect("a verdict");
        assert_eq!(record.verdict, Verdict::Stop);

        assert_eq!(the_copy(&root), copy);
        assert_eq!(fs::read(&copy).unwrap(), before);
        assert_eq!(outcome, Outcome::Private(Ok(shared(&root))));
        assert_eq!(leftovers(&root), Vec::<String>::new());
    })
}

#[test]
fn stat_only_refresh_ac_4_a_split_original_with_a_bad_shared_index_stops() {
    crate::test_process::run_test(None, || {
        let root = repo_with("snap-ac4-split-bad", &[("a.txt", "a\n")]);
        git(&root, &["update-index", "--split-index"]);
        touch(&root, &["a.txt"]);
        for entry in fs::read_dir(root.join(".git")).unwrap() {
            let path = entry.unwrap().path();
            if path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("sharedindex.")
            {
                let mut bytes = fs::read(&path).unwrap();
                bytes[12 + 8] ^= 0xFF;
                fs::write(&path, bytes).unwrap();
            }
        }

        let outcome = read_privately(&root, "a shared index with a wrong checksum");
        let record = take_record().expect("a verdict");
        assert_eq!(record.verdict, Verdict::Stop);
        assert_eq!(outcome, Outcome::Private(Ok(shared(&root))));
        assert_eq!(copies(&root), Vec::<PathBuf>::new());
    })
}

/// The states where Git rewrites the snapshot. Each one keeps the copy that
/// holds Git's own bytes.
#[test]
fn stat_only_refresh_ac_5_each_refresh_keeps_the_snapshot_git_wrote() {
    crate::test_process::run_test(None, || {
        let plain = repo_with("snap-ac5-v2", &[("a.txt", "a\n"), ("src/b.txt", "b\n")]);
        touch(&plain, &["a.txt", "src/b.txt"]);

        let v4 = repo_with("snap-ac5-v4", &[("a.txt", "a\n"), ("src/b.txt", "b\n")]);
        git(&v4, &["update-index", "--index-version", "4"]);
        touch(&v4, &["a.txt", "src/b.txt"]);

        let split = repo_with("snap-ac5-split", &[("a.txt", "a\n"), ("src/b.txt", "b\n")]);
        git(&split, &["update-index", "--split-index"]);
        touch(&split, &["a.txt", "src/b.txt"]);

        let sparse = repo_with("snap-ac5-sparse", &[("keep/a.ts", "a\n")]);
        git(&sparse, &["sparse-checkout", "set", "keep"]);

        let sparse_index = repo_with("snap-ac5-sparse-index", &[("keep/a.ts", "a\n")]);
        git(
            &sparse_index,
            &["sparse-checkout", "set", "--sparse-index", "keep"],
        );

        let untracked = fresh_untracked_cache("snap-ac5-untracked");
        let constant = fsmonitor_repo("snap-ac5-fsmonitor-constant", "constant-token", false);
        let moving = fsmonitor_repo("snap-ac5-fsmonitor-moving", "", true);

        for (label, root) in [
            ("version 2", &plain),
            ("version 4", &v4),
            ("split first read", &split),
            ("sparse checkout", &sparse),
            ("sparse index", &sparse_index),
            ("untracked cache", &untracked),
            ("constant fsmonitor token", &constant),
            ("moving fsmonitor token", &moving),
        ] {
            read_privately(root, label);
            kept_holds_snapshot(root, label);
            agrees(root, label);
        }
    })
}

fn kept_holds_snapshot(root: &Path, label: &str) {
    let record = take_record().expect("a verdict");
    assert!(
        matches!(
            record.verdict,
            Verdict::StatOnly | Verdict::PermittedExtension
        ),
        "{label}: {:?}",
        record.verdict
    );
    let copy = the_copy(root);
    let bytes = fs::read(&copy).unwrap();
    assert_eq!(
        super::pair::decode(&bytes).unwrap().1,
        record.snapshot,
        "{label}"
    );
    assert_eq!(diff_files(root, &copy), "", "{label}");
}

/// A repository whose first status adds the untracked cache.
fn fresh_untracked_cache(label: &str) -> crate::test_process::TestPath {
    let root = repo_with(label, &[("a.txt", "a\n")]);
    git(&root, &["config", "core.untrackedCache", "true"]);
    write(&root, "untracked.txt", "u\n");
    touch(&root, &["a.txt"]);
    settle(&root);
    root
}

/// A repository with a fsmonitor hook that gives `token`, or a new token on
/// each call through a counter file.
fn fsmonitor_repo(label: &str, token: &str, counting: bool) -> crate::test_process::TestPath {
    let root = repo_with(label, &[("a.txt", "a\n")]);
    let hook = root.join(".git/every-path-changed");
    let body = if counting {
        "#!/bin/sh\nn=$(cat \"$0.count\" 2>/dev/null || printf 0)\nn=$((n + 1))\nprintf '%s' \"$n\" > \"$0.count\"\nprintf 'token-%s\\0/\\0' \"$n\"\n".to_string()
    } else {
        format!("#!/bin/sh\nprintf '{token}\\0/\\0'\n")
    };
    fs::write(&hook, body).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    git(&root, &["config", "core.fsmonitor", hook.to_str().unwrap()]);
    touch(&root, &["a.txt"]);
    settle(&root);
    root
}

#[test]
fn stat_only_refresh_ac_7_the_real_index_and_the_git_dir_are_untouched() {
    crate::test_process::run_test(None, || {
        let root = sparse_committed("snap-ac7-real");
        let index = real_index_state(&root);
        let listing = git_dir_listing(&root);
        sparse_sequence(&root, "sparse checkout");
        assert_eq!(real_index_state(&root), index);
        assert_eq!(git_dir_listing(&root), listing);

        let lock = root.join(".git/index.lock");
        fs::write(&lock, b"held by another process").unwrap();
        agrees(&root, "a held index.lock");
        assert_eq!(fs::read(&lock).unwrap(), b"held by another process");
    })
}

#[test]
fn stat_only_refresh_ac_8_an_earlier_copy_is_never_read_and_is_removed() {
    crate::test_process::run_test(None, || {
        let root = sparse_staged("snap-ac8-earlier");
        agrees(&root, "the first read keeps a copy");
        write(&root, "outside/b.ts", "b v1\n");
        let earlier = earlier_copy(&root, "outside/b.ts");
        fs::remove_file(root.join("outside/b.ts")).unwrap();
        let before = fs::read(&earlier).unwrap();
        let meta = fs::metadata(&earlier).unwrap();

        let readers = root
            .join(".git")
            .join(layout::SCOUT_DIR)
            .join(layout::STATUS_INDEX_DIR)
            .join(format!("{}.readers", worktree_key(&root)));
        let held = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&readers)
            .unwrap();
        held.lock_shared().unwrap();
        agrees(&root, "an earlier copy beside a held reader lock");
        held.unlock().unwrap();

        let after = fs::metadata(&earlier).unwrap();
        assert_eq!(fs::read(&earlier).unwrap(), before);
        assert_eq!((after.dev(), after.ino()), (meta.dev(), meta.ino()));

        agrees(&root, "the next read removes the earlier copy");
        assert!(!earlier.exists(), "the earlier copy is removed");
    })
}

/// Writes the copy an earlier build kept under the old name, holding the bytes
/// Git writes after a vivified file clears its skip-worktree bit.
fn earlier_copy(root: &Path, path: &str) -> PathBuf {
    let worktree = worktree_key(root);
    let meta = fs::metadata(root.join(".git/index")).unwrap();
    let identity = super::unix::identity_key(&meta, &root.join(".git")).unwrap();
    let earlier = status_dir(root).join(format!("{worktree}.{identity}.index"));
    let stale = scratch("snap-ac8-stale").join("snapshot");
    fs::write(&stale, fs::read(root.join(".git/index")).unwrap()).unwrap();
    let out = crate::test_process::git_command()
        .args(["status", "--porcelain=v1", "-z", "--", path])
        .current_dir(root)
        .env("GIT_INDEX_FILE", &stale)
        .env("GIT_OPTIONAL_LOCKS", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    fs::write(&earlier, fs::read(&stale).unwrap()).unwrap();
    earlier
}

fn worktree_key(root: &Path) -> String {
    super::unix::key(crate::freshness::record::owner_of(root).unwrap().as_bytes())
}

#[test]
fn stat_only_refresh_ac_5_a_corrupt_copy_is_dropped_after_its_git_run_fails() {
    crate::test_process::run_test(None, || {
        let root = repo_with("snap-ac5-corrupt", &[("a.txt", "a\n")]);
        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));
        let bytes = fs::read(copy_name(&root)).unwrap();
        let (record, _) = super::pair::decode(&bytes).unwrap();
        fs::write(
            copy_name(&root),
            super::pair::encode(record, b"not an index"),
        )
        .unwrap();

        let outcome = private(&root, None);

        assert_eq!(outcome, Outcome::Fallback(Cause::GitRun));
        assert_eq!(copies(&root), Vec::<PathBuf>::new());
        assert_eq!(
            crate::freshness::status::git_status_paths(&root, &all(), None),
            shared_status_paths(&root, &all(), None)
        );
    })
}

#[test]
fn stat_only_refresh_ac_4_a_forced_copy_failure_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo_with("snap-ac4-forced-copy", &[("a.txt", "a\n")]);
        force(Some(Step::Copy));
        let outcome = private(&root, None);
        force(None);

        assert_eq!(outcome, Outcome::Fallback(Cause::Copy));
        assert_eq!(copies(&root), Vec::<PathBuf>::new());
        assert_eq!(entries(&status_dir(&root)).len(), 1, "only the reader lock");
        assert_eq!(
            crate::freshness::status::git_status_paths(&root, &all(), None),
            shared_status_paths(&root, &all(), None)
        );
    })
}
