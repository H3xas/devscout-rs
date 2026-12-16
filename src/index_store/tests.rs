use super::*;
use crate::repo::git_path;
use crate::test_process::{fresh_dir, git_command, run_test, TestPath};

fn git(root: &Path, args: &[&str]) {
    let out = git_command()
        .current_dir(git_path(root).as_ref())
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn repository() -> TestPath {
    let root = fresh_dir("scout-local-index");
    git(&root, &["init", "-q"]);
    git(&root, &["commit", "-q", "--allow-empty", "-m", "fixture"]);
    root
}

fn linked(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    git(
        root,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            git_path(&path).to_str().unwrap(),
        ],
    );
    path
}

#[test]
fn worktree_index_ac_1_main_linked_nested_and_unicode_paths() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        assert_eq!(
            main.directory,
            fs::canonicalize(root.join(".git"))
                .unwrap()
                .join("scout/index")
        );
        for name in ["sibling", "café space", "worktrees/nested"] {
            let path = linked(&root, name);
            let canonical = fs::canonicalize(&path).unwrap();
            let head = crate::manifest::git_head(&path).expect("linked HEAD");
            assert_eq!(crate::manifest::git_head(&canonical), Some(head));
            let store = IndexStore::resolve(&path).unwrap();
            assert_eq!(store.common, main.common);
            assert_ne!(store.directory, main.directory);
            assert_eq!(
                store.directory,
                store.admin.as_ref().unwrap().join("scout/index")
            );
            assert_eq!(IndexStore::resolve(&path.join(".")).unwrap(), store);
            assert_eq!(
                crate::repo::git_common_dir(&canonical),
                crate::repo::git_common_dir(&fs::canonicalize(&root).unwrap())
            );
            let owner = crate::freshness::record::owner_of(&canonical).unwrap();
            assert_eq!(Path::new(&owner), crate::repo::git_dir_for(&path).unwrap());
            #[cfg(windows)]
            assert!(!owner.contains('\\'), "{owner}");
        }
    });
}

#[cfg(windows)]
#[test]
fn worktree_index_ac_1_windows_git_paths_use_slashes_and_keep_unc() {
    for path in [r"\\?\D:\worktrees\café space", r"D:\worktrees\café space"] {
        assert_eq!(
            git_path(Path::new(path)).to_str(),
            Some("D:/worktrees/café space")
        );
    }
    for path in [r"\\server\share\repo", r"\\?\UNC\server\share\repo"] {
        assert_eq!(git_path(Path::new(path)).to_str(), Some(path));
    }
}

#[test]
fn worktree_index_ac_6_malformed_metadata_refuses_without_fallback() {
    run_test(None, || {
        let root = fresh_dir("scout-bad-metadata");
        for text in [
            "",
            "gitdir: ",
            "unrelated",
            "gitdir: missing",
            "gitdir: a\ngitdir: b",
            "gitdir: a\0b",
        ] {
            fs::write(root.join(".git"), text).unwrap();
            assert_eq!(
                IndexStore::resolve(&root).unwrap_err().to_string(),
                "unreadable worktree metadata"
            );
            assert!(!root.join(".scout").exists());
        }
        fs::remove_file(root.join(".git")).unwrap();
        assert_eq!(
            IndexStore::resolve(&root).unwrap().directory,
            fs::canonicalize(&root).unwrap().join(".scout")
        );
    });
}

#[test]
fn worktree_index_ac_6_metadata_declaration_is_limited_to_64_kib() {
    let text = "a".repeat(64 * 1024);
    assert_eq!(metadata::read_declaration(text.as_bytes()).unwrap(), text);
    let oversized = format!("{text}\n");
    assert_eq!(
        metadata::read_declaration(oversized.as_bytes())
            .unwrap_err()
            .to_string(),
        "unreadable worktree metadata"
    );
}

