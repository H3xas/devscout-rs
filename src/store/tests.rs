use super::*;
use std::sync::Mutex;

static CONTENT_ENV_LOCK: Mutex<()> = Mutex::new(());

fn unique_temp_dir(prefix: &str) -> crate::test_process::TestPath {
    crate::test_process::fresh_dir(&format!("scout-store-rs-{prefix}"))
}

fn repo() -> crate::test_process::TestPath {
    let root = unique_temp_dir("repo");
    std::fs::create_dir_all(root.join(".scout")).unwrap();
    root
}

// -- with_busy_retry ----------------------------------------------------

fn busy_err() -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error {
            code: ErrorCode::DatabaseBusy,
            extended_code: 5,
        },
        Some("database is locked".to_string()),
    )
}

fn locked_err() -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error {
            code: ErrorCode::DatabaseLocked,
            extended_code: 6,
        },
        Some("database is locked".to_string()),
    )
}

fn other_err() -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error {
            code: ErrorCode::Unknown,
            extended_code: 1,
        },
        Some("near \"SELCT\": syntax error".to_string()),
    )
}

#[test]
fn retries_on_busy_then_succeeds() {
    crate::test_process::run_test(None, || {
        let calls = std::cell::Cell::new(0);
        let result = with_busy_retry_opts(5, 0, || {
            calls.set(calls.get() + 1);
            if calls.get() < 3 {
                Err(busy_err())
            } else {
                Ok("ok")
            }
        });
        assert_eq!(result.unwrap(), "ok");
        assert_eq!(calls.get(), 3);
    })
}

#[test]
fn retries_on_locked_then_succeeds() {
    crate::test_process::run_test(None, || {
        let calls = std::cell::Cell::new(0);
        let result = with_busy_retry_opts(5, 0, || {
            calls.set(calls.get() + 1);
            if calls.get() < 2 {
                Err(locked_err())
            } else {
                Ok("ok")
            }
        });
        assert_eq!(result.unwrap(), "ok");
        assert_eq!(calls.get(), 2);
    })
}

#[test]
fn other_error_rethrows_immediately_no_retry() {
    crate::test_process::run_test(None, || {
        let calls = std::cell::Cell::new(0);
        let result: rusqlite::Result<()> = with_busy_retry_opts(5, 0, || {
            calls.set(calls.get() + 1);
            Err(other_err())
        });
        assert!(result.is_err());
        assert_eq!(calls.get(), 1);
    })
}

#[test]
fn exhaustion_rethrows_the_last_busy_error() {
    crate::test_process::run_test(None, || {
        let calls = std::cell::Cell::new(0);
        let result: rusqlite::Result<()> = with_busy_retry_opts(3, 0, || {
            calls.set(calls.get() + 1);
            Err(busy_err())
        });
        assert_eq!(calls.get(), 3);
        match result {
            Err(rusqlite::Error::SqliteFailure(e, _)) => {
                assert_eq!(e.code, ErrorCode::DatabaseBusy)
            }
            other => panic!("expected a busy SqliteFailure, got {other:?}"),
        }
    })
}

// -- pragma read-backs ----------------------------------------------

#[test]
fn open_store_enables_wal_and_5s_busy_timeout() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(journal_mode, "wal");
        let timeout: i64 = conn
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(timeout, 5000);
    })
}

#[test]
fn open_content_store_enables_wal_and_5s_busy_timeout() {
    crate::test_process::run_test(None, || {
        let _guard = CONTENT_ENV_LOCK.lock().unwrap();
        let dir = unique_temp_dir("content-pragma");
        env::set_var("SCOUT_CONTENT_DB", dir.join("content.db"));
        let conn = open_content_store().unwrap();
        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(journal_mode, "wal");
        let timeout: i64 = conn
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(timeout, 5000);
        env::remove_var("SCOUT_CONTENT_DB");
    })
}

// -- migration on a pre-migration fixture ----------------------------

