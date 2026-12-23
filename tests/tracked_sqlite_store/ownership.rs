use super::fixtures::{refused, sidecar, Fixture};
use std::fs;

#[test]
fn tracked_sqlite_store_ac_4_nested_literal_paths_and_index_forms() {
    crate::test_process::run_test(None, || {
        let literal = if cfg!(windows) {
            "space é [literal]"
        } else {
            "space é [literal]*?"
        };
        for name in ["nested", literal] {
            let f = Fixture::new(true);
            let root = f.root.join(name);
            fs::create_dir_all(root.join(".scout")).unwrap();
            let db = root.join(".scout/cache.db");
            fs::write(&db, b"invalid").unwrap();
            f.stage(&db);
            assert!(devscout_rs::store::open_store(&root)
                .unwrap_err()
                .is_admission_refusal());
        }
        for form in ["intent", "split", "unmerged", "deleted"] {
            let f = Fixture::new(true);
            fs::write(f.db(), b"invalid").unwrap();
            if form == "intent" {
                f.git(["add", "-N", ".scout/cache.db"]);
            } else {
                f.stage(&f.db());
                f.git(["commit", "-qm", "Seed store"]);
            }
            match form {
                "split" => {
                    f.git(["update-index", "--split-index"]);
                }
                "unmerged" => {
                    let oid =
                        String::from_utf8(f.git(["rev-parse", "HEAD:.scout/cache.db"])).unwrap();
                    f.git(["update-index", "--force-remove", ".scout/cache.db"]);
                    for stage in [1, 2, 3] {
                        use std::io::Write;
                        use std::process::Stdio;
                        let mut child = super::test_process::git_command()
                            .current_dir(&f.root)
                            .args(["update-index", "--index-info"])
                            .stdin(Stdio::piped())
                            .spawn()
                            .unwrap();
                        writeln!(
                            child.stdin.take().unwrap(),
                            "100644 {} {stage}\t.scout/cache.db",
                            oid.trim()
                        )
                        .unwrap();
                        assert!(child.wait().unwrap().success());
                    }
                }
                "deleted" => {
                    f.git(["rm", "--cached", ".scout/cache.db"]);
                    fs::remove_file(f.db()).unwrap();
                    assert!(devscout_rs::store::open_store(&f.root).is_ok());
                    continue;
                }
                _ => {}
            }
            refused(&f);
        }
    })
}

#[test]
fn tracked_sqlite_store_ac_4_linked_worktree_has_its_own_index() {
    crate::test_process::run_test(None, || {
        let main = Fixture::new(true);
        fs::write(main.db(), b"invalid").unwrap();
        main.stage(&main.db());
        main.git(["commit", "-qm", "Seed store"]);
        let linked = Fixture::new(false);
        fs::remove_dir_all(&linked.root).unwrap();
        main.git([
            std::ffi::OsStr::new("worktree"),
            std::ffi::OsStr::new("add"),
            std::ffi::OsStr::new("-b"),
            std::ffi::OsStr::new("linked"),
            linked.root.as_os_str(),
        ]);
        linked.git(["rm", "--cached", ".scout/cache.db"]);
        fs::remove_file(linked.db()).unwrap();
        assert!(devscout_rs::store::open_store(&linked.root).is_ok());
        refused(&main);
        main.git(["rm", "--cached", ".scout/cache.db"]);
        fs::remove_file(main.db()).unwrap();
        assert!(devscout_rs::store::open_store(&main.root).is_ok());
        linked.stage(&linked.db());
        assert!(devscout_rs::store::open_store(&linked.root)
            .unwrap_err()
            .is_admission_refusal());
    })
}

// A caller that canonicalizes its paths passes a verbatim `\\?\` root, and a
// junction hides the real one. Both must reach the index that owns the store:
// refused when it tracks the store, opened otherwise.
#[cfg(windows)]
#[test]
fn tracked_sqlite_store_ac_4_junctions_and_verbatim_roots_reach_the_owner() {
    crate::test_process::run_test(None, || {
        for tracked in [false, true] {
            let f = Fixture::new(true);
            if tracked {
                fs::write(f.db(), b"invalid").unwrap();
                f.stage(&f.db());
            }
            let outside = super::test_process::fresh_dir("junction");
            let junction = outside.join("link");
            let output = super::test_process::clean_command("cmd.exe")
                .args(["/C", "mklink", "/J"])
                .arg(&junction)
                .arg(&f.root)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            let verbatim = fs::canonicalize(&f.root).unwrap();
            for root in [junction.as_path(), verbatim.as_path()] {
                let refusal = devscout_rs::store::open_store(root)
                    .err()
                    .map(|error| (error.is_admission_refusal(), error.to_string()));
                if tracked {
                    let (admission, message) = refusal.expect("a tracked store is refused");
                    assert!(
                        admission && !message.contains("tracking check failed"),
                        "{message}"
                    );
                } else {
                    assert_eq!(refusal, None, "{}", root.display());
                }
            }
        }
    })
}

