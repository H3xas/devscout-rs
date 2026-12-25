//! A removed worktree's status files are removed by the next read, without a
//! change to any answer.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use super::fixtures::*;
use super::liveness::{reset_scans, scans};
use super::names::key_of;
use super::test_support::{arm, Point};
use super::{Cause, Outcome};
use crate::freshness::status::shared_status_paths;

fn private_now(root: &Path) -> Outcome {
    private(root, None)
}

fn shared(root: &Path) -> Outcome {
    Outcome::Private(shared_status_paths(root, &all(), None))
}

/// The administrative folder of one linked worktree.
fn admin_of(linked: &Path) -> PathBuf {
    crate::repo::git_dir_for(linked).expect("a linked worktree has a Git directory")
}

#[test]
fn removed_worktree_cleanup_ac_1_git_worktree_remove_leaves_no_file_of_its_key() {
    crate::test_process::run_test(None, || {
        let root = repo("gone-remove");
        let linked = linked(&root, "gone");
        assert!(matches!(private_now(&linked), Outcome::Private(Ok(_))));
        let dead = worktree_key(&linked);
        let dir = status_dir(&root);
        let planted = plant(&dir, &dead);

        git(&root, &["worktree", "remove", linked.to_str().unwrap()]);
        assert!(!linked.exists(), "the worktree folder is gone");

        assert_eq!(private_now(&root), shared(&root));
        assert_eq!(names_of(&dir, &dead), Vec::<String>::new());
        for name in planted {
            assert!(!dir.join(&name).exists(), "{name} is removed");
        }
    })
}

#[test]
fn removed_worktree_cleanup_ac_2_a_folder_deleted_by_hand_loses_its_files() {
    crate::test_process::run_test(None, || {
        let root = repo("gone-hand");
        let linked = linked(&root, "hand");
        assert!(matches!(private_now(&linked), Outcome::Private(Ok(_))));
        let dead = worktree_key(&linked);
        let dir = status_dir(&root);
        plant(&dir, &dead);

        fs::remove_dir_all(&linked).unwrap();

        assert_eq!(private_now(&root), shared(&root));
        assert_eq!(names_of(&dir, &dead), Vec::<String>::new());
    })
}

#[test]
fn removed_worktree_cleanup_ac_2_a_locked_worktree_keeps_its_files() {
    crate::test_process::run_test(None, || {
        let root = repo("gone-locked");
        let linked = linked(&root, "locked");
        assert!(matches!(private_now(&linked), Outcome::Private(Ok(_))));
        let kept = worktree_key(&linked);
        let dir = status_dir(&root);
        let planted = plant(&dir, &kept);

        fs::write(admin_of(&linked).join("locked"), b"held\n").unwrap();
        fs::remove_dir_all(&linked).unwrap();

        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));
        for name in planted {
            assert!(dir.join(&name).exists(), "{name} stays");
        }
    })
}

#[test]
fn removed_worktree_cleanup_ac_2_a_relative_gitdir_keeps_its_files() {
    crate::test_process::run_test(None, || {
        let root = repo("gone-relative");
        let linked = linked(&root, "relative");
        assert!(matches!(private_now(&linked), Outcome::Private(Ok(_))));
        let kept = worktree_key(&linked);
        let dir = status_dir(&root);
        let planted = plant(&dir, &kept);

        fs::write(admin_of(&linked).join("gitdir"), b"..\n").unwrap();

        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));
        for name in planted {
            assert!(dir.join(&name).exists(), "{name} stays");
        }
    })
}

#[test]
fn removed_worktree_cleanup_ac_3_three_live_worktrees_keep_their_files() {
    crate::test_process::run_test(None, || {
        let root = repo("live-three");
        let first = linked(&root, "one");
        let second = linked(&root, "two");
        let roots = [root.clone(), first, second];
        let dir = status_dir(&root);
        let keys: Vec<String> = roots.iter().map(|root| worktree_key(root)).collect();

        for _ in 0..3 {
            for (root, key) in roots.iter().zip(&keys) {
                assert_eq!(private_now(root), shared(root));
                let names = names_of(&dir, key);
                assert!(
                    names.contains(&format!("{key}.readers")),
                    "{key} keeps its reader lock: {names:?}"
                );
                assert!(
                    names.iter().any(|name| name.ends_with(".pair")),
                    "{key} keeps its pair: {names:?}"
                );
            }
        }
    })
}

