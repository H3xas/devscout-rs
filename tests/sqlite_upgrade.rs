//! Historical `SQLite` file compatibility.

mod test_process;

use devscout_rs::store;
use rusqlite::{types::ValueRef, Connection};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const READ_PATH: &str = "src/shared café.rs";
const BASH_KEY: &str = "printf 'hello world'";
const TABLES: [&str; 3] = ["reads", "bash_reads", "content"];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/sqlite-upgrade")
}

fn verify_digests() {
    verify_digests_at(
        &fixtures(),
        include_str!("../fixtures/sqlite-upgrade/SHA256SUMS"),
    );
}

fn verify_digests_at(root: &Path, manifest: &str) {
    let expected_paths = [
        "v0.10.0/cache.db",
        "v0.10.0/content.db",
        "early-0.11.0/cache.db",
        "early-0.11.0/content.db",
    ];
    let lines: Vec<_> = manifest.lines().collect();
    assert_eq!(lines.len(), expected_paths.len());
    for (line, path) in lines.into_iter().zip(expected_paths) {
        let (digest, listed_path) = line.split_once("  ").unwrap();
        assert_eq!(listed_path, path);
        assert_eq!(digest.len(), 64);
        let actual = Sha256::digest(std::fs::read(root.join(path)).unwrap());
        let hex: String = actual.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, digest, "{path}");
    }
}

fn rows(conn: &Connection, sql: &str) -> Vec<Value> {
    let mut stmt = conn.prepare(sql).unwrap();
    let columns = stmt.column_count();
    stmt.query_map([], |r| {
        Ok(Value::Array(
            (0..columns)
                .map(|i| match r.get_ref(i).unwrap() {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Text(s) => json!(std::str::from_utf8(s).unwrap()),
                    other => panic!("unexpected fixture value: {other:?}"),
                })
                .collect(),
        ))
    })
    .unwrap()
    .collect::<Result<_, _>>()
    .unwrap()
}

fn inventory(conn: &Connection, table: &str) -> Vec<Value> {
    rows(
        conn,
        &format!("SELECT * FROM {table} ORDER BY session_id, agent_id, 3"),
    )
}

fn schema(conn: &Connection) -> Vec<Value> {
    rows(
        conn,
        "SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name",
    )
}

fn expected_rows(table: &str, offset: i64) -> Vec<Value> {
    let hash = if offset == 0 { "a" } else { "b" }.repeat(64);
    let mut result = Vec::new();
    for (session, agent, i) in [
        ("session-one", "", 3),
        ("session-one", "agent-a", 0),
        ("session-one", "agent-b", 1),
        ("session-two", "agent-a", 2),
    ] {
        let size = 40 + offset + i;
        let first = 1_700_000_000_000_i64 + offset + i;
        result.push(match table {
            "reads" => json!([
                session,
                agent,
                READ_PATH,
                hash,
                size,
                123_456 + offset + i,
                first,
                7 + i,
                i,
                first + 100,
                i + 1,
                if i % 2 == 0 { size * (i + 1) } else { 0 }
            ]),
            "bash_reads" => json!([
                session,
                agent,
                BASH_KEY,
                hash,
                size,
                7 + i,
                i,
                first,
                first + 100
            ]),
            "content" => json!([
                session,
                agent,
                hash,
                "invented-repo",
                READ_PATH,
                size,
                7 + i,
                i,
                first,
                first + 100
            ]),
            _ => panic!("unknown fixture table"),
        });
    }
    result
}

fn assert_settings(conn: &Connection) {
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    let timeout: i64 = conn
        .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
        .unwrap();
    assert_eq!((mode.as_str(), timeout), ("wal", 5000));
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(integrity, "ok");
}

