use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use super::fixtures::*;
use super::test_support::{force, Step};
use super::unix::{classify, key, Entry};
use super::{read, Cause, Outcome};
use crate::freshness::record::owner_of;
use crate::freshness::status::{
    git_status_paths, is_working_tree_dirty, shared_status_paths, StatusError, STATUS_ENTRY_CAP,
};
use crate::layout;

#[test]
fn private_status_index_ac_1_a_status_read_refreshes_the_copy_and_not_the_real_index() {
    crate::test_process::run_test(None, || {
        let root = repo("ac1-read");
        touch(&root, &FILES);
        assert!(!diff_files(&root, &root.join(".git/index")).is_empty());

        assert_eq!(git_status_paths(&root, &all(), None), Ok(utf8(&[])));

        assert_eq!(diff_files(&root, &the_copy(&root)), "");
        assert_eq!(
            diff_files(&root, &root.join(".git/index")),
            "a.txt\nsrc/b.txt\nsrc/c.txt"
        );
    })
}

#[test]
fn private_status_index_ac_1_a_dirty_check_refreshes_the_copy() {
    crate::test_process::run_test(None, || {
        let root = repo("ac1-dirty");
        touch(&root, &FILES);

        assert!(!is_working_tree_dirty(&root, &all(), &Default::default()));

        assert_eq!(diff_files(&root, &the_copy(&root)), "");
        assert!(!diff_files(&root, &root.join(".git/index")).is_empty());
    })
}

#[test]
fn private_status_index_ac_1_a_split_copy_is_kept_between_reads() {
    crate::test_process::run_test(None, || {
        let root = split_repo("ac1-split");

        assert_eq!(git_status_paths(&root, &all(), None), Ok(utf8(&[])));
        let copy = the_copy(&root);
        assert_eq!(copy, copy_name(&root));
        assert_eq!(diff_files(&root, &copy), "");

        assert_eq!(git_status_paths(&root, &all(), None), Ok(utf8(&[])));
        assert_eq!(the_copy(&root), copy, "the second read keeps the copy");
        assert!(!diff_files(&root, &root.join(".git/index")).is_empty());
    })
}

#[test]
fn private_status_index_ac_2_the_real_index_and_the_git_dir_are_untouched() {
    crate::test_process::run_test(None, || {
        let stale = repo("ac2-stale");
        touch(&stale, &FILES);
        let fresh = repo("ac2-fresh");
        let split = repo("ac2-split");
        git(&split, &["update-index", "--split-index"]);
        touch(&split, &FILES);
        write(&split, "a.txt", "a.txt v2\n");

        for root in [&stale, &fresh, &split] {
            let index = real_index_state(root);
            let listing = git_dir_listing(root);
            for _ in 0..2 {
                assert!(matches!(private(root, None), Outcome::Private(Ok(_))));
            }
            assert_eq!(real_index_state(root), index, "{}", root.display());
            assert_eq!(git_dir_listing(root), listing, "{}", root.display());
        }
    })
}

#[test]
fn private_status_index_ac_2_a_held_index_lock_neither_blocks_nor_changes_the_read() {
    crate::test_process::run_test(None, || {
        let root = repo("ac2-lock");
        touch(&root, &FILES);
        write(&root, "src/b.txt", "src/b.txt v2\n");
        let lock = root.join(".git/index.lock");
        fs::write(&lock, b"held by another process").unwrap();

        same_answer(&root, None, "a held index.lock");

        assert_eq!(fs::read(&lock).unwrap(), b"held by another process");
    })
}

#[test]
fn private_status_index_ac_3_each_matrix_state_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo("ac3-matrix");
        same_answer(&root, None, "clean");
        write(&root, "a.txt", "a.txt v2\n");
        same_answer(&root, None, "unstaged edit");
        git(&root, &["add", "a.txt"]);
        same_answer(&root, None, "staged edit");
        write(&root, "a.txt", "a.txt v1\n");
        same_answer(&root, None, "staged edit reverted in the worktree");
        write(&root, "new.txt", "new\n");
        same_answer(&root, None, "untracked file");
        fs::remove_file(root.join("src/c.txt")).unwrap();
        same_answer(&root, None, "deleted file");
        write(&root, "added.txt", "added\n");
        git(&root, &["add", "-N", "added.txt"]);
        same_answer(&root, None, "intent-to-add entry");
        git(&root, &["update-index", "--skip-worktree", "src/b.txt"]);
        write(&root, "src/b.txt", "hidden edit\n");
        same_answer(&root, None, "skip-worktree entry");
    })
}