#[test]
fn worktree_index_ac_5_manual_removal_reclaims_only_index_namespace() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        main.create().unwrap();
        fs::write(main.path("live"), b"unchanged").unwrap();
        for name in ["sibling", "worktrees/nested"] {
            let path = linked(&root, name);
            let store = IndexStore::resolve(&path).unwrap();
            store.create().unwrap();
            fs::write(store.path("graph.json"), b"orphan").unwrap();
            let admin = store.admin.as_ref().unwrap();
            fs::write(admin.join("scout/other"), b"keep").unwrap();
            fs::remove_dir_all(&path).unwrap();
            cleanup::sweep(&main);
            assert!(!store.directory.exists());
            assert_eq!(fs::read(admin.join("scout/other")).unwrap(), b"keep");
            assert!(admin.join("gitdir").is_file());
        }
        assert_eq!(fs::read(main.path("live")).unwrap(), b"unchanged");
    });
}

#[test]
fn worktree_index_ac_6_locked_and_malformed_candidates_are_retained() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        for (name, metadata) in [("locked", "locked"), ("malformed", "gitdir")] {
            let path = linked(&root, name);
            let store = IndexStore::resolve(&path).unwrap();
            store.create().unwrap();
            fs::write(store.path("graph.json"), b"keep").unwrap();
            fs::write(store.admin.as_ref().unwrap().join(metadata), b"").unwrap();
            fs::remove_dir_all(&path).unwrap();
            cleanup::sweep(&main);
            assert_eq!(fs::read(store.path("graph.json")).unwrap(), b"keep");
        }
    });
}

#[test]
fn worktree_index_ac_7_nonblocking_busy_claim_retains_orphan() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        let path = linked(&root, "busy");
        let store = IndexStore::resolve(&path).unwrap();
        let claim = claim::Claim::acquire(&store).unwrap();
        fs::write(store.path("graph.json"), b"busy").unwrap();
        fs::remove_dir_all(&path).unwrap();
        cleanup::sweep(&main);
        assert_eq!(fs::read(store.path("graph.json")).unwrap(), b"busy");
        drop(claim);
    });
}

#[test]
fn worktree_index_ac_5_git_removal_immediately_removes_complete_namespace() {
    run_test(None, || {
        let root = repository();
        for name in ["first", "second", "worktrees/nested"] {
            let path = linked(&root, name);
            let store = IndexStore::resolve(&path).unwrap();
            {
                let _claim = claim::Claim::acquire(&store).unwrap();
                fs::write(store.path("graph.json"), b"removed").unwrap();
            }
            git(
                &root,
                &[
                    "worktree",
                    "remove",
                    "--force",
                    git_path(&path).to_str().unwrap(),
                ],
            );
            assert!(!store.directory.exists());
            assert!(!store.admin.as_ref().unwrap().exists());
        }
    });
}

#[test]
fn worktree_index_ac_1_relative_metadata_and_branch_linked_checkout() {
    run_test(None, || {
        let root = repository();
        let path = root.join("branch café");
        git(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feature",
                git_path(&path).to_str().unwrap(),
            ],
        );
        let original = IndexStore::resolve(&path).unwrap();
        let admin_name = original
            .admin
            .as_ref()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        fs::write(
            path.join(".git"),
            format!("gitdir: ../.git/worktrees/{admin_name}\n"),
        )
        .unwrap();
        assert_eq!(IndexStore::resolve(&path).unwrap(), original);
        fs::write(
            original.admin.as_ref().unwrap().join("commondir"),
            "../..\n",
        )
        .unwrap();
        assert_eq!(IndexStore::resolve(&path).unwrap(), original);
    });
}

#[test]
fn worktree_index_ac_6_ambiguous_liveness_and_unrelated_entries_retain_bytes() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        cleanup::sweep(&main);
        let unrelated = root.join(".git/worktrees/unrelated");
        fs::create_dir_all(&unrelated).unwrap();
        fs::write(unrelated.join("keep"), b"unrelated").unwrap();
        for (i, text) in [
            "",
            "missing\nextra",
            "missing\0extra",
            " ",
            &"x".repeat(65537),
        ]
        .iter()
        .enumerate()
        {
            let path = linked(&root, &format!("metadata-{i}"));
            let store = IndexStore::resolve(&path).unwrap();
            store.create().unwrap();
            fs::write(store.path("keep"), b"retained").unwrap();
            fs::remove_dir_all(&path).unwrap();
            fs::write(store.admin.as_ref().unwrap().join("gitdir"), text).unwrap();
            cleanup::sweep(&main);
            assert_eq!(fs::read(store.path("keep")).unwrap(), b"retained");
        }
        assert_eq!(fs::read(unrelated.join("keep")).unwrap(), b"unrelated");
    });
}