// Builds a `reads` table shaped like the database BEFORE agent scoping
// and the read_count/bytes_delivered spend columns existed (the historical
// starting point `add_agent_scope`'s doc comment describes), then opens it
// through `open_store` and asserts every
// migration branch fired: agent_id present (defaulted to '' on old
// rows), last_read_ts present, read_count/bytes_delivered backfilled to
// the provable floor (1 / size) for a row that carries a real sha256.
#[test]
fn open_store_migrates_a_pre_agent_scope_pre_spend_fixture() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let db_path = repo::scout_dir(&root).join("cache.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE reads (
                session_id TEXT NOT NULL,
                rel_path TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                size INTEGER NOT NULL,
                mtime INTEGER NOT NULL,
                first_seen_ts INTEGER NOT NULL,
                lines INTEGER NOT NULL,
                stub_count INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (session_id, rel_path)
            )",
            )
            .unwrap();
            conn.execute(
            "INSERT INTO reads (session_id, rel_path, sha256, size, mtime, first_seen_ts, lines, stub_count)
             VALUES ('legacy-sess', 'old.ts', 'deadbeef', 42, 100, 900, 7, 3)",
            [],
        )
        .unwrap();
        }

        let conn = open_store(&root).unwrap();
        let cols = columns(&conn, "reads").unwrap();
        assert!(cols.iter().any(|c| c == "agent_id"));
        assert!(cols.iter().any(|c| c == "last_read_ts"));
        assert!(cols.iter().any(|c| c == "read_count"));
        assert!(cols.iter().any(|c| c == "bytes_delivered"));

        let row = lookup_read(&conn, "legacy-sess", "old.ts", "")
            .unwrap()
            .expect("migrated row present under agent_id ''");
        assert_eq!(row.sha256, "deadbeef");
        assert_eq!(row.stub_count, 3);

        let (read_count, bytes_delivered): (i64, i64) = conn
        .query_row(
            "SELECT read_count, bytes_delivered FROM reads WHERE session_id = 'legacy-sess' AND rel_path = 'old.ts'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
        assert_eq!(
            read_count, 1,
            "backfilled to the provable floor, not left at 0"
        );
        assert_eq!(
            bytes_delivered, 42,
            "backfilled to size for a row with a real sha256"
        );
    })
}

#[test]
fn open_content_store_migrates_a_pre_agent_scope_fixture() {
    crate::test_process::run_test(None, || {
        let _guard = CONTENT_ENV_LOCK.lock().unwrap();
        let dir = unique_temp_dir("content-migrate");
        let db_path = dir.join("content.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE content (
                session_id TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                root TEXT NOT NULL,
                rel_path TEXT NOT NULL,
                size INTEGER NOT NULL,
                lines INTEGER NOT NULL,
                stub_count INTEGER NOT NULL DEFAULT 0,
                first_seen_ts INTEGER NOT NULL,
                last_read_ts INTEGER,
                PRIMARY KEY (session_id, sha256)
            )",
            )
            .unwrap();
            conn.execute(
            "INSERT INTO content (session_id, sha256, root, rel_path, size, lines, stub_count, first_seen_ts, last_read_ts)
             VALUES ('legacy-sess', 'cafef00d', '/r1', 'old.ts', 10, 2, 1, 900, 900)",
            [],
        )
        .unwrap();
        }
        env::set_var("SCOUT_CONTENT_DB", &db_path);
        let conn = open_content_store().unwrap();
        let cols = columns(&conn, "content").unwrap();
        assert!(cols.iter().any(|c| c == "agent_id"));
        let row = lookup_content(&conn, "legacy-sess", "cafef00d", "")
            .unwrap()
            .expect("migrated row present under agent_id ''");
        assert_eq!(row.root, "/r1");
        assert_eq!(row.rel_path, "old.ts");
        env::remove_var("SCOUT_CONTENT_DB");
    })
}

// -- round-trip smoke tests, one per table --------------------------