#[test]
fn private_status_index_ac_3_an_unmerged_entry_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo("ac3-unmerged");
        git(&root, &["checkout", "-q", "-b", "side"]);
        write(&root, "a.txt", "side\n");
        git(&root, &["commit", "-q", "-am", "side"]);
        git(&root, &["checkout", "-q", "main"]);
        write(&root, "a.txt", "main\n");
        git(&root, &["commit", "-q", "-am", "main"]);
        let merge = crate::test_process::git_command()
            .args(["merge", "-q", "side"])
            .current_dir(&root)
            .env("GIT_AUTHOR_NAME", "devscout-test")
            .env("GIT_AUTHOR_EMAIL", "devscout-test@example.com")
            .env("GIT_COMMITTER_NAME", "devscout-test")
            .env("GIT_COMMITTER_EMAIL", "devscout-test@example.com")
            .output()
            .unwrap();
        assert!(!merge.status.success(), "the merge must conflict");

        same_answer(&root, None, "unmerged entry");
    })
}

#[test]
fn private_status_index_ac_3_a_split_index_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo("ac3-split");
        git(&root, &["update-index", "--split-index"]);
        write(&root, "a.txt", "a.txt v2\n");
        git(&root, &["add", "a.txt"]);
        touch(&root, &["src/b.txt"]);
        write(&root, "new.txt", "new\n");

        same_answer(&root, None, "split index");
    })
}

#[test]
fn private_status_index_ac_3_a_changed_set_of_shared_files_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = split_repo("ac3-shared-set");
        write(&root, "a.txt", "a.txt v2\n");
        same_answer(&root, None, "a warmed split copy");
        let extra = root
            .join(".git")
            .join(format!("sharedindex.{}", "0".repeat(40)));
        fs::write(&extra, b"unreferenced").unwrap();
        same_answer(&root, None, "an extra shared file");

        fs::remove_file(&extra).unwrap();
        git(&root, &["update-index", "--split-index"]);
        same_answer(&root, None, "the shared index written again");
    })
}

#[test]
fn private_status_index_ac_3_a_rewritten_index_and_a_moved_head_answer_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo("ac3-moves");
        let first = git(&root, &["rev-parse", "HEAD"]);
        same_answer(&root, None, "before the rewrite");
        write(&root, "a.txt", "a.txt v2\n");
        git(&root, &["add", "a.txt"]);
        same_answer(&root, None, "real index rewritten after a copy exists");
        git(&root, &["commit", "-q", "-m", "second"]);
        same_answer(&root, None, "after the commit");
        git(&root, &["update-ref", "refs/heads/main", &first]);
        same_answer(&root, None, "HEAD moved after a copy exists");
    })
}

#[test]
fn private_status_index_ac_3_a_tree_past_the_cap_is_over_budget_on_both_reads() {
    crate::test_process::run_test(None, || {
        let root = repo("ac3-cap");
        for i in 0..=STATUS_ENTRY_CAP {
            write(&root, &format!("many/f{i}.txt"), "x\n");
        }
        let cap = Some(STATUS_ENTRY_CAP);
        assert_eq!(
            shared_status_paths(&root, &all(), cap),
            Err(StatusError::BudgetExceeded)
        );
        same_answer(&root, cap, "past the cap");
    })
}

#[test]
fn private_status_index_ac_3_a_linked_worktree_keeps_its_own_copy() {
    crate::test_process::run_test(None, || {
        let root = repo("ac3-linked");
        let linked = crate::test_process::fresh_dir("linked");
        git(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                linked.to_str().unwrap(),
            ],
        );
        write(&linked, "a.txt", "linked edit\n");
        touch(&root, &FILES);

        same_answer(&root, None, "main worktree");
        same_answer(&linked, None, "linked worktree");

        assert_eq!(copies(&root).len(), 2, "one copy for each worktree");
    })
}