#[test]
fn worktree_index_ac_7_changed_liveness_and_interrupted_cleanup_retry_safely() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        let path = linked(&root, "changing");
        let store = IndexStore::resolve(&path).unwrap();
        store.create().unwrap();
        fs::write(store.path("keep"), b"retained").unwrap();
        fs::remove_dir_all(&path).unwrap();
        let mut entered = false;
        cleanup::sweep_with(&main, &mut |admin, final_step| {
            assert_eq!(final_step, cleanup::Step::Claimed);
            entered = true;
            fs::write(admin.join("locked"), b"locked during claim")
        });
        assert!(entered);
        assert_eq!(fs::read(store.path("keep")).unwrap(), b"retained");
        fs::remove_file(store.admin.as_ref().unwrap().join("locked")).unwrap();
        sweep_when_available(&main, &mut |_, final_step| {
            if final_step == cleanup::Step::ArtifactsRemoved {
                Err(io::Error::other("interrupted before lock unlink"))
            } else {
                Ok(())
            }
        });
        assert!(store.path("map.lock").exists());
        assert!(!store.path("keep").exists());
        sweep_when_available(&main, &mut |_, _| Ok(()));
        assert!(!store.directory.exists());
    });
}

#[test]
fn worktree_index_ac_7_exclusive_claims_are_local_and_concurrent_sweeps_are_safe() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        let path = linked(&root, "concurrent");
        let store = IndexStore::resolve(&path).unwrap();
        let main_claim = claim::Claim::acquire(&main).unwrap();
        let local_claim = claim::Claim::acquire(&store).unwrap();
        assert!(claim::Claim::try_existing(&store.directory).is_err());
        fs::write(store.path("keep"), b"orphan").unwrap();
        fs::remove_dir_all(&path).unwrap();
        drop(local_claim);
        let barrier = std::sync::Barrier::new(3);
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| {
                    barrier.wait();
                    cleanup::sweep(&main);
                });
            }
            barrier.wait();
        });
        cleanup::sweep(&main);
        assert!(!store.directory.exists());
        main_claim.validate().unwrap();
    });
}

#[cfg(unix)]
#[test]
fn worktree_index_ac_6_namespace_symlinks_and_special_entries_are_retained() {
    run_test(None, || {
        use std::os::unix::fs::symlink;
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        let path = linked(&root, "symlink");
        let store = IndexStore::resolve(&path).unwrap();
        store.create().unwrap();
        let target = root.join("outside");
        fs::write(&target, b"keep").unwrap();
        symlink(&target, store.path("foreign")).unwrap();
        fs::remove_dir_all(&path).unwrap();
        cleanup::sweep(&main);
        assert!(fs::symlink_metadata(store.path("foreign"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read(&target).unwrap(), b"keep");
        let bad = root.join(".git/scout");
        symlink(&target, &bad).unwrap();
        assert!(IndexStore::resolve(&root).is_err());
    });
}

#[test]
fn worktree_index_ac_7_publication_recovery_and_markers_are_local() {
    run_test(None, || {
        use crate::freshness::{
            publish,
            record::{self, RecordState},
        };
        let root = repository();
        let path = linked(&root, "publishing");
        {
            let session = publish::begin(&root).unwrap();
            session
                .publish(None, &[".".into()], 0, Some(vec![]), Default::default())
                .unwrap();
        }
        let before = fs::read(record::record_path(&root).unwrap()).unwrap();
        let mut main = publish::begin(&root).unwrap();
        main.mark_in_progress().unwrap();
        let mut sibling = publish::begin(&path).unwrap();
        sibling.mark_in_progress().unwrap();
        main.restore_prior().unwrap();
        assert_eq!(
            fs::read(record::record_path(&root).unwrap()).unwrap(),
            before
        );
        assert!(matches!(
            record::read_record(&path),
            RecordState::InProgress(_)
        ));
        main.mark_in_progress().unwrap();
        main.begin_artifact_writes();
        main.restore_prior().unwrap();
        assert!(matches!(
            record::read_record(&root),
            RecordState::InProgress(_)
        ));
        sibling
            .publish(None, &[".".into()], 0, Some(vec![]), Default::default())
            .unwrap();
        assert!(matches!(
            record::read_record(&path),
            RecordState::Published(_)
        ));
        assert!(matches!(
            record::read_record(&root),
            RecordState::InProgress(_)
        ));
    });
}

#[test]
fn worktree_index_ac_6_metadata_read_failures_and_missing_link_declarations_refuse() {
    run_test(None, || {
        struct Failed;
        impl std::io::Read for Failed {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::from(io::ErrorKind::PermissionDenied))
            }
        }
        assert_eq!(
            metadata::read_declaration(Failed).unwrap_err().to_string(),
            "unreadable worktree metadata"
        );
        let root = repository();
        let path = linked(&root, "broken");
        let store = IndexStore::resolve(&path).unwrap();
        fs::remove_file(store.admin.as_ref().unwrap().join("commondir")).unwrap();
        assert_eq!(
            IndexStore::resolve(&path).unwrap_err().to_string(),
            "unreadable worktree metadata"
        );
        assert!(!store.directory.exists());
    });
}