fn assert_lookups(cache: &Connection, content: &Connection, offset: i64) {
    let hash = if offset == 0 { "a" } else { "b" }.repeat(64);
    for (session, agent, i) in [
        ("session-one", "agent-a", 0),
        ("session-one", "agent-b", 1),
        ("session-two", "agent-a", 2),
        ("session-one", "", 3),
    ] {
        for row in [
            store::lookup_read(cache, session, READ_PATH, agent)
                .unwrap()
                .unwrap(),
            store::lookup_bash(cache, session, BASH_KEY, agent)
                .unwrap()
                .unwrap(),
        ] {
            assert_eq!(
                (row.sha256, row.lines, row.stub_count),
                (hash.clone(), 7 + i, i)
            );
        }
        let row = store::lookup_content(content, session, &hash, agent)
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                row.session_id.as_str(),
                row.agent_id.as_str(),
                row.sha256.as_str(),
                row.root.as_str(),
                row.rel_path.as_str(),
                row.size,
                row.lines,
                row.stub_count
            ),
            (
                session,
                agent,
                hash.as_str(),
                "invented-repo",
                READ_PATH,
                40 + offset + i,
                7 + i,
                i
            )
        );
    }
    for (session, agent) in [("missing", "agent-a"), ("session-one", "missing")] {
        assert!(store::lookup_read(cache, session, READ_PATH, agent)
            .unwrap()
            .is_none());
        assert!(store::lookup_bash(cache, session, BASH_KEY, agent)
            .unwrap()
            .is_none());
        assert!(store::lookup_content(content, session, &hash, agent)
            .unwrap()
            .is_none());
    }
}