#[test]
fn reads_round_trip() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        assert!(lookup_read(&conn, "s1", "a.ts", "").unwrap().is_none());
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "a.ts",
                sha256: "abc",
                size: 3,
                mtime: 100,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        let row = lookup_read(&conn, "s1", "a.ts", "").unwrap().unwrap();
        assert_eq!(row.sha256, "abc");
        assert_eq!(row.stub_count, 0);
        bump_stub(&conn, "s1", "a.ts", "").unwrap();
        bump_stub(&conn, "s1", "a.ts", "").unwrap();
        assert_eq!(
            lookup_read(&conn, "s1", "a.ts", "")
                .unwrap()
                .unwrap()
                .stub_count,
            2
        );
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "a.ts",
                sha256: "def",
                size: 4,
                mtime: 200,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        let row = lookup_read(&conn, "s1", "a.ts", "").unwrap().unwrap();
        assert_eq!(row.stub_count, 0);
        assert_eq!(row.sha256, "def");
    })
}

#[test]
fn sessions_are_isolated() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "a.ts",
                sha256: "abc",
                size: 3,
                mtime: 100,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        assert!(lookup_read(&conn, "s2", "a.ts", "").unwrap().is_none());
    })
}

#[test]
fn stats_for_counts_distinct_files_and_total_stubs() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "a.ts",
                sha256: "abc",
                size: 3,
                mtime: 100,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "b.ts",
                sha256: "xyz",
                size: 3,
                mtime: 100,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        bump_stub(&conn, "s1", "a.ts", "").unwrap();
        let s = stats_for(&conn).unwrap();
        assert_eq!(s.distinct_files, 2);
        assert_eq!(s.total_stubs, 1);
    })
}

#[test]
fn record_spend_never_produces_a_matchable_sha_and_tracks_only_spend() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        record_spend(
            &conn,
            &RecordSpend {
                session_id: "s1",
                agent_id: "",
                rel_path: "big.ts",
                size: 500,
            },
        )
        .unwrap();
        let row = lookup_read(&conn, "s1", "big.ts", "").unwrap().unwrap();
        assert_eq!(row.sha256, "");
        assert_eq!(row.stub_count, 0);
    })
}

// `delivered: false` is the cross-repo content-stub caller: the row is
// written (so a later repeat takes the cheap path cache) but the bytes
// never reached the model, so bytes_delivered must not move even though
// read_count still does.
#[test]
fn record_fresh_not_delivered_writes_the_row_without_moving_bytes_delivered() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "cross.ts",
                sha256: "abc",
                size: 999,
                mtime: 1,
                lines: 3,
                delivered: false,
            },
        )
        .unwrap();
        let (read_count, bytes_delivered): (i64, i64) = conn
        .query_row(
            "SELECT read_count, bytes_delivered FROM reads WHERE session_id = 's1' AND rel_path = 'cross.ts'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
        assert_eq!(read_count, 1);
        assert_eq!(
            bytes_delivered, 0,
            "delivered=false must never move bytes_delivered"
        );

        // A subsequent delivered=true call accumulates on top, matching the
        // ON CONFLICT arithmetic used by every caller regardless of delivered.
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "cross.ts",
                sha256: "abc",
                size: 999,
                mtime: 2,
                lines: 3,
                delivered: true,
            },
        )
        .unwrap();
        let (read_count, bytes_delivered): (i64, i64) = conn
        .query_row(
            "SELECT read_count, bytes_delivered FROM reads WHERE session_id = 's1' AND rel_path = 'cross.ts'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
        assert_eq!(read_count, 2);
        assert_eq!(bytes_delivered, 999);
    })
}

#[test]
fn bash_round_trip() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        assert!(lookup_bash(&conn, "s1", "cat f.ts", "").unwrap().is_none());
        record_bash_fresh(
            &conn,
            &RecordBashFresh {
                session_id: "s1",
                agent_id: "",
                cache_key: "cat f.ts",
                sha256: "abc",
                size: 3,
                lines: 1,
            },
        )
        .unwrap();
        let row = lookup_bash(&conn, "s1", "cat f.ts", "").unwrap().unwrap();
        assert_eq!(row.sha256, "abc");
        bump_bash_stub(&conn, "s1", "cat f.ts", "").unwrap();
        assert_eq!(
            lookup_bash(&conn, "s1", "cat f.ts", "")
                .unwrap()
                .unwrap()
                .stub_count,
            1
        );
        let stats = bash_stats_for(&conn).unwrap();
        assert_eq!(stats.commands_tracked, 1);
        assert_eq!(stats.total_stubs, 1);
        assert_eq!(stats.bytes_saved, 3);
    })
}