#[cfg(unix)]
#[test]
fn tracked_sqlite_store_ac_4_symlinks_and_resolved_sidecars() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::symlink;
        for target in ["db", "-wal", "-shm"] {
            let f = Fixture::new(true);
            let other = f.root.as_path().join("other.db");
            fs::write(&other, b"invalid").unwrap();
            symlink(&other, f.db()).unwrap();
            let tracked = if target == "db" {
                other.clone()
            } else {
                sidecar(&other, target)
            };
            fs::write(&tracked, b"invalid").unwrap();
            f.stage(&tracked);
            refused(&f);
        }
        for kind in ["leaf", "ancestor", "absent", "replaced"] {
            let f = Fixture::new(true);
            let other = Fixture::new(false);
            let link = if kind == "ancestor" {
                f.root.join("alias")
            } else {
                f.db()
            };
            let target = if kind == "ancestor" {
                other.root.clone()
            } else {
                other.db()
            };
            fs::write(other.db(), b"invalid").unwrap();
            symlink(&target, &link).unwrap();
            f.stage(&link);
            if kind == "absent" || kind == "replaced" {
                fs::remove_file(&link).unwrap();
                if kind == "replaced" {
                    fs::write(&link, b"invalid").unwrap();
                }
            }
            let root = if kind == "ancestor" {
                link.join("sub/..")
            } else {
                f.root.clone()
            };
            if kind == "ancestor" {
                fs::create_dir(other.root.join("sub")).unwrap();
            }
            assert!(
                devscout_rs::store::open_store(&root)
                    .unwrap_err()
                    .is_admission_refusal(),
                "{kind}"
            );
        }
    })
}

#[cfg(unix)]
#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "macOS does not support arbitrary non-UTF-8 filename creation; parser and native argv cases run separately"
)]
fn tracked_sqlite_store_ac_4_native_non_utf8_and_path_aliases() {
    crate::test_process::run_test(None, || {
        use std::os::unix::ffi::OsStringExt;
        let f = Fixture::new(true);
        let root = f
            .root
            .join(std::ffi::OsString::from_vec(b"native-\xff".to_vec()));
        fs::create_dir_all(root.join(".scout")).unwrap();
        let db = root.join(".scout/cache.db");
        fs::write(&db, b"invalid").unwrap();
        f.stage(&db);
        assert!(
            devscout_rs::store::open_store(&root.join("../").join(root.file_name().unwrap()))
                .unwrap_err()
                .is_admission_refusal()
        );
    })
}

#[test]
fn tracked_sqlite_store_ac_4_sparse_index_expands_membership() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new(true);
        fs::write(f.db(), b"invalid").unwrap();
        fs::create_dir(f.root.join("visible")).unwrap();
        fs::write(f.root.join("visible/file"), b"visible").unwrap();
        f.git(["add", "-f", "."]);
        f.git(["commit", "-qm", "Seed files"]);
        f.git(["sparse-checkout", "init", "--cone", "--sparse-index"]);
        f.git(["sparse-checkout", "set", "visible"]);
        refused(&f);
    })
}

#[test]
fn tracked_sqlite_store_ac_4_missing_indexed_case_alias() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new(true);
        let upper = f.root.join(".scout/CACHE.DB");
        fs::write(&upper, b"invalid").unwrap();
        let aliases = f.db().exists();
        f.stage(&upper);
        fs::remove_file(&upper).unwrap();
        let result = devscout_rs::store::open_store(&f.root);
        if aliases {
            assert!(result.unwrap_err().is_admission_refusal());
        } else {
            assert!(result.is_ok());
        }
    })
}

#[cfg(unix)]
#[test]
fn tracked_sqlite_store_ac_4_sidecar_alias_crosses_owner_and_symlink_parent() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::symlink;
        for suffix in ["-wal", "-shm"] {
            let f = Fixture::new(true);
            let other = Fixture::new(true);
            let target = other.root.join("tracked-sidecar");
            fs::write(&target, b"invalid").unwrap();
            other.stage(&target);
            symlink(&target, sidecar(&f.db(), suffix)).unwrap();
            refused(&f);
        }
        let f = Fixture::new(true);
        let other = Fixture::new(false);
        fs::create_dir(other.root.join("sub")).unwrap();
        let alias = f.root.join("alias");
        symlink(other.root.join("sub"), &alias).unwrap();
        f.stage(&alias);
        let error = devscout_rs::store::open_store(&alias.join("..")).unwrap_err();
        assert!(error.is_admission_refusal(), "{error}");
    })
}

#[cfg(unix)]
#[test]
fn tracked_sqlite_store_ac_4_existing_hard_link_keeps_identity() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new(true);
        let tracked = f.root.join("unrelated-name");
        fs::write(&tracked, b"invalid").unwrap();
        f.stage(&tracked);
        fs::hard_link(&tracked, f.db()).unwrap();
        super::fixtures::refused(&f);
    })
}
