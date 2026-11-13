//! Durable store transactions and connection isolation.

mod test_process;

use devscout_rs::store;
use rusqlite::Connection;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

fn write_rows(conn: &Connection, key: &str, content: bool) {
    if content {
        store::record_content(
            conn,
            &store::RecordContent {
                session_id: "session",
                agent_id: "agent",
                sha256: key,
                root: "repo",
                rel_path: "sample.rs",
                size: 42,
                lines: 7,
            },
        )
        .unwrap();
    } else {
        store::record_fresh(
            conn,
            &store::RecordFresh {
                session_id: "session",
                agent_id: "agent",
                rel_path: key,
                sha256: "digest",
                size: 42,
                mtime: 100,
                lines: 7,
                delivered: true,
            },
        )
        .unwrap();
        store::record_bash_fresh(
            conn,
            &store::RecordBashFresh {
                session_id: "session",
                agent_id: "agent",
                cache_key: key,
                sha256: "digest",
                size: 42,
                lines: 7,
            },
        )
        .unwrap();
    }
}

fn assert_rows(conn: &Connection, key: &str, content: bool, present: bool) {
    if content {
        let row = store::lookup_content(conn, "session", key, "agent").unwrap();
        assert_eq!(row.is_some(), present);
        if let Some(row) = row {
            assert_eq!((row.size, row.lines), (42, 7));
        }
        assert!(store::lookup_content(conn, "session", key, "other")
            .unwrap()
            .is_none());
    } else {
        let row = store::lookup_read(conn, "session", key, "agent").unwrap();
        assert_eq!(row.is_some(), present);
        assert_eq!(
            store::lookup_bash(conn, "session", key, "agent")
                .unwrap()
                .is_some(),
            present
        );
        if present {
            let counts: (i64, i64) = conn
                .query_row(
                    "SELECT read_count, bytes_delivered FROM reads WHERE rel_path = ?",
                    [key],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert_eq!(counts, (1, 42));
        }
        assert!(store::lookup_read(conn, "session", key, "other")
            .unwrap()
            .is_none());
    }
}

fn check_transactions(root: &Path, content: bool) {
    let open = || {
        if content {
            store::open_content_store().unwrap()
        } else {
            store::open_store(root).unwrap()
        }
    };
    let writer = open();
    let observer = open();
    assert!(rusqlite::version_number() >= 3_054_001);
    writer
        .execute_batch("PRAGMA wal_autocheckpoint = 0")
        .unwrap();
    write_rows(&writer, "before", content);
    {
        let transaction = writer.unchecked_transaction().unwrap();
        write_rows(&transaction, "rolled-back", content);
        assert_rows(&observer, "rolled-back", content, false);
    }
    assert_rows(&writer, "rolled-back", content, false);
    let transaction = writer.unchecked_transaction().unwrap();
    write_rows(&transaction, "committed", content);
    assert_rows(&observer, "committed", content, false);
    transaction.commit().unwrap();
    assert_rows(&observer, "committed", content, true);
    let reopened = open();
    for conn in [&observer, &reopened] {
        assert_rows(conn, "before", content, true);
        assert_rows(conn, "committed", content, true);
        assert_rows(conn, "rolled-back", content, false);
        let integrity: String = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(integrity, "ok");
    }
    drop((writer, observer, reopened));
    let closed_reopen = open();
    assert_rows(&closed_reopen, "committed", content, true);
    assert_rows(&closed_reopen, "rolled-back", content, false);
}

#[test]
fn stores_preserve_commits_and_rollback_across_connections_and_reopen() {
    crate::test_process::run_test(None, || {
        if let Ok(mode) = std::env::var("SQLITE_COMPAT_CHILD") {
            let root = std::env::current_dir().unwrap();
            check_transactions(&root, mode == "content");
            return;
        }
        for mode in ["cache", "content"] {
            let root = test_process::fresh_dir("sqlite-compatibility");
            std::fs::create_dir_all(root.join(".scout")).unwrap();
            let home = root.join("home");
            std::fs::create_dir(&home).unwrap();
            let child = test_process::clean_command(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "stores_preserve_commits_and_rollback_across_connections_and_reopen",
                    "--nocapture",
                ])
                .current_dir(&root)
                .env("SQLITE_COMPAT_CHILD", mode)
                .env("HOME", &home)
                .env("SCOUT_REGISTRY", home.join("registry.json"))
                .env("SCOUT_CONTENT_DB", home.join("content.db"))
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let output = test_process::wait_with_output_deadline(child, Duration::from_secs(30));
            assert!(output.status.success(), "{mode}: {output:?}");
        }
    })
}