#[test]
fn content_round_trip_and_conflict_keeps_first_path() {
    crate::test_process::run_test(None, || {
        let _guard = CONTENT_ENV_LOCK.lock().unwrap();
        let dir = unique_temp_dir("content-roundtrip");
        env::set_var("SCOUT_CONTENT_DB", dir.join("content.db"));
        let conn = open_content_store().unwrap();
        assert!(lookup_content(&conn, "s", "dup", "").unwrap().is_none());
        record_content(
            &conn,
            &RecordContent {
                session_id: "s",
                agent_id: "",
                sha256: "dup",
                root: "/r1",
                rel_path: "first.ts",
                size: 10,
                lines: 1,
            },
        )
        .unwrap();
        record_content(
            &conn,
            &RecordContent {
                session_id: "s",
                agent_id: "",
                sha256: "dup",
                root: "/r2",
                rel_path: "second.ts",
                size: 10,
                lines: 1,
            },
        )
        .unwrap();
        let hit = lookup_content(&conn, "s", "dup", "").unwrap().unwrap();
        assert_eq!(hit.rel_path, "first.ts");
        assert_eq!(hit.root, "/r1");
        bump_content_stub(&conn, "s", "dup", "").unwrap();
        let stats = content_stats_for(&conn).unwrap();
        assert_eq!(stats.distinct_contents, 1);
        assert_eq!(stats.total_stubs, 1);
        env::remove_var("SCOUT_CONTENT_DB");
    })
}

#[test]
fn content_db_path_uses_runtime_home_and_honours_override() {
    crate::test_process::run_test(None, || {
        let _guard = CONTENT_ENV_LOCK.lock().unwrap();
        let old_home = env::var_os("HOME");
        let old_override = env::var_os("SCOUT_CONTENT_DB");
        let dir = unique_temp_dir("content-path");
        let target = dir.join("content.db");

        env::remove_var("SCOUT_CONTENT_DB");
        env::set_var("HOME", &dir);
        assert_eq!(content_db_path(), dir.join(".claude/scout/content.db"));

        env::set_var("SCOUT_CONTENT_DB", &target);
        assert_eq!(content_db_path(), target);

        match old_override {
            Some(value) => env::set_var("SCOUT_CONTENT_DB", value),
            None => env::remove_var("SCOUT_CONTENT_DB"),
        }
        match old_home {
            Some(value) => env::set_var("HOME", value),
            None => env::remove_var("HOME"),
        }
    })
}

#[test]
fn prune_by_session_and_by_age() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "a.ts",
                sha256: "abc",
                size: 3,
                mtime: 100,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s2",
                agent_id: "",
                rel_path: "b.ts",
                sha256: "def",
                size: 3,
                mtime: 100,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        let deleted = prune(&conn, None, Some("s1")).unwrap();
        assert_eq!(deleted, 1);
        assert!(lookup_read(&conn, "s1", "a.ts", "").unwrap().is_none());
        assert!(lookup_read(&conn, "s2", "b.ts", "").unwrap().is_some());

        // olderThanDays with a cutoff before any row's timestamp deletes nothing.
        let deleted = prune(&conn, Some(9999.0), None).unwrap();
        assert_eq!(deleted, 0);
        // A negative window (cutoff in the future) deletes everything remaining.
        let deleted = prune(&conn, Some(-1.0), None).unwrap();
        assert_eq!(deleted, 1);
    })
}

#[test]
fn session_ids_by_prefix_matches() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "abc123",
                agent_id: "",
                rel_path: "a.ts",
                sha256: "x",
                size: 1,
                mtime: 1,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "abcxyz",
                agent_id: "",
                rel_path: "b.ts",
                sha256: "y",
                size: 1,
                mtime: 1,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "zzz999",
                agent_id: "",
                rel_path: "c.ts",
                sha256: "z",
                size: 1,
                mtime: 1,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        let mut matches = session_ids_by_prefix(&conn, "abc").unwrap();
        matches.sort();
        assert_eq!(matches, vec!["abc123".to_string(), "abcxyz".to_string()]);
    })
}

