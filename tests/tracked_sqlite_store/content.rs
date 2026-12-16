use super::fixtures::{sidecar, Fixture};
use std::fs;

fn child(f: &Fixture, mode: &str, path: Option<&std::path::Path>) {
    let home = super::test_process::fresh_dir("devscout-content-home");
    let mut command = super::test_process::clean_command(std::env::current_exe().unwrap());
    command
        .current_dir(&f.root)
        .args([
            "--exact",
            "content::tracked_sqlite_store_ac_2_child",
            "--nocapture",
        ])
        .env("STORE_CHILD", mode)
        .env("HOME", &home)
        .env("SCOUT_REGISTRY", home.join("repos.json"));
    if mode == "default" {
        command.env_remove("HOME").env("USERPROFILE", &f.root);
    }
    match path {
        Some(path) => {
            command.env("SCOUT_CONTENT_DB", path);
        }
        None => {
            command.env_remove("SCOUT_CONTENT_DB");
        }
    }
    let out = command.output().unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn tracked_sqlite_store_ac_2_child() {
    crate::test_process::run_test(None, || {
        let Ok(mode) = std::env::var("STORE_CHILD") else {
            return;
        };
        let path = devscout_rs::store::content_db_path();
        if mode == "admitted" || mode == "memory" {
            let connection = devscout_rs::store::open_content_store().unwrap();
            let journal: String = connection
                .query_row("PRAGMA journal_mode", [], |r| r.get(0))
                .unwrap();
            assert_eq!(journal, if mode == "memory" { "memory" } else { "wal" });
        } else if mode == "empty" {
            assert!(path.as_os_str().is_empty());
            assert!(devscout_rs::store::open_content_store().is_ok());
        } else {
            let error = devscout_rs::store::open_content_store().unwrap_err();
            assert!(error.is_admission_refusal(), "{error}");
            assert!(error.to_string().contains("repository-tracked"), "{error}");
        }
    })
}

#[test]
fn tracked_sqlite_store_ac_2_resolved_paths_and_sidecars() {
    crate::test_process::run_test(None, || {
        for mode in ["absolute", "relative", "default"] {
            for suffix in ["", "-wal", "-shm"] {
                let f = Fixture::new(true);
                // Without HOME, the store follows the user profile on Windows
                // and the working directory elsewhere.
                let path = if mode == "default" && cfg!(windows) {
                    f.root.join(".claude").join("scout").join("content.db")
                } else {
                    f.root.join("content.db")
                };
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                let tracked = sidecar(&path, suffix);
                fs::write(&tracked, b"invalid").unwrap();
                f.stage(&tracked);
                let before = f.snapshot(&path);
                let selection = match mode {
                    "absolute" => Some(path.as_path()),
                    "relative" => Some(std::path::Path::new("./content.db")),
                    _ => None,
                };
                child(&f, mode, selection);
                f.assert_unchanged(&before);
            }
        }
    })
}

#[test]
fn tracked_sqlite_store_ac_2_content_in_another_linked_worktree() {
    crate::test_process::run_test(None, || {
        let cache = Fixture::new(true);
        fs::write(cache.root.join("seed"), b"seed").unwrap();
        cache.git(["add", "seed"]);
        cache.git(["commit", "-qm", "Seed"]);
        let other = Fixture::new(false);
        fs::remove_dir_all(&other.root).unwrap();
        cache.git([
            std::ffi::OsStr::new("worktree"),
            std::ffi::OsStr::new("add"),
            std::ffi::OsStr::new("-b"),
            std::ffi::OsStr::new("content"),
            other.root.as_os_str(),
        ]);
        let path = other.root.join("content.db");
        fs::write(&path, b"invalid").unwrap();
        other.stage(&path);
        child(&cache, "absolute", Some(&path));
    })
}

#[test]
fn tracked_sqlite_store_ac_5_explicit_empty_override_keeps_temporary_database() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new(true);
        child(&f, "empty", Some(std::path::Path::new("")));
    })
}

#[test]
fn tracked_sqlite_store_ac_4_missing_content_name_aliases() {
    crate::test_process::run_test(None, || {
        for (indexed, selected) in [("CONTENT.DB", "content.db"), ("café.db", "cafe\u{301}.db")] {
            for suffix in ["", "-wal", "-shm"] {
                let f = Fixture::new(true);
                let tracked = sidecar(&f.root.join(indexed), suffix);
                let path = f.root.join(selected);
                fs::write(&tracked, b"invalid").unwrap();
                let aliases = sidecar(&path, suffix).exists();
                f.stage(&tracked);
                fs::remove_file(&tracked).unwrap();
                if aliases {
                    let before = f.snapshot(&path);
                    child(&f, "absolute", Some(&path));
                    f.assert_unchanged(&before);
                }
            }
        }
    })
}

#[test]
fn tracked_sqlite_store_ac_2_uri_environment_resolution() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new(true);
        let path = f.root.join("content.db");
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE sentinel(value TEXT);")
            .unwrap();
        drop(conn);
        f.stage(&path);
        let before = f.snapshot(&path);
        let uri = format!("file:{}?mode=rw", path.display());
        child(&f, "absolute", Some(std::path::Path::new(&uri)));
        f.assert_unchanged(&before);
    })
}

#[test]
fn tracked_sqlite_store_ac_5_uri_untracked_and_memory_compatibility() {
    crate::test_process::run_test(None, || {
        let f = Fixture::new(true);
        let path = f.root.join("content.db");
        let uri = format!("file:{}?mode=rwc#ignored", path.display());
        child(&f, "admitted", Some(std::path::Path::new(&uri)));
        f.stage(&path);
        let before = f.snapshot(&path);
        let memory = format!("file:{}?mode=memory&cache=private", path.display());
        child(&f, "memory", Some(std::path::Path::new(&memory)));
        f.assert_unchanged(&before);
    })
}