#[test]
fn removed_worktree_cleanup_ac_3_a_listing_of_its_own_key_reads_no_live_set() {
    crate::test_process::run_test(None, || {
        let root = repo("live-counter");
        let dir = status_dir(&root);

        reset_scans();
        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));
        assert_eq!(scans(), 0, "a listing of one key reads no live set");

        let dead = "00112233445566ff";
        plant(&dir, dead);
        reset_scans();
        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));
        assert!(scans() > 0, "a second key reads the live set");
        assert_eq!(names_of(&dir, dead), Vec::<String>::new());
    })
}

#[test]
fn removed_worktree_cleanup_ac_4_a_held_lock_on_a_dead_key_keeps_its_files() {
    crate::test_process::run_test(None, || {
        let root = repo("dead-held");
        let dir = status_dir(&root);
        let dead = "fedcba9876543210";
        let planted = plant(&dir, dead);

        let held = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(dir.join(format!("{dead}.readers")))
            .unwrap();
        held.lock_shared().unwrap();

        assert_eq!(private_now(&root), shared(&root));
        for name in &planted {
            assert!(dir.join(name).exists(), "{name} stays under a held lock");
        }

        held.unlock().unwrap();
        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));
        assert_eq!(names_of(&dir, dead), Vec::<String>::new());
    })
}

#[test]
fn removed_worktree_cleanup_ac_5_a_worktree_that_comes_back_keeps_its_files() {
    crate::test_process::run_test(None, || {
        let root = repo("back-again");
        let linked = linked(&root, "back");
        assert!(matches!(private_now(&linked), Outcome::Private(Ok(_))));
        let kept = worktree_key(&linked);
        let dir = status_dir(&root);
        let planted = plant(&dir, &kept);
        let admin = admin_of(&linked);
        let id = admin.file_name().unwrap().to_owned();

        git(&root, &["worktree", "remove", linked.to_str().unwrap()]);
        assert!(!admin.exists(), "the administrative folder is gone");

        let add_root = root.clone();
        let add_path = linked.clone();
        arm(Point::AfterLiveScan, move || {
            git(
                &add_root,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "--detach",
                    add_path.to_str().unwrap(),
                ],
            );
        });

        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));

        let back = admin_of(&linked);
        assert_eq!(
            back.file_name().unwrap(),
            id.as_os_str(),
            "the same id is back"
        );
        for name in &planted {
            assert!(dir.join(name).exists(), "{name} stays");
        }
        assert_eq!(private_now(&linked), shared(&linked));
    })
}

#[test]
fn removed_worktree_cleanup_ac_6_an_unlinked_reader_lock_takes_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo("lock-unlinked");
        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));
        let dir = status_dir(&root);
        let name = format!("{}.readers", worktree_key(&root));
        let before: BTreeSet<String> = entries(&dir).into_iter().filter(|n| *n != name).collect();

        let readers = dir.join(&name);
        arm(Point::BeforeReaderLock, move || {
            let _ = fs::remove_file(&readers);
        });

        assert_eq!(private_now(&root), Outcome::Fallback(Cause::ReaderLock));
        let after: BTreeSet<String> = entries(&dir).into_iter().filter(|n| *n != name).collect();
        assert_eq!(after, before, "a failed check removes nothing");
    })
}

#[test]
fn removed_worktree_cleanup_ac_6_a_replaced_reader_lock_takes_the_shared_read() {
    crate::test_process::run_test(None, || {
        let root = repo("lock-replaced");
        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));
        let dir = status_dir(&root);
        let name = format!("{}.readers", worktree_key(&root));
        let before: BTreeSet<String> = entries(&dir).into_iter().filter(|n| *n != name).collect();

        let readers = dir.join(&name);
        arm(Point::BeforeReaderLock, move || {
            let _ = fs::remove_file(&readers);
            fs::write(&readers, b"new lock\n").unwrap();
        });

        assert_eq!(private_now(&root), Outcome::Fallback(Cause::ReaderLock));
        let after: BTreeSet<String> = entries(&dir).into_iter().filter(|n| *n != name).collect();
        assert_eq!(after, before, "a failed check removes nothing");
    })
}