#[test]
fn top_stubbed_orders_by_stub_count_desc_then_path() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "a.ts",
                sha256: "x",
                size: 1,
                mtime: 1,
                lines: 5,
                delivered: true,
            },
        )
        .unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "b.ts",
                sha256: "y",
                size: 1,
                mtime: 1,
                lines: 5,
                delivered: true,
            },
        )
        .unwrap();
        bump_stub(&conn, "s1", "a.ts", "").unwrap();
        bump_stub(&conn, "s1", "b.ts", "").unwrap();
        bump_stub(&conn, "s1", "b.ts", "").unwrap();
        let top = top_stubbed(&conn, 10).unwrap();
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].rel_path, "b.ts");
        assert_eq!(top[0].stub_count, 2);
        assert_eq!(top[1].rel_path, "a.ts");
    })
}

#[test]
fn path_breakdown_excludes_rows_with_no_reads() {
    crate::test_process::run_test(None, || {
        let root = repo();
        let conn = open_store(&root).unwrap();
        // record_spend gives read_count=1 immediately, so no zero-read row
        // is producible through the public write API alone -- insert a raw
        // shell row directly to prove the WHERE clause excludes it.
        conn.execute(
        "INSERT INTO reads (session_id, agent_id, rel_path, sha256, size, mtime, first_seen_ts, lines, stub_count, read_count, bytes_delivered)
         VALUES ('s1', '', 'inert.ts', '', 0, 0, 1, 0, 0, 0, 0)",
        [],
    )
    .unwrap();
        record_fresh(
            &conn,
            &RecordFresh {
                session_id: "s1",
                agent_id: "",
                rel_path: "active.ts",
                sha256: "abc",
                size: 1,
                mtime: 1,
                lines: 1,
                delivered: true,
            },
        )
        .unwrap();
        let rows = path_breakdown(&conn).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].rel_path, "active.ts");
    })
}

#[derive(Default)]
struct BootstrapFault {
    stage: &'static str,
    code: i32,
    remaining: usize,
    visits: Vec<&'static str>,
}

thread_local! {
    static BOOTSTRAP_FAULT: std::cell::RefCell<BootstrapFault> = std::cell::RefCell::default();
}

struct BootstrapFaultGuard(BootstrapFault);

impl BootstrapFaultGuard {
    fn install(stage: &'static str, code: i32, remaining: usize) -> Self {
        Self(BOOTSTRAP_FAULT.with(|slot| {
            slot.replace(BootstrapFault {
                stage,
                code,
                remaining,
                visits: Vec::new(),
            })
        }))
    }

    fn visits(&self) -> Vec<&'static str> {
        BOOTSTRAP_FAULT.with(|slot| slot.borrow().visits.clone())
    }
}

impl Drop for BootstrapFaultGuard {
    fn drop(&mut self) {
        BOOTSTRAP_FAULT.with(|slot| slot.replace(std::mem::take(&mut self.0)));
    }
}

pub(super) fn bootstrap_checkpoint(stage: &'static str) -> rusqlite::Result<()> {
    BOOTSTRAP_FAULT.with(|slot| {
        let mut fault = slot.borrow_mut();
        if fault.stage.is_empty() {
            return Ok(());
        }
        fault.visits.push(stage);
        if stage == fault.stage && fault.remaining > 0 {
            fault.remaining -= 1;
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(fault.code),
                Some(format!("{stage} failure {}", fault.visits.len())),
            ));
        }
        Ok(())
    })
}

const BOOTSTRAP_STAGES: [&str; 6] = ["attempt", "open", "wal", "timeout", "reads", "bash_reads"];

