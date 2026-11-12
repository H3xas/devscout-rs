use super::fixtures::{refused, sidecar, Fixture};
use std::fs;

#[test]
fn tracked_sqlite_store_ac_1_committed_staged_missing_and_invalid() {
    crate::test_process::run_test(None, || {
        for kind in ["committed", "staged", "missing", "invalid", "ignored"] {
            let f = Fixture::new(true);
            if kind == "invalid" {
                fs::write(f.db(), b"untrusted invalid SQLite bytes").unwrap();
            } else {
                drop(devscout_rs::store::open_store(&f.root).unwrap());
            }
            f.stage(&f.db());
            if kind == "committed" || kind == "ignored" {
                f.git(["commit", "-qm", "Seed store"]);
            }
            if kind == "ignored" {
                fs::write(f.root.join(".gitignore"), ".scout/\n").unwrap();
            }
            if kind == "missing" {
                fs::remove_file(f.db()).unwrap();
            }
            refused(&f);
        }
    })
}

#[test]
fn tracked_sqlite_store_ac_1_sidecars_independently_refuse() {
    crate::test_process::run_test(None, || {
        for suffix in ["-wal", "-shm"] {
            let f = Fixture::new(true);
            let side = sidecar(&f.db(), suffix);
            fs::write(&side, b"untrusted sidecar").unwrap();
            f.stage(&side);
            refused(&f);
            fs::remove_file(side).unwrap();
            refused(&f);
        }
    })
}