#[test]
fn removed_worktree_cleanup_ac_6_a_cleanup_with_a_replaced_lock_removes_nothing() {
    crate::test_process::run_test(None, || {
        let root = repo("lock-cleanup");
        let dir = status_dir(&root);
        let key = worktree_key(&root);
        let own = plant(&dir, &key);
        let dead = "00112233445566ff";
        let other = plant(&dir, dead);

        let readers = dir.join(format!("{key}.readers"));
        arm(Point::BeforeCleanupLock, move || {
            let _ = fs::remove_file(&readers);
            fs::write(&readers, b"replaced\n").unwrap();
        });

        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));
        for name in own.iter().chain(&other) {
            assert!(dir.join(name).exists(), "{name} stays");
        }
    })
}

#[test]
fn removed_worktree_cleanup_ac_7_an_unlistable_worktrees_folder_removes_nothing() {
    crate::test_process::run_test(None, || {
        if std::env::var("USER").as_deref() == Ok("root") {
            return;
        }
        let root = repo("wall-unlistable");
        let gone = linked(&root, "gone");
        let stay = linked(&root, "stay");
        assert!(matches!(private_now(&gone), Outcome::Private(Ok(_))));
        let dead = worktree_key(&gone);
        let dir = status_dir(&root);
        let planted = plant(&dir, &dead);
        git(&root, &["worktree", "remove", gone.to_str().unwrap()]);

        let worktrees = common(&root).join("worktrees");
        assert!(stay.exists(), "the live linked worktree keeps the folder");
        fs::set_permissions(&worktrees, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(
            fs::read_dir(&worktrees).is_err(),
            "this user lists a directory without read permission"
        );
        let outcome = private_now(&root);
        fs::set_permissions(&worktrees, fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(outcome, shared(&root));
        for name in planted {
            assert!(dir.join(&name).exists(), "{name} stays");
        }
    })
}

#[test]
fn removed_worktree_cleanup_ac_7_an_untestable_gitdir_path_removes_nothing() {
    crate::test_process::run_test(None, || {
        if std::env::var("USER").as_deref() == Ok("root") {
            return;
        }
        let root = repo("wall-gitdir");
        let gone = linked(&root, "gone");
        let blocked = linked(&root, "blocked");
        assert!(matches!(private_now(&gone), Outcome::Private(Ok(_))));
        assert!(matches!(private_now(&blocked), Outcome::Private(Ok(_))));
        let dead = worktree_key(&gone);
        let dir = status_dir(&root);
        let planted = plant(&dir, &dead);
        git(&root, &["worktree", "remove", gone.to_str().unwrap()]);

        let wall = scratch("wall-folder");
        let target = wall.join("inside");
        fs::write(
            admin_of(&blocked).join("gitdir"),
            target.to_string_lossy().as_bytes(),
        )
        .unwrap();
        fs::set_permissions(&wall, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(
            fs::symlink_metadata(&target).is_err(),
            "this user tests a path under an unreadable folder"
        );
        let outcome = private_now(&root);
        fs::set_permissions(&wall, fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(outcome, shared(&root));
        for name in planted {
            assert!(dir.join(&name).exists(), "{name} stays");
        }
    })
}

#[test]
fn removed_worktree_cleanup_ac_7_a_missing_worktrees_folder_means_no_linked_worktree() {
    crate::test_process::run_test(None, || {
        let root = repo("wall-missing");
        let linked = linked(&root, "only");
        assert!(matches!(private_now(&linked), Outcome::Private(Ok(_))));
        let dead = worktree_key(&linked);
        let dir = status_dir(&root);
        plant(&dir, &dead);
        git(&root, &["worktree", "remove", linked.to_str().unwrap()]);

        let worktrees = common(&root).join("worktrees");
        if worktrees.exists() {
            assert_eq!(entries(&worktrees), BTreeSet::new(), "no entry is left");
            fs::remove_dir(&worktrees).unwrap();
        }
        assert!(
            fs::symlink_metadata(&worktrees).is_err(),
            "no worktrees folder"
        );

        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));
        assert_eq!(names_of(&dir, &dead), Vec::<String>::new());
    })
}

#[test]
fn removed_worktree_cleanup_ac_7_a_name_of_no_key_stays() {
    crate::test_process::run_test(None, || {
        let root = repo("wall-no-key");
        let dir = status_dir(&root);
        let dead = "00112233445566ff";
        for name in plant(&dir, dead) {
            assert_eq!(key_of(&name), Some(dead), "{name}");
        }
        let strangers = ["unrelated", "00112233445566ff.junk"];
        for name in strangers {
            assert_eq!(key_of(name), None, "{name}");
            fs::write(dir.join(name), b"keep\n").unwrap();
        }

        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));
        assert_eq!(names_of(&dir, dead), Vec::<String>::new());
        for name in strangers {
            assert!(dir.join(name).exists(), "{name} stays");
        }
    })
}