fn assert_bootstrap_schema(conn: &Connection) {
    assert_eq!(columns(conn, "reads").unwrap(), READS_COLS);
    assert_eq!(columns(conn, "bash_reads").unwrap(), BASH_COLS);
    for (table, schema) in [("reads", READS_SCHEMA), ("bash_reads", BASH_SCHEMA)] {
        let actual: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name = ?",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(actual, format!("CREATE TABLE {table} {schema}"));
    }
    let wal: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    let timeout: u32 = conn
        .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
        .unwrap();
    assert_eq!(wal, "wal");
    assert_eq!(timeout, 5000);
    conn.execute_batch("BEGIN; INSERT INTO bash_reads (session_id, cache_key, sha256, size, lines, first_seen_ts) VALUES ('usable', 'key', 'digest', 1, 1, 1); ROLLBACK;").unwrap();
}

#[test]
fn cache_open_ac_1_restarts_complete_bootstrap_at_each_boundary() {
    crate::test_process::run_test(None, || {
        for code in [5, 6] {
            for (index, stage) in BOOTSTRAP_STAGES.iter().enumerate() {
                let root = repo();
                let fault = BootstrapFaultGuard::install(stage, code, 1);
                let conn = open_store(&root).unwrap();
                let mut expected = BOOTSTRAP_STAGES[..=index].to_vec();
                expected.extend(BOOTSTRAP_STAGES);
                assert_eq!(fault.visits(), expected, "{stage}, code {code}");
                assert_bootstrap_schema(&conn);
            }
        }
    })
}

#[test]
fn cache_open_ac_1_completes_either_partial_schema_without_erasing_rows() {
    crate::test_process::run_test(None, || {
        for (table, schema, insert) in [
            ("reads", READS_SCHEMA, "INSERT INTO reads (session_id, rel_path, sha256, size, mtime, first_seen_ts, lines) VALUES ('sentinel', 'file', 'digest', 1, 1, 1, 1)"),
            ("bash_reads", BASH_SCHEMA, "INSERT INTO bash_reads (session_id, cache_key, sha256, size, lines, first_seen_ts) VALUES ('sentinel', 'key', 'digest', 1, 1, 1)"),
        ] {
            let root = repo();
            let partial = Connection::open(root.join(".scout/cache.db")).unwrap();
            partial.execute_batch(&format!("CREATE TABLE {table} {schema}; {insert};")).unwrap();
            drop(partial);
            let conn = open_store(&root).unwrap();
            assert_bootstrap_schema(&conn);
            let count: u32 = conn.query_row(&format!("SELECT count(*) FROM {table} WHERE session_id = 'sentinel'"), [], |r| r.get(0)).unwrap();
            assert_eq!(count, 1);
        }
    })
}

#[test]
fn cache_open_ac_4_bounds_busy_and_locked_and_preserves_last_error() {
    crate::test_process::run_test(None, || {
        for code in [5, 6] {
            for (index, stage) in BOOTSTRAP_STAGES.iter().enumerate() {
                let root = repo();
                let fault = BootstrapFaultGuard::install(stage, code, usize::MAX);
                let error = open_store(&root).unwrap_err();
                let expected = BOOTSTRAP_STAGES[..=index].repeat(5);
                assert_eq!(fault.visits(), expected);
                match error {
                    StoreOpenError::Sqlite(rusqlite::Error::SqliteFailure(error, message)) => {
                        assert_eq!(error.extended_code, code);
                        assert_eq!(message, Some(format!("{stage} failure {}", expected.len())));
                    }
                    other => panic!("unexpected error: {other:?}"),
                }
            }
        }
    })
}

#[test]
fn cache_open_ac_4_non_busy_errors_return_on_first_attempt() {
    crate::test_process::run_test(None, || {
        for (index, stage) in BOOTSTRAP_STAGES.iter().enumerate() {
            let root = repo();
            let fault = BootstrapFaultGuard::install(stage, 1, usize::MAX);
            let error = open_store(&root).unwrap_err();
            assert_eq!(fault.visits(), BOOTSTRAP_STAGES[..=index]);
            assert!(
                matches!(error, StoreOpenError::Sqlite(rusqlite::Error::SqliteFailure(error, _)) if error.extended_code == 1)
            );
        }
    })
}