#[cfg(unix)]
#[test]
fn worktree_index_ac_1_a_root_symlink_keeps_one_store() {
    run_test(None, || {
        let root = repository();
        let base = fresh_dir("scout-alias");
        let alias = base.join("alias");
        std::os::unix::fs::symlink(&root, &alias).unwrap();
        assert_eq!(
            IndexStore::resolve(&alias).unwrap(),
            IndexStore::resolve(&root).unwrap()
        );
    });
}

#[cfg(unix)]
#[test]
fn worktree_index_ac_6_graph_namespace_symlinks_refuse_direct_library_paths() {
    run_test(None, || {
        let root = repository();
        let store = IndexStore::resolve(&root).unwrap();
        store.create().unwrap();
        let other = fresh_dir("scout-other-store");
        std::os::unix::fs::symlink(&other, store.path("graph")).unwrap();
        assert_eq!(
            crate::graph::graph_json_path(&root)
                .unwrap_err()
                .to_string(),
            "unreadable worktree metadata"
        );
        assert!(crate::manifest::read_manifest(&root).is_err());
        assert!(claim::Claim::acquire(&store).is_err());
        assert!(fs::read_dir(&other).unwrap().next().is_none());
    });
}

#[test]
fn worktree_index_ac_7_cleanup_after_lock_unlink_recovers_empty_namespace() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        let path = linked(&root, "unlinked");
        let store = IndexStore::resolve(&path).unwrap();
        store.create().unwrap();
        fs::write(store.path("graph.json"), b"orphan").unwrap();
        fs::remove_dir_all(&path).unwrap();
        let outcomes = cleanup::sweep_with(&main, &mut |_, step| {
            if step == cleanup::Step::LockUnlinked {
                Err(io::Error::other("interrupted after unlink"))
            } else {
                Ok(())
            }
        });
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].is_err());
        assert!(store.directory.is_dir());
        assert!(!store.path("map.lock").exists());
        assert!(fs::read_dir(&store.directory).unwrap().next().is_none());
        cleanup::sweep(&main);
        assert!(!store.directory.exists());
    });
}

#[test]
fn worktree_index_ac_6_arbitrary_liveness_text_never_authorizes_deletion() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        let path = linked(&root, "unparseable");
        let store = IndexStore::resolve(&path).unwrap();
        store.create().unwrap();
        fs::write(store.path("keep"), b"retained").unwrap();
        fs::remove_dir_all(&path).unwrap();
        fs::write(
            store.admin.as_ref().unwrap().join("gitdir"),
            b"not a gitdir pointer",
        )
        .unwrap();
        cleanup::sweep(&main);
        assert_eq!(fs::read(store.path("keep")).unwrap(), b"retained");
    });
}