fn check_old_files(root: &Path, offset: i64, mutate: bool) {
    let open = || {
        (
            store::open_store(root).unwrap(),
            store::open_content_store().unwrap(),
        )
    };
    let schemas = [root.join(".scout/cache.db"), store::content_db_path()].map(|p| {
        let original =
            Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        schema(&original)
    });
    let (cache, content) = open();
    assert_eq!([schema(&cache), schema(&content)], schemas);
    assert_eq!(
        rows(
            &cache,
            "SELECT name FROM sqlite_master WHERE type='table' ORDER BY name"
        ),
        vec![json!(["bash_reads"]), json!(["reads"])]
    );
    assert_eq!(
        rows(
            &content,
            "SELECT name FROM sqlite_master WHERE type='table' ORDER BY name"
        ),
        vec![json!(["content"])]
    );
    for conn in [&cache, &content] {
        assert_settings(conn);
    }
    for table in TABLES {
        let conn = if table == "content" { &content } else { &cache };
        assert_eq!(
            inventory(conn, table),
            expected_rows(table, offset),
            "{table}"
        );
    }
    assert_lookups(&cache, &content, offset);
    let expected = if mutate {
        round_trip(&cache, &content, offset)
    } else {
        TABLES.map(|t| expected_rows(t, offset))
    };
    drop((cache, content));
    for _ in 0..2 {
        let (cache, content) = open();
        assert_eq!([schema(&cache), schema(&content)], schemas);
        for (i, table) in TABLES.into_iter().enumerate() {
            let conn = if table == "content" { &content } else { &cache };
            assert_settings(conn);
            assert_eq!(inventory(conn, table), expected[i], "reopened {table}");
        }
        if !mutate {
            assert_lookups(&cache, &content, offset);
        } else {
            assert_updated_lookups(&cache, &content, offset);
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn round_trip(cache: &Connection, content: &Connection, offset: i64) -> [Vec<Value>; 3] {
    let before = now_ms();
    let hash = if offset == 0 { "a" } else { "b" }.repeat(64);
    for key in [READ_PATH, "new row ' café.rs"] {
        store::record_fresh(
            cache,
            &store::RecordFresh {
                session_id: "session-one",
                agent_id: "agent-a",
                rel_path: key,
                sha256: "new-read-hash",
                size: 99,
                mtime: 987_654,
                lines: 11,
                delivered: true,
            },
        )
        .unwrap();
        store::bump_stub(cache, "session-one", key, "agent-a").unwrap();
    }
    for key in [BASH_KEY, "new command"] {
        store::record_bash_fresh(
            cache,
            &store::RecordBashFresh {
                session_id: "session-one",
                agent_id: "agent-a",
                cache_key: key,
                sha256: "new-bash-hash",
                size: 88,
                lines: 12,
            },
        )
        .unwrap();
        store::bump_bash_stub(cache, "session-one", key, "agent-a").unwrap();
    }
    for digest in [hash.as_str(), "new-content-hash"] {
        store::record_content(
            content,
            &store::RecordContent {
                session_id: "session-one",
                agent_id: "agent-a",
                sha256: digest,
                root: "new-repo",
                rel_path: "new-content.rs",
                size: 77,
                lines: 13,
            },
        )
        .unwrap();
        store::bump_content_stub(content, "session-one", digest, "agent-a").unwrap();
    }
    let after = now_ms();
    let result = TABLES.map(|t| inventory(if t == "content" { content } else { cache }, t));
    for (table, actual) in TABLES.into_iter().zip(&result) {
        let mut unaffected = expected_rows(table, offset);
        unaffected.remove(1);
        let mut changed = Vec::new();
        for row in actual {
            if row[0] != "session-one" || row[1] != "agent-a" {
                continue;
            }
            let mut row = row.clone();
            let (first_index, last_index) = match table {
                "reads" => (6, 9),
                "bash_reads" => (7, 8),
                _ => (8, 9),
            };
            let first = row[first_index].as_i64().unwrap();
            let last = row[last_index].as_i64().unwrap();
            assert!((before..=after).contains(&last));
            let old_key = match table {
                "reads" => READ_PATH,
                "bash_reads" => BASH_KEY,
                _ => hash.as_str(),
            };
            let old = row[2] == old_key;
            if old {
                assert_eq!(first, 1_700_000_000_000 + offset);
            } else {
                assert!((before..=after).contains(&first));
            }
            row[first_index] = json!(if old { first } else { 0 });
            row[last_index] = json!(0);
            changed.push(row);
        }
        let first = 1_700_000_000_000_i64 + offset;
        let mut expected = match table {
            "reads" => vec![
                json!([
                    "session-one",
                    "agent-a",
                    READ_PATH,
                    "new-read-hash",
                    99,
                    987654,
                    first,
                    11,
                    1,
                    0,
                    3,
                    139 + offset
                ]),
                json!([
                    "session-one",
                    "agent-a",
                    "new row ' café.rs",
                    "new-read-hash",
                    99,
                    987654,
                    0,
                    11,
                    1,
                    0,
                    2,
                    99
                ]),
            ],
            "bash_reads" => vec![
                json!([
                    "session-one",
                    "agent-a",
                    BASH_KEY,
                    "new-bash-hash",
                    88,
                    12,
                    1,
                    first,
                    0
                ]),
                json!([
                    "session-one",
                    "agent-a",
                    "new command",
                    "new-bash-hash",
                    88,
                    12,
                    1,
                    0,
                    0
                ]),
            ],
            _ => vec![
                json!([
                    "session-one",
                    "agent-a",
                    hash,
                    "invented-repo",
                    READ_PATH,
                    40 + offset,
                    7,
                    1,
                    first,
                    0
                ]),
                json!([
                    "session-one",
                    "agent-a",
                    "new-content-hash",
                    "new-repo",
                    "new-content.rs",
                    77,
                    13,
                    1,
                    0,
                    0
                ]),
            ],
        };
        expected.sort_by_key(|v| v[2].as_str().unwrap().to_owned());
        assert_eq!(changed, expected, "changed {table}");
        let retained: Vec<_> = actual
            .iter()
            .filter(|r| r[0] != "session-one" || r[1] != "agent-a")
            .cloned()
            .collect();
        assert_eq!(retained, unaffected, "unaffected {table}");
        assert_eq!(actual.len(), 5);
    }
    assert_updated_lookups(cache, content, offset);
    result
}

fn assert_updated_lookups(cache: &Connection, content: &Connection, offset: i64) {
    let hash = if offset == 0 { "a" } else { "b" }.repeat(64);
    for key in [READ_PATH, "new row ' café.rs"] {
        let row = store::lookup_read(cache, "session-one", key, "agent-a")
            .unwrap()
            .unwrap();
        assert_eq!(
            (row.sha256.as_str(), row.lines, row.stub_count),
            ("new-read-hash", 11, 1)
        );
    }
    for key in [BASH_KEY, "new command"] {
        let row = store::lookup_bash(cache, "session-one", key, "agent-a")
            .unwrap()
            .unwrap();
        assert_eq!(
            (row.sha256.as_str(), row.lines, row.stub_count),
            ("new-bash-hash", 12, 1)
        );
    }
    let old = store::lookup_content(content, "session-one", &hash, "agent-a")
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            old.root.as_str(),
            old.rel_path.as_str(),
            old.size,
            old.stub_count
        ),
        ("invented-repo", READ_PATH, 40 + offset, 1)
    );
    let new = store::lookup_content(content, "session-one", "new-content-hash", "agent-a")
        .unwrap()
        .unwrap();
    assert_eq!(
        (new.root.as_str(), new.size, new.lines, new.stub_count),
        ("new-repo", 77, 13, 1)
    );
    for (session, agent) in [
        ("session-one", "agent-b"),
        ("session-two", "agent-a"),
        ("session-one", ""),
    ] {
        assert!(
            store::lookup_read(cache, session, "new row ' café.rs", agent)
                .unwrap()
                .is_none()
        );
        assert!(store::lookup_bash(cache, session, "new command", agent)
            .unwrap()
            .is_none());
        assert!(
            store::lookup_content(content, session, "new-content-hash", agent)
                .unwrap()
                .is_none()
        );
    }
}

fn run_isolated(test_name: &str, mutate: bool) {
    if let Ok(offset) = std::env::var("SQLITE_UPGRADE_CHILD") {
        check_old_files(
            &std::env::current_dir().unwrap(),
            offset.parse().unwrap(),
            mutate,
        );
        return;
    }
    verify_digests();
    for (label, offset) in [("v0.10.0", 0), ("early-0.11.0", 1000)] {
        let root = test_process::fresh_dir("sqlite-upgrade café");
        std::fs::create_dir(root.join(".scout")).unwrap();
        let home = root.join("home");
        std::fs::create_dir(&home).unwrap();
        std::fs::copy(
            fixtures().join(label).join("cache.db"),
            root.join(".scout/cache.db"),
        )
        .unwrap();
        std::fs::copy(
            fixtures().join(label).join("content.db"),
            home.join("content.db"),
        )
        .unwrap();
        let child = test_process::clean_command(std::env::current_exe().unwrap())
            .args(["--exact", test_name, "--nocapture"])
            .current_dir(&root)
            .env("SQLITE_UPGRADE_CHILD", offset.to_string())
            .env("HOME", &home)
            .env("SCOUT_REGISTRY", home.join("registry.json"))
            .env("SCOUT_CONTENT_DB", home.join("content.db"))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let output = test_process::wait_with_output_deadline(child, Duration::from_secs(30));
        assert!(output.status.success(), "{label}: {output:?}");
    }
    verify_digests();
}

#[test]
fn sqlite_upgrade_ac_2_old_writer_files_preserve_complete_rows() {
    crate::test_process::run_test(None, || {
        run_isolated(
            "sqlite_upgrade_ac_2_old_writer_files_preserve_complete_rows",
            false,
        );
    })
}

#[test]
fn sqlite_upgrade_ac_2_digest_check_rejects_changed_missing_and_mislisted_files() {
    crate::test_process::run_test(None, || {
        let root = test_process::fresh_dir("sqlite-upgrade-digest");
        let manifest = include_str!("../fixtures/sqlite-upgrade/SHA256SUMS");
        for label in ["v0.10.0", "early-0.11.0"] {
            std::fs::create_dir(root.join(label)).unwrap();
            for name in ["cache.db", "content.db"] {
                std::fs::copy(
                    fixtures().join(label).join(name),
                    root.join(label).join(name),
                )
                .unwrap();
            }
        }
        verify_digests_at(&root, manifest);
        for malformed in [
            manifest.replacen("v0.10.0/cache.db", "../cache.db", 1),
            manifest.lines().take(3).collect::<Vec<_>>().join("\n"),
            format!("{manifest}{manifest}"),
            manifest.replacen("  ", " ", 1),
        ] {
            assert!(std::panic::catch_unwind(|| verify_digests_at(&root, &malformed)).is_err());
        }
        let path = root.join("v0.10.0/cache.db");
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[0] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        assert!(std::panic::catch_unwind(|| verify_digests_at(&root, manifest)).is_err());
        std::fs::remove_file(path).unwrap();
        assert!(std::panic::catch_unwind(|| verify_digests_at(&root, manifest)).is_err());
        verify_digests();
    })
}

#[test]
fn sqlite_upgrade_ac_3_old_writer_files_round_trip() {
    crate::test_process::run_test(None, || {
        run_isolated("sqlite_upgrade_ac_3_old_writer_files_round_trip", true);
    })
}