#[test]
fn private_status_index_ac_3_a_sparse_checkout_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo("ac3-sparse");
        git(&root, &["sparse-checkout", "set", "src"]);
        touch(&root, &["src/b.txt"]);
        write(&root, "src/c.txt", "c edit\n");

        same_answer(&root, None, "sparse checkout");
    })
}

#[test]
fn private_status_index_ac_3_an_fsmonitor_hook_answers_as_the_shared_read() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::PermissionsExt;

        let root = repo("ac3-fsmonitor");
        let hook = root.join(".git/every-path-changed");
        fs::write(&hook, "#!/bin/sh\nprintf 'token\\0/\\0'\n").unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        git(&root, &["config", "core.fsmonitor", hook.to_str().unwrap()]);
        touch(&root, &FILES);
        write(&root, "a.txt", "a.txt v2\n");

        same_answer(&root, None, "fsmonitor hook");
    })
}

#[test]
fn private_status_index_ac_4_each_rewrite_of_the_real_index_names_a_new_copy() {
    crate::test_process::run_test(None, || {
        let root = repo("ac4-rewrite");
        touch(&root, &FILES);
        let mut seen = BTreeSet::new();
        let rewrites: [&[&str]; 4] = [
            &["status"],
            &["add", "a.txt"],
            &["commit", "-q", "--allow-empty", "-m", "next"],
            &["update-index", "-q", "--refresh"],
        ];
        for (n, rewrite) in rewrites.iter().enumerate() {
            if n > 0 {
                write(&root, "a.txt", &format!("a.txt v{}\n", n + 1));
                touch_ago(&root, &["src/b.txt"], 100 + 10 * n as u64);
                git(&root, rewrite);
            }
            assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));
            let copy = the_copy(&root);
            assert_eq!(copy, copy_name(&root), "named by the current real index");
            assert!(seen.insert(copy), "a rewrite names a new copy: round {n}");
            assert_eq!(leftovers(&root), Vec::<String>::new());
        }
    })
}

#[test]
fn private_status_index_ac_4_a_change_of_shared_files_leaves_one_copy() {
    crate::test_process::run_test(None, || {
        let root = split_repo("ac4-shared-set");
        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));
        let warmed = the_copy(&root);
        let extra = root
            .join(".git")
            .join(format!("sharedindex.{}", "f".repeat(40)));
        fs::write(extra, b"unreferenced").unwrap();

        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));

        assert_ne!(
            copy_name(&root),
            warmed,
            "a new shared file names a new copy"
        );
        assert_eq!(copies(&root), vec![copy_name(&root)]);
        assert_eq!(leftovers(&root), Vec::<String>::new());
    })
}

#[test]
fn private_status_index_ac_4_a_killed_run_leaves_nothing_after_the_next_read() {
    crate::test_process::run_test(None, || {
        let root = repo("ac4-killed");
        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));
        let copy = the_copy(&root);
        let worktree = key(owner_of(&root).unwrap().as_bytes());
        let earlier = format!("{worktree}.0123456789abcdef");
        fs::write(
            status_dir(&root).join(format!(".{earlier}.index.tmp.99999.7")),
            b"x",
        )
        .unwrap();
        fs::write(
            status_dir(&root).join(format!("{earlier}.index.lock")),
            b"x",
        )
        .unwrap();
        fs::write(status_dir(&root).join(format!("{earlier}.index")), b"x").unwrap();
        fs::write(
            status_dir(&root).join(format!("{worktree}.snapshot.99999.7")),
            b"x",
        )
        .unwrap();
        fs::write(
            status_dir(&root).join(format!("{worktree}.snapshot.99999.7.lock")),
            b"x",
        )
        .unwrap();
        fs::write(status_dir(&root).join("unrelated"), b"x").unwrap();

        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));

        assert_eq!(copies(&root), vec![copy]);
        assert_eq!(leftovers(&root), vec!["unrelated".to_string()]);
    })
}