fn sweep_when_available(
    store: &IndexStore,
    checkpoint: &mut dyn FnMut(&Path, cleanup::Step) -> io::Result<()>,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let mut entered = false;
        let outcomes = cleanup::sweep_with(store, &mut |admin, step| {
            entered = true;
            checkpoint(admin, step)
        });
        if entered {
            return;
        }
        assert!(!outcomes.is_empty(), "candidate was not eligible");
        assert!(
            outcomes.iter().all(|outcome| outcome
                .as_ref()
                .is_err_and(|error| error.kind() == io::ErrorKind::WouldBlock)),
            "{outcomes:?}"
        );
        assert!(
            std::time::Instant::now() < deadline,
            "nonblocking claim remained busy"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(unix)]
#[test]
fn worktree_index_ac_6_symlinked_worktree_inventory_never_authorizes_deletion() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        let unrelated = fresh_dir("scout-unrelated-admin");
        let entry = unrelated.join("entry");
        fs::create_dir_all(entry.join("scout/index")).unwrap();
        fs::write(
            entry.join("gitdir"),
            root.join("gone/.git").to_str().unwrap(),
        )
        .unwrap();
        fs::write(
            entry.join("commondir"),
            main.common.as_ref().unwrap().to_str().unwrap(),
        )
        .unwrap();
        fs::write(entry.join("scout/index/keep"), b"unrelated").unwrap();
        std::os::unix::fs::symlink(&unrelated, main.common.as_ref().unwrap().join("worktrees"))
            .unwrap();
        cleanup::sweep(&main);
        assert_eq!(
            fs::read(entry.join("scout/index/keep")).unwrap(),
            b"unrelated"
        );
    });
}

#[test]
fn worktree_index_ac_7_replaced_lock_and_namespace_invalidate_the_claim() {
    run_test(None, || {
        let root = repository();
        let store = IndexStore::resolve(&root).unwrap();
        let claim = claim::Claim::acquire(&store).unwrap();
        let replacement = store.path("replacement");
        fs::write(&replacement, b"").unwrap();
        fs::rename(&replacement, store.path("map.lock")).unwrap();
        assert!(claim.validate().is_err());
        let displaced = store.directory.with_file_name("displaced");
        fs::rename(&store.directory, &displaced).unwrap();
        fs::create_dir(&store.directory).unwrap();
        fs::write(store.path("map.lock"), b"").unwrap();
        assert!(claim.validate().is_err());
    });
}

#[test]
fn worktree_index_ac_7_a_claim_revalidates_the_checkout_association() {
    run_test(None, || {
        let root = repository();
        let path = linked(&root, "reassociated");
        let store = IndexStore::resolve(&path).unwrap();
        let commondir = store.admin.as_ref().unwrap().join("commondir");
        let other = repository();
        fs::write(
            &commondir,
            git_path(&other.join(".git")).as_os_str().as_encoded_bytes(),
        )
        .unwrap();
        assert_ne!(IndexStore::resolve(&path).unwrap(), store);

        assert!(matches!(
            claim::Claim::acquire(&store),
            Err(error) if error.to_string() == "unreadable worktree metadata"
        ));
        assert!(store.path(crate::layout::MAP_LOCK_FILE).is_file());
    });
}

#[test]
fn worktree_index_ac_7_a_candidate_changed_after_claim_retains_artifacts() {
    run_test(None, || {
        let root = repository();
        let main = IndexStore::resolve(&root).unwrap();
        for name in ["lock-changed", "live-again"] {
            let path = linked(&root, name);
            let store = IndexStore::resolve(&path).unwrap();
            store.create().unwrap();
            fs::write(store.path("keep"), b"retained").unwrap();
            fs::remove_dir_all(&path).unwrap();
            let outcomes = cleanup::sweep_with(&main, &mut |admin, step| {
                assert_eq!(step, cleanup::Step::Claimed);
                if name == "lock-changed" {
                    let replacement = admin.join("scout/index/replacement");
                    fs::write(&replacement, b"")?;
                    fs::rename(replacement, admin.join("scout/index/map.lock"))
                } else {
                    fs::write(admin.join("gitdir"), root.join(".git").to_str().unwrap())
                }
            });
            assert!(outcomes.iter().any(Result::is_err), "{outcomes:?}");
            assert_eq!(fs::read(store.path("keep")).unwrap(), b"retained");
        }
    });
}
