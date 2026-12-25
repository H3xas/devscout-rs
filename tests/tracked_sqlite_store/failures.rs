use super::fixtures::Fixture;
use std::fs;

#[test]
fn tracked_sqlite_store_ac_5_malformed_metadata_and_index_refuse() {
    crate::test_process::run_test(None, || {
        for kind in ["gitfile", "index"] {
            let f = Fixture::new(kind == "index");
            if kind == "gitfile" {
                fs::write(f.root.join(".git"), b"not a gitfile").unwrap();
            } else {
                fs::write(f.root.join(".git/index"), b"corrupt index").unwrap();
            }
            let before = f.snapshot(&f.db());
            let err = devscout_rs::store::open_store(&f.root).unwrap_err();
            assert!(err.is_admission_refusal());
            assert!(
                err.to_string().contains("store tracking check failed"),
                "{err}"
            );
            f.assert_unchanged(&before);
        }
    })
}

#[test]
fn tracked_sqlite_store_ac_5_untracked_ignored_non_git_and_recheck() {
    crate::test_process::run_test(None, || {
        for kind in ["non-git", "fresh", "ignored"] {
            let f = Fixture::new(kind != "non-git");
            if kind == "ignored" {
                fs::write(f.root.join(".gitignore"), ".scout/\n").unwrap();
            }
            let conn = devscout_rs::store::open_store(&f.root).unwrap();
            assert_eq!(
                conn.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
                    .unwrap(),
                "wal"
            );
            assert_eq!(
                conn.query_row("PRAGMA busy_timeout", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                5000
            );
            assert!(conn
                .prepare("SELECT last_read_ts, read_count, agent_id FROM reads")
                .is_ok());
            drop(conn);
            if kind != "non-git" {
                f.stage(&f.db());
                super::fixtures::refused(&f);
            }
        }
    })
}

#[test]
fn tracked_sqlite_store_ac_5_missing_git_only_refuses_git_locations() {
    crate::test_process::run_test(None, || {
        for git in [false, true] {
            let f = Fixture::new(git);
            let output = f
                .command()
                .args(["stats"])
                .env("PATH", &f.root)
                .output()
                .unwrap();
            if git {
                assert_eq!(output.status.code(), Some(1));
                assert!(
                    String::from_utf8_lossy(&output.stdout).contains("store tracking check failed")
                );
                assert!(!f.db().exists());
            } else {
                assert!(output.status.success(), "{output:?}");
            }
        }
    })
}

#[cfg(unix)]
#[test]
fn tracked_sqlite_store_ac_5_dangling_markers_links_and_cycles_refuse() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::symlink;
        for kind in ["marker", "dangling", "cycle"] {
            let f = Fixture::new(false);
            match kind {
                "marker" => symlink("missing", f.root.join(".git")).unwrap(),
                "dangling" => symlink("missing.db", f.db()).unwrap(),
                _ => symlink("cache.db", f.db()).unwrap(),
            }
            let error = devscout_rs::store::open_store(&f.root).unwrap_err();
            assert!(
                error.to_string().contains("store tracking check failed"),
                "{error}"
            );
        }
    })
}