#[test]
fn private_status_index_ac_5_a_git_variable_in_the_environment_falls_back() {
    crate::test_process::run_test(None, || {
        let root = repo("ac5-env");
        for name in [
            "GIT_INDEX_FILE",
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_COMMON_DIR",
        ] {
            let env = |asked: &str| (asked == name).then(|| OsString::from("x"));
            let outcome = read(&root, &all(), None, &env);
            assert!(!status_dir(&root).exists(), "nothing is created");
            falls_back(&root, outcome, Cause::Environment);
            fs::remove_dir_all(status_dir(&root)).unwrap();
        }
    })
}

#[test]
fn private_status_index_ac_5_a_root_without_its_own_git_entry_falls_back() {
    crate::test_process::run_test(None, || {
        let root = repo("ac5-subdir");
        let sub = root.join("src");
        let outcome = read(&sub, &all(), None, &process_env_without_index_overrides);
        assert_eq!(outcome, Outcome::Fallback(Cause::NoGitDir));
        assert_eq!(
            git_status_paths(&sub, &all(), None),
            shared_status_paths(&sub, &all(), None)
        );
    })
}

#[test]
fn private_status_index_ac_5_a_missing_real_index_falls_back() {
    crate::test_process::run_test(None, || {
        let root = scratch("ac5-noindex");
        git(&root, &["init", "-q", "."]);
        fs::create_dir(root.join(".git").join(layout::SCOUT_DIR)).unwrap();
        write(&root, "a.txt", "a\n");
        let outcome = private(&root, None);
        falls_back(&root, outcome, Cause::RealIndex);
        assert_eq!(git_status_paths(&root, &all(), None), Ok(utf8(&["a.txt"])));
    })
}

#[test]
fn private_status_index_ac_5_a_missing_artifact_directory_falls_back_and_creates_nothing() {
    crate::test_process::run_test(None, || {
        let root = repo("ac5-noscout");
        fs::remove_dir(root.join(".git").join(layout::SCOUT_DIR)).unwrap();
        let outcome = private(&root, None);
        falls_back(&root, outcome, Cause::NoArtifactDir);
        assert!(!root.join(".git").join(layout::SCOUT_DIR).exists());
    })
}

#[test]
fn private_status_index_ac_5_a_status_dir_that_cannot_be_made_falls_back() {
    crate::test_process::run_test(None, || {
        let root = repo("ac5-forced-dir");
        force(Some(Step::StatusDir));
        let outcome = private(&root, None);
        force(None);
        falls_back(&root, outcome, Cause::StatusDir);
    })
}

#[test]
fn private_status_index_ac_5_a_read_only_artifact_directory_falls_back() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::PermissionsExt;

        let root = repo("ac5-readonly");
        let scout = root.join(".git").join(layout::SCOUT_DIR);
        fs::set_permissions(&scout, fs::Permissions::from_mode(0o555)).unwrap();
        let probe = scout.join("probe");
        if fs::write(&probe, b"x").is_ok() {
            let _ = fs::remove_file(&probe);
            fs::set_permissions(&scout, fs::Permissions::from_mode(0o755)).unwrap();
            eprintln!("skipped: this user writes into a read-only directory");
            return;
        }
        let outcome = private(&root, None);
        fs::set_permissions(&scout, fs::Permissions::from_mode(0o755)).unwrap();
        falls_back(&root, outcome, Cause::StatusDir);
    })
}

#[test]
fn private_status_index_ac_5_a_snapshot_that_cannot_be_written_falls_back() {
    crate::test_process::run_test(None, || {
        let root = repo("ac5-forced-copy");
        force(Some(Step::Copy));
        let outcome = private(&root, None);
        force(None);
        assert_eq!(copies(&root), Vec::<PathBuf>::new());
        assert_eq!(leftovers(&root), Vec::<String>::new());
        falls_back(&root, outcome, Cause::Copy);
    })
}

#[test]
fn private_status_index_ac_5_a_snapshot_that_cannot_be_published_keeps_the_previous_copy() {
    crate::test_process::run_test(None, || {
        let root = repo("ac5-forced-publish");
        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));
        let copy = the_copy(&root);
        let before = fs::read(&copy).unwrap();
        force(Some(Step::Publish));
        let outcome = private(&root, None);
        force(None);

        assert!(matches!(outcome, Outcome::Private(Ok(_))));
        assert_eq!(the_copy(&root), copy);
        assert_eq!(fs::read(&copy).unwrap(), before);
        assert_eq!(leftovers(&root), Vec::<String>::new());
    })
}