const CHILD_VAR: &str = "SCOUT_REMOVED_WORKTREE_CHILD";
const ROUNDS_VAR: &str = "SCOUT_REMOVED_WORKTREE_ROUNDS";
const CHILD_TEST: &str =
    "freshness::status_index::removed_worktree_tests::removed_worktree_cleanup_ac_8_child_read";
const CHILD_MARK: &str = "AC8 ";

#[test]
fn removed_worktree_cleanup_ac_8_child_read() {
    crate::test_process::run_test(None, || {
        let Some(root) = std::env::var_os(CHILD_VAR) else {
            return;
        };
        let root = PathBuf::from(root);
        let rounds: usize = std::env::var(ROUNDS_VAR)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(40);
        let mut last = String::new();
        for _ in 0..rounds {
            let expected =
                shared_status_paths(&root, &all(), None).expect("the shared read answers");
            match private_now(&root) {
                Outcome::Private(Ok(paths)) => assert_eq!(paths, expected, "private read agrees"),
                other => panic!("private read in {}: {other:?}", root.display()),
            }
            last = expected
                .utf8
                .iter()
                .chain(&expected.lossy)
                .cloned()
                .collect::<Vec<_>>()
                .join(",");
        }
        println!("{CHILD_MARK}{last}");
    })
}

#[test]
fn removed_worktree_cleanup_ac_8_parallel_reads_while_a_worktree_comes_and_goes() {
    crate::test_process::run_test(None, || {
        let root = repo("race-parallel");
        let one = linked(&root, "one");
        let two = linked(&root, "two");
        let turning = linked(&root, "turning");
        let dir = status_dir(&root);
        let readers = [root.clone(), one, two];

        let mut expected = Vec::new();
        for (n, worktree) in readers.iter().enumerate() {
            write(worktree, &format!("child-{n}.txt"), "untracked\n");
            expected.push(format!("child-{n}.txt"));
            assert!(matches!(private_now(worktree), Outcome::Private(Ok(_))));
        }
        assert!(matches!(private_now(&turning), Outcome::Private(Ok(_))));

        let mut children = Vec::new();
        for (worktree, want) in readers.iter().zip(&expected) {
            let home = scratch("race-home");
            let mut command = crate::test_process::clean_command(std::env::current_exe().unwrap());
            command
                .args([CHILD_TEST, "--exact", "--nocapture", "--test-threads=1"])
                .env("HOME", &home)
                .env("TMPDIR", &home)
                .env("SCOUT_REGISTRY", home.join("registry.json"))
                .env("SCOUT_CONTENT_DB", home.join("content.db"))
                .env(CHILD_VAR, worktree)
                .env(ROUNDS_VAR, "40")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let child = command.spawn().expect("start the child test executable");
            children.push((child, want.clone()));
        }

        for _ in 0..6 {
            git(&root, &["worktree", "remove", turning.to_str().unwrap()]);
            git(
                &root,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "--detach",
                    turning.to_str().unwrap(),
                ],
            );
        }

        for (child, want) in children {
            let out = child.wait_with_output().expect("the child test answers");
            assert!(out.status.success(), "child for {want}: {out:?}");
            let printed = String::from_utf8_lossy(&out.stdout);
            let sets: Vec<&str> = printed
                .lines()
                .filter_map(|line| line.split_once(CHILD_MARK).map(|(_, rest)| rest))
                .collect();
            assert_eq!(
                sets,
                vec![want.as_str()],
                "child prints {want}: {printed}{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }

        git(&root, &["worktree", "remove", turning.to_str().unwrap()]);
        assert!(matches!(private_now(&root), Outcome::Private(Ok(_))));

        let live: BTreeSet<String> = readers.iter().map(|root| worktree_key(root)).collect();
        assert_eq!(keys_in(&dir), live, "only the live keys keep files");
    })
}