#[test]
fn private_status_index_ac_5_a_corrupt_copy_falls_back_and_is_removed() {
    crate::test_process::run_test(None, || {
        let root = repo("ac5-corrupt");
        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));
        let bytes = fs::read(copy_name(&root)).unwrap();
        let (record, _) = super::pair::decode(&bytes).unwrap();
        fs::write(
            copy_name(&root),
            super::pair::encode(record, b"not an index"),
        )
        .unwrap();

        let outcome = private(&root, None);

        assert!(!copy_name(&root).exists(), "the corrupt copy is removed");
        falls_back(&root, outcome, Cause::GitRun);
    })
}

#[test]
fn private_status_index_ac_5_a_split_index_without_its_shared_index_falls_back() {
    crate::test_process::run_test(None, || {
        let root = repo("ac5-shared");
        git(&root, &["update-index", "--split-index"]);
        for shared in shared_indexes(&root) {
            fs::remove_file(shared).unwrap();
        }
        let outcome = private(&root, None);
        falls_back(&root, outcome, Cause::GitRun);
    })
}

#[test]
fn private_status_index_ac_5_a_warmed_split_copy_falls_back_after_its_shared_index_is_removed() {
    crate::test_process::run_test(None, || {
        let root = split_repo("ac5-warmed");
        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));
        for shared in shared_indexes(&root) {
            fs::remove_file(shared).unwrap();
        }

        let outcome = private(&root, None);

        assert_eq!(copies(&root), Vec::<PathBuf>::new(), "no copy remains");
        falls_back(&root, outcome, Cause::GitRun);
        assert_eq!(
            shared_status_paths(&root, &all(), None),
            Err(StatusError::GitUnavailable)
        );
    })
}

#[test]
fn private_status_index_ac_5_a_git_dir_that_cannot_be_listed_falls_back() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::PermissionsExt;

        let root = split_repo("ac5-unlisted");
        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));
        let git_dir = root.join(".git");
        fs::set_permissions(&git_dir, fs::Permissions::from_mode(0o311)).unwrap();
        let outcome = private(&root, None);
        let listed = fs::read_dir(&git_dir).is_ok();
        fs::set_permissions(&git_dir, fs::Permissions::from_mode(0o755)).unwrap();
        if listed {
            eprintln!("skipped: this user lists a directory without read permission");
            return;
        }
        assert_eq!(copies(&root), Vec::<PathBuf>::new(), "no copy remains");
        falls_back(&root, outcome, Cause::RealIndex);
    })
}

#[test]
fn git_settings_ac_1_a_refused_status_takes_no_other_read() {
    crate::test_process::run_test(None, || {
        let root = repo("settings-refused");
        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));
        let kept = copies(&root);
        git(&root, &["config", "filter.a=b.clean", "run"]);
        assert_eq!(private(&root, None), Outcome::Fallback(Cause::Refused));
        // The refusal holds for the whole run, also when its reason is gone.
        git(&root, &["config", "--unset", "filter.a=b.clean"]);
        assert_eq!(
            git_status_paths(&root, &all(), None),
            Err(StatusError::GitUnavailable)
        );
        assert_eq!(copies(&root), kept, "a refusal says nothing about the copy");
        assert_eq!(leftovers(&root), Vec::<String>::new());
    })
}

#[test]
fn git_settings_ac_1_a_hook_setting_takes_the_read_without_an_index_write() {
    crate::test_process::run_test(None, || {
        let root = repo("settings-hook");
        let real = real_index_state(&root);
        for key in ["hook.a=b.command", "hook.jobs"] {
            git(&root, &["config", key, "2"]);
            let outcome = private(&root, None);
            falls_back(&root, outcome, Cause::HookSettings);
            assert_eq!(git_status_paths(&root, &all(), None), Ok(utf8(&[])));
            assert_eq!(copies(&root), Vec::<PathBuf>::new(), "a copy was made");
            git(&root, &["config", "--unset", key]);
        }
        assert_eq!(real_index_state(&root), real, "the real index changed");
        assert!(matches!(private(&root, None), Outcome::Private(Ok(_))));
    })
}

#[test]
fn private_status_index_ac_5_malformed_entries_fall_back() {
    crate::test_process::run_test(None, || {
        let root = repo("ac5-dir-copy");
        fs::create_dir_all(copy_name(&root)).unwrap();
        let outcome = private(&root, None);
        falls_back(&root, outcome, Cause::NotRegular);

        let root = repo("ac5-dir-readers");
        let worktree = key(owner_of(&root).unwrap().as_bytes());
        fs::create_dir_all(status_dir(&root).join(format!("{worktree}.readers"))).unwrap();
        let outcome = private(&root, None);
        falls_back(&root, outcome, Cause::ReaderLock);

        let root = repo("ac5-link-readers");
        let worktree = key(owner_of(&root).unwrap().as_bytes());
        let target = scratch("ac5-readers-target").join("planted");
        fs::create_dir(status_dir(&root)).unwrap();
        std::os::unix::fs::symlink(
            &target,
            status_dir(&root).join(format!("{worktree}.readers")),
        )
        .unwrap();
        let outcome = private(&root, None);
        assert!(!target.exists(), "a create never follows the planted link");
        falls_back(&root, outcome, Cause::ReaderLock);

        let root = repo("ac5-link-dir");
        let elsewhere = scratch("ac5-link-target");
        std::os::unix::fs::symlink(&elsewhere, status_dir(&root)).unwrap();
        let outcome = private(&root, None);
        falls_back(&root, outcome, Cause::StatusDir);
        assert_eq!(entries(&elsewhere), BTreeSet::new());
    })
}

#[test]
fn private_status_index_ac_5_a_symlink_to_the_real_index_never_reaches_git() {
    crate::test_process::run_test(None, || {
        let root = repo("ac5-link-copy");
        touch(&root, &FILES);
        fs::create_dir(status_dir(&root)).unwrap();
        let real_index = root.join(".git/index");
        std::os::unix::fs::symlink(&real_index, copy_name(&root)).unwrap();
        let before = real_index_state(&root);

        let outcome = private(&root, None);

        assert_eq!(real_index_state(&root), before);
        assert!(fs::symlink_metadata(copy_name(&root)).is_err());
        falls_back(&root, outcome, Cause::NotRegular);
        assert_eq!(real_index_state(&root), before);
    })
}

#[test]
fn private_status_index_names_only_its_own_forms() {
    crate::test_process::run_test(None, || {
        let w = "00112233445566ff";
        let i = "0123456789abcdef";
        let named = [
            (format!("{w}.{i}.pair"), Some(Entry::Pair(i))),
            (format!("{w}.{i}.kept"), Some(Entry::EarlierCopy)),
            (format!("{w}.publish.12.3"), Some(Entry::Publish)),
            (format!("{w}.snapshot.12.3"), Some(Entry::Snapshot)),
            (format!("{w}.snapshot.12.3.lock"), Some(Entry::SnapshotLock)),
            (format!("{w}.{i}.index"), Some(Entry::EarlierCopy)),
            (format!("{w}.{i}.index.lock"), Some(Entry::EarlierLock)),
            (format!(".{w}.{i}.index.tmp.12.3"), Some(Entry::EarlierTemp)),
            (format!("{w}.readers"), None),
            (format!("ffffffffffffffff.{i}.kept"), None),
            (format!("{w}.{i}.kept.bak"), None),
            (format!("{w}.0123456789ABCDEF.kept"), None),
            (format!("{w}.{i}x.kept"), None),
            (format!("{w}.snapshot.12"), None),
            (format!("{w}.snapshot.x.3"), None),
            (format!(".{w}.{i}.kept.tmp.12.3"), None),
            (format!(".{w}.{i}.index.tmp.12."), None),
            (format!(".{w}.{i}.index.tmp.x.3"), None),
            ("unrelated".to_string(), None),
        ];
        for (name, expected) in named {
            assert_eq!(classify(&name, w), expected, "{name}");
        }
    })
}
