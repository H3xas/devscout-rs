// sqlite: read-cache, bash-cache, content dedup. rusqlite `bundled`, WAL +
// busy_timeout on every connection, short explicit transactions, safe under a
// concurrently writing hook process.
//
// SQL text (including the three CREATE TABLE schema strings) is kept stable and
// explicit so a database's on-disk schema is fully determined by this file.
//
// Busy handling: `with_busy_retry` is a second, independent retry layer above
// the busy_timeout pragma, for the window sustained multi-writer contention can
// still miss (a hook process and this process writing the same live cache.db /
// content.db). Bounded attempts, small linear backoff, retries only
// SQLITE_BUSY/SQLITE_LOCKED, rethrows the last error unchanged on exhaustion,
// any other error rethrown immediately. The `prune()` DELETE and the one-time
// `add_agent_scope` migration are deliberately NOT wrapped.

use std::env;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, ErrorCode, OptionalExtension};

use crate::repo;

mod guard;
mod open_error;
pub use open_error::{StoreAdmissionError, StoreOpenError};

// ---------------------------------------------------------------------------
// Schema strings -- exact text (including whitespace) matters. SQLite stores
// this verbatim as `sqlite_master.sql`'s text for a `CREATE TABLE <name>
// <schema>` statement (SQLite drops `IF NOT EXISTS` from the stored text but
// keeps everything else character-for-character), so the stored schema is fully
// determined by these constants.
// ---------------------------------------------------------------------------

const READS_SCHEMA: &str = "(
      session_id   TEXT NOT NULL,
      agent_id     TEXT NOT NULL DEFAULT '',
      rel_path     TEXT NOT NULL,
      sha256       TEXT NOT NULL,
      size         INTEGER NOT NULL,
      mtime        INTEGER NOT NULL,
      first_seen_ts INTEGER NOT NULL,
      lines        INTEGER NOT NULL,
      stub_count   INTEGER NOT NULL DEFAULT 0,
      last_read_ts INTEGER,
      read_count      INTEGER NOT NULL DEFAULT 0,
      bytes_delivered INTEGER NOT NULL DEFAULT 0,
      PRIMARY KEY (session_id, agent_id, rel_path)
    )";

const BASH_SCHEMA: &str = "(
      session_id   TEXT NOT NULL,
      agent_id     TEXT NOT NULL DEFAULT '',
      cache_key    TEXT NOT NULL,
      sha256       TEXT NOT NULL,
      size         INTEGER NOT NULL,
      lines        INTEGER NOT NULL,
      stub_count   INTEGER NOT NULL DEFAULT 0,
      first_seen_ts INTEGER NOT NULL,
      last_read_ts INTEGER,
      PRIMARY KEY (session_id, agent_id, cache_key)
    )";

const CONTENT_SCHEMA: &str = "(
      session_id    TEXT NOT NULL,
      agent_id      TEXT NOT NULL DEFAULT '',
      sha256        TEXT NOT NULL,
      root          TEXT NOT NULL,
      rel_path      TEXT NOT NULL,
      size          INTEGER NOT NULL,
      lines         INTEGER NOT NULL,
      stub_count    INTEGER NOT NULL DEFAULT 0,
      first_seen_ts INTEGER NOT NULL,
      last_read_ts  INTEGER,
      PRIMARY KEY (session_id, agent_id, sha256)
    )";

const READS_COLS: [&str; 12] = [
    "session_id",
    "agent_id",
    "rel_path",
    "sha256",
    "size",
    "mtime",
    "first_seen_ts",
    "lines",
    "stub_count",
    "last_read_ts",
    "read_count",
    "bytes_delivered",
];

const BASH_COLS: [&str; 9] = [
    "session_id",
    "agent_id",
    "cache_key",
    "sha256",
    "size",
    "lines",
    "stub_count",
    "first_seen_ts",
    "last_read_ts",
];

const CONTENT_COLS: [&str; 10] = [
    "session_id",
    "agent_id",
    "sha256",
    "root",
    "rel_path",
    "size",
    "lines",
    "stub_count",
    "first_seen_ts",
    "last_read_ts",
];

// ---------------------------------------------------------------------------
// Busy retry
// ---------------------------------------------------------------------------

// True only for sqlite's busy/locked condition, surfaced by rusqlite as
// `ErrorCode::DatabaseBusy` / `ErrorCode::DatabaseLocked` on a `SqliteFailure`.
fn is_busy_error(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(ffi_err, _)
            if matches!(ffi_err.code, ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
    )
}

/// Runs `f`, retrying only a busy/locked error: bounded `attempts`, linear
/// backoff (`backoff_ms * (attempt + 1)`, no sleep after the last attempt). Any
/// other error propagates immediately; exhausting attempts propagates the LAST
/// busy error unchanged (not a new "gave up" error), so a caller that treats a
/// store error as "skip caching" always sees the underlying error shape.
pub fn with_busy_retry_opts<T, F>(attempts: u32, backoff_ms: u64, f: F) -> rusqlite::Result<T>
where
    F: Fn() -> rusqlite::Result<T>,
{
    let mut last_err: Option<rusqlite::Error> = None;
    for attempt in 0..attempts {
        match f() {
            Ok(v) => return Ok(v),
            Err(e) => {
                if !is_busy_error(&e) {
                    return Err(e);
                }
                if attempt < attempts - 1 {
                    thread::sleep(Duration::from_millis(backoff_ms * u64::from(attempt + 1)));
                }
                last_err = Some(e);
            }
        }
    }
    Err(last_err.expect("attempts > 0 guarantees at least one iteration"))
}

/// `with_busy_retry_opts` with the default policy (5 attempts, 10ms backoff).
/// Used by cache bootstrap and the write paths below.
pub fn with_busy_retry<T, F>(f: F) -> rusqlite::Result<T>
where
    F: Fn() -> rusqlite::Result<T>,
{
    with_busy_retry_opts(5, 10, f)
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

// Milliseconds since the Unix epoch.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// `PRAGMA table_info(table)`'s column names, in table-definition order. Column
// 1 of `table_info`'s row shape is `name` (0=cid, 1=name, 2=type, 3=notnull,
// 4=dflt_value, 5=pk).
fn columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let sql = format!("PRAGMA table_info({table})");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
    rows.collect()
}

// One-time rebuild of a pre-agent-scope table (SQLite cannot ALTER a primary
// key). No-op once `agent_id` is already a column, which is always true for a
// table created fresh via the `*_SCHEMA` constants above -- this only fires on a
// pre-migration fixture. Existing rows predate agent scoping and therefore
// belong to the main thread (`agent_id ''`). Deliberately NOT wrapped in
// `with_busy_retry`: a one-time migration, not the hot write path.
fn add_agent_scope(
    conn: &Connection,
    table: &str,
    schema: &str,
    cols: &[&str],
) -> rusqlite::Result<()> {
    if columns(conn, table)?.iter().any(|c| c == "agent_id") {
        return Ok(());
    }
    let tmp = format!("{table}_agent_scoped");
    let target = cols.join(", ");
    let source = cols
        .iter()
        .map(|c| {
            if *c == "agent_id" {
                "''".to_string()
            } else {
                (*c).to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "BEGIN;\nCREATE TABLE {tmp} {schema};\nINSERT INTO {tmp} ({target}) SELECT {source} FROM {table};\nDROP TABLE {table};\nALTER TABLE {tmp} RENAME TO {table};\nCOMMIT;"
    );
    conn.execute_batch(&sql)
}

// ---------------------------------------------------------------------------
// cache.db -- reads + bash_reads
// ---------------------------------------------------------------------------

/// Opens (creating on first use) `<root>/.scout/cache.db`, applies the WAL +
/// busy_timeout=5000 pragmas (load-bearing for concurrent writers), creates
/// `reads`/`bash_reads` if absent, and runs every standing migration
/// (last_read_ts backfill, read_count/bytes_delivered backfill, agent-scope
/// rebuild) idempotently. A freshly created database never takes any migration
/// branch -- the `CREATE TABLE` already has every column the migrations would
/// otherwise add.
///
/// Repository-tracked stores, named sidecars and symlink components
/// are refused before any `SQLite` operation.
pub fn open_store(root: &Path) -> Result<Connection, StoreOpenError> {
    let db_path = repo::scout_dir(root).join(crate::layout::CACHE_DB_FILE);
    guard::admit(&db_path)?;
    let conn = with_busy_retry(|| bootstrap_cache(&db_path))?;
    for table in ["reads", "bash_reads"] {
        if !columns(&conn, table)?.iter().any(|c| c == "last_read_ts") {
            conn.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN last_read_ts INTEGER"
            ))?;
        }
    }
    if !columns(&conn, "reads")?.iter().any(|c| c == "read_count") {
        conn.execute_batch("ALTER TABLE reads ADD COLUMN read_count INTEGER NOT NULL DEFAULT 0")?;
        conn.execute_batch(
            "ALTER TABLE reads ADD COLUMN bytes_delivered INTEGER NOT NULL DEFAULT 0",
        )?;
        conn.execute_batch(
            "UPDATE reads SET read_count = 1, bytes_delivered = size WHERE sha256 <> ''",
        )?;
    }
    add_agent_scope(&conn, "reads", READS_SCHEMA, &READS_COLS)?;
    add_agent_scope(&conn, "bash_reads", BASH_SCHEMA, &BASH_COLS)?;
    Ok(conn)
}

fn bootstrap_cache(db_path: &Path) -> rusqlite::Result<Connection> {
    #[cfg(test)]
    tests::bootstrap_checkpoint("attempt")?;
    #[cfg(test)]
    tests::bootstrap_checkpoint("open")?;
    let conn = Connection::open(db_path)?;
    #[cfg(test)]
    tests::bootstrap_checkpoint("wal")?;
    conn.execute_batch("PRAGMA journal_mode = WAL")?;
    #[cfg(test)]
    tests::bootstrap_checkpoint("timeout")?;
    conn.execute_batch("PRAGMA busy_timeout = 5000")?;
    #[cfg(test)]
    tests::bootstrap_checkpoint("reads")?;
    conn.execute_batch(&format!("CREATE TABLE IF NOT EXISTS reads {READS_SCHEMA};"))?;
    #[cfg(test)]
    tests::bootstrap_checkpoint("bash_reads")?;
    conn.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS bash_reads {BASH_SCHEMA};"
    ))?;
    Ok(conn)
}

/// Row shape shared by `lookup_read` and `lookup_bash`: the
/// `SELECT sha256, lines, stub_count FROM ... WHERE ...` result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StubRow {
    /// The sha256 value.
    pub sha256: String,
    /// The lines value.
    pub lines: i64,
    /// The stub count value.
    pub stub_count: i64,
}

/// The cached stub row for a bash command, or `None` if uncached.
pub fn lookup_bash(
    conn: &Connection,
    session_id: &str,
    cache_key: &str,
    agent_id: &str,
) -> rusqlite::Result<Option<StubRow>> {
    conn.query_row(
        "SELECT sha256, lines, stub_count FROM bash_reads WHERE session_id = ? AND agent_id = ? AND cache_key = ?",
        params![session_id, agent_id, cache_key],
        |row| Ok(StubRow { sha256: row.get(0)?, lines: row.get(1)?, stub_count: row.get(2)? }),
    )
    .optional()
}

/// Arguments for `record_bash_fresh`: a freshly cached bash command result.
pub struct RecordBashFresh<'a> {
    /// The session id value.
    pub session_id: &'a str,
    /// The agent id value.
    pub agent_id: &'a str,
    /// The cache key value.
    pub cache_key: &'a str,
    /// The sha256 value.
    pub sha256: &'a str,
    /// The size value.
    pub size: i64,
    /// The lines value.
    pub lines: i64,
}

/// Inserts or replaces the fresh shell-command row described by `p`.
pub fn record_bash_fresh(conn: &Connection, p: &RecordBashFresh) -> rusqlite::Result<()> {
    let now = now_ms();
    with_busy_retry(|| {
        conn.execute(
            "INSERT INTO bash_reads (session_id, agent_id, cache_key, sha256, size, lines, stub_count, first_seen_ts, last_read_ts)
             VALUES (?, ?, ?, ?, ?, ?, 0, ?, ?)
             ON CONFLICT(session_id, agent_id, cache_key) DO UPDATE SET
               sha256 = excluded.sha256, size = excluded.size, lines = excluded.lines,
               stub_count = 0, last_read_ts = excluded.last_read_ts",
            params![p.session_id, p.agent_id, p.cache_key, p.sha256, p.size, p.lines, now, now],
        )?;
        Ok(())
    })
}

/// Records another stubbed (cache-hit) read of a bash command.
pub fn bump_bash_stub(
    conn: &Connection,
    session_id: &str,
    cache_key: &str,
    agent_id: &str,
) -> rusqlite::Result<()> {
    let now = now_ms();
    with_busy_retry(|| {
        conn.execute(
            "UPDATE bash_reads SET stub_count = stub_count + 1, last_read_ts = ? WHERE session_id = ? AND agent_id = ? AND cache_key = ?",
            params![now, session_id, agent_id, cache_key],
        )?;
        Ok(())
    })
}

/// Aggregate bash-cache statistics (`bash_stats_for`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BashStats {
    /// The commands tracked value.
    pub commands_tracked: i64,
    /// The total stubs value.
    pub total_stubs: i64,
    /// The bytes saved value.
    pub bytes_saved: i64,
}

/// Returns aggregate shell-command freshness statistics.
pub fn bash_stats_for(conn: &Connection) -> rusqlite::Result<BashStats> {
    conn.query_row(
        "SELECT COUNT(*) AS n, COALESCE(SUM(stub_count),0) AS stubs, COALESCE(SUM(size*stub_count),0) AS bytes_saved FROM bash_reads",
        [],
        |row| {
            Ok(BashStats {
                commands_tracked: row.get(0)?,
                total_stubs: row.get(1)?,
                bytes_saved: row.get(2)?,
            })
        },
    )
}

/// The cached stub row for a file read, or `None` if uncached.
pub fn lookup_read(
    conn: &Connection,
    session_id: &str,
    rel_path: &str,
    agent_id: &str,
) -> rusqlite::Result<Option<StubRow>> {
    conn.query_row(
        "SELECT sha256, lines, stub_count FROM reads WHERE session_id = ? AND agent_id = ? AND rel_path = ?",
        params![session_id, agent_id, rel_path],
        |row| Ok(StubRow { sha256: row.get(0)?, lines: row.get(1)?, stub_count: row.get(2)? }),
    )
    .optional()
}

/// Arguments for `record_fresh`: a freshly cached file read. `delivered = false`
/// is the cross-repo content-stub caller: bytes never reached the model, so
/// `bytes_delivered` must not move even though the row is written.
pub struct RecordFresh<'a> {
    /// The session id value.
    pub session_id: &'a str,
    /// The agent id value.
    pub agent_id: &'a str,
    /// The rel path value.
    pub rel_path: &'a str,
    /// The sha256 value.
    pub sha256: &'a str,
    /// The size value.
    pub size: i64,
    /// The mtime value.
    pub mtime: i64,
    /// The lines value.
    pub lines: i64,
    /// The delivered value.
    pub delivered: bool,
}

/// Inserts or replaces the fresh file-read row described by `p`.
pub fn record_fresh(conn: &Connection, p: &RecordFresh) -> rusqlite::Result<()> {
    let now = now_ms();
    let bytes_delivered = if p.delivered { p.size } else { 0 };
    with_busy_retry(|| {
        conn.execute(
            "INSERT INTO reads (session_id, agent_id, rel_path, sha256, size, mtime, first_seen_ts, lines, stub_count, last_read_ts, read_count, bytes_delivered)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, 0, ?, 1, ?)
             ON CONFLICT(session_id, agent_id, rel_path) DO UPDATE SET
               sha256 = excluded.sha256, size = excluded.size, mtime = excluded.mtime,
               lines = excluded.lines, stub_count = 0, last_read_ts = excluded.last_read_ts,
               read_count = reads.read_count + 1,
               bytes_delivered = reads.bytes_delivered + excluded.bytes_delivered",
            params![p.session_id, p.agent_id, p.rel_path, p.sha256, p.size, p.mtime, now, p.lines, now, bytes_delivered],
        )?;
        Ok(())
    })
}

/// Arguments for `record_spend`: a partial read where the model paid for the
/// slice but nothing about it may be cached, so the row (on first insert)
/// carries `sha256 ''` -- a value no real digest can equal, so `lookup_read`'s
/// equality check can never treat it as a stub candidate. On conflict, only the
/// spend columns move.
pub struct RecordSpend<'a> {
    /// The session id value.
    pub session_id: &'a str,
    /// The agent id value.
    pub agent_id: &'a str,
    /// The rel path value.
    pub rel_path: &'a str,
    /// The size value.
    pub size: i64,
}

/// Adds a delivered read to an existing file-read row.
pub fn record_spend(conn: &Connection, p: &RecordSpend) -> rusqlite::Result<()> {
    let now = now_ms();
    with_busy_retry(|| {
        conn.execute(
            "INSERT INTO reads (session_id, agent_id, rel_path, sha256, size, mtime, first_seen_ts, lines, stub_count, last_read_ts, read_count, bytes_delivered)
             VALUES (?, ?, ?, '', 0, 0, ?, 0, 0, ?, 1, ?)
             ON CONFLICT(session_id, agent_id, rel_path) DO UPDATE SET
               last_read_ts = excluded.last_read_ts,
               read_count = reads.read_count + 1,
               bytes_delivered = reads.bytes_delivered + excluded.bytes_delivered",
            params![p.session_id, p.agent_id, p.rel_path, now, now, p.size],
        )?;
        Ok(())
    })
}

/// Records another stubbed (cache-hit) read of a file.
pub fn bump_stub(
    conn: &Connection,
    session_id: &str,
    rel_path: &str,
    agent_id: &str,
) -> rusqlite::Result<()> {
    let now = now_ms();
    with_busy_retry(|| {
        conn.execute(
            "UPDATE reads SET stub_count = stub_count + 1, read_count = read_count + 1, last_read_ts = ? WHERE session_id = ? AND agent_id = ? AND rel_path = ?",
            params![now, session_id, agent_id, rel_path],
        )?;
        Ok(())
    })
}

/// One row of the per-(session, agent, path) breakdown `scout report` shapes.
/// Rows with no reads at all (`read_count = 0` AND `stub_count = 0`) are
/// excluded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathBreakdownRow {
    /// The session id value.
    pub session_id: String,
    /// The agent id value.
    pub agent_id: String,
    /// The rel path value.
    pub rel_path: String,
    /// The read count value.
    pub read_count: i64,
    /// The bytes delivered value.
    pub bytes_delivered: i64,
    /// The size value.
    pub size: i64,
    /// The lines value.
    pub lines: i64,
    /// The stub count value.
    pub stub_count: i64,
    /// The first seen ts value.
    pub first_seen_ts: i64,
    /// The last read ts value.
    pub last_read_ts: Option<i64>,
}

/// Returns file-read statistics grouped by session, agent, and path.
pub fn path_breakdown(conn: &Connection) -> rusqlite::Result<Vec<PathBreakdownRow>> {
    let mut stmt = conn.prepare(
        "SELECT session_id, agent_id, rel_path, read_count, bytes_delivered,
                size, lines, stub_count, first_seen_ts, last_read_ts
         FROM reads
         WHERE read_count > 0 OR stub_count > 0
         ORDER BY session_id, agent_id, rel_path",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(PathBreakdownRow {
            session_id: row.get(0)?,
            agent_id: row.get(1)?,
            rel_path: row.get(2)?,
            read_count: row.get(3)?,
            bytes_delivered: row.get(4)?,
            size: row.get(5)?,
            lines: row.get(6)?,
            stub_count: row.get(7)?,
            first_seen_ts: row.get(8)?,
            last_read_ts: row.get(9)?,
        })
    })?;
    rows.collect()
}

/// Aggregate read-cache statistics (`stats_for`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatsFor {
    /// The distinct files value.
    pub distinct_files: i64,
    /// The total stubs value.
    pub total_stubs: i64,
    /// The lines saved value.
    pub lines_saved: i64,
    /// The bytes saved value.
    pub bytes_saved: i64,
}

/// Returns aggregate file-read freshness statistics.
pub fn stats_for(conn: &Connection) -> rusqlite::Result<StatsFor> {
    let distinct_files: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT rel_path) AS n FROM reads",
        [],
        |row| row.get(0),
    )?;
    let total_stubs: i64 = conn.query_row(
        "SELECT COALESCE(SUM(stub_count),0) AS n FROM reads",
        [],
        |row| row.get(0),
    )?;
    let (lines_saved, bytes_saved): (i64, i64) = conn.query_row(
        "SELECT COALESCE(SUM(lines*stub_count),0) AS lines_saved, COALESCE(SUM(size*stub_count),0) AS bytes_saved FROM reads",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(StatsFor {
        distinct_files,
        total_stubs,
        lines_saved,
        bytes_saved,
    })
}

/// Per-session read-cache statistics (`session_stats`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionStatsRow {
    /// The session id value.
    pub session_id: String,
    /// The files value.
    pub files: i64,
    /// The stubs value.
    pub stubs: i64,
    /// The lines saved value.
    pub lines_saved: i64,
    /// The bytes saved value.
    pub bytes_saved: i64,
}

/// Returns file-read statistics grouped by session.
pub fn session_stats(conn: &Connection) -> rusqlite::Result<Vec<SessionStatsRow>> {
    let mut stmt = conn.prepare(
        "SELECT session_id, COUNT(*) AS files, COALESCE(SUM(stub_count),0) AS stubs,
                COALESCE(SUM(lines*stub_count),0) AS lines_saved,
                COALESCE(SUM(size*stub_count),0) AS bytes_saved
         FROM reads GROUP BY session_id ORDER BY stubs DESC, session_id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(SessionStatsRow {
            session_id: row.get(0)?,
            files: row.get(1)?,
            stubs: row.get(2)?,
            lines_saved: row.get(3)?,
            bytes_saved: row.get(4)?,
        })
    })?;
    rows.collect()
}

/// One of the most-stubbed files (`top_stubbed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopStubbedRow {
    /// The rel path value.
    pub rel_path: String,
    /// The session id value.
    pub session_id: String,
    /// The stub count value.
    pub stub_count: i64,
    /// The lines value.
    pub lines: i64,
}

/// Returns at most `n` file-read rows ordered by descending stub count.
pub fn top_stubbed(conn: &Connection, n: i64) -> rusqlite::Result<Vec<TopStubbedRow>> {
    let mut stmt = conn.prepare(
        "SELECT rel_path, session_id, stub_count, lines FROM reads WHERE stub_count > 0 ORDER BY stub_count DESC, rel_path LIMIT ?",
    )?;
    let rows = stmt.query_map(params![n], |row| {
        Ok(TopStubbedRow {
            rel_path: row.get(0)?,
            session_id: row.get(1)?,
            stub_count: row.get(2)?,
            lines: row.get(3)?,
        })
    })?;
    rows.collect()
}

/// Deletes cached read rows. `session_id` takes priority over `older_than_days`
/// when both are given (short-circuits before the age check). Age is
/// `COALESCE(last_read_ts, first_seen_ts)`: legacy rows migrated without
/// `last_read_ts` fall back to their insert time. Deliberately NOT wrapped in
/// `with_busy_retry`.
pub fn prune(
    conn: &Connection,
    older_than_days: Option<f64>,
    session_id: Option<&str>,
) -> rusqlite::Result<usize> {
    if let Some(sid) = session_id {
        return conn.execute("DELETE FROM reads WHERE session_id = ?", params![sid]);
    }
    if let Some(days) = older_than_days {
        let cutoff = now_ms() - (days * 86400.0 * 1000.0) as i64;
        return conn.execute(
            "DELETE FROM reads WHERE COALESCE(last_read_ts, first_seen_ts) < ?",
            params![cutoff],
        );
    }
    Ok(0)
}

/// Distinct session ids whose id starts with `prefix`.
pub fn session_ids_by_prefix(conn: &Connection, prefix: &str) -> rusqlite::Result<Vec<String>> {
    let like = format!("{prefix}%");
    let mut stmt = conn.prepare("SELECT DISTINCT session_id FROM reads WHERE session_id LIKE ?")?;
    let rows = stmt.query_map(params![like], |row| row.get::<_, String>(0))?;
    rows.collect()
}

// ---------------------------------------------------------------------------
// content.db -- cross-repo content-addressed dedup
// ---------------------------------------------------------------------------

/// The content database path: the `SCOUT_CONTENT_DB` env var when set, otherwise
/// `default_content_db_path()`. Only an entirely *unset* var falls back; an
/// explicitly empty value is used verbatim. The fallback is derived at runtime
/// from `$HOME` as `$HOME/.claude/scout/content.db`; when `HOME` is unset it
/// degrades to a bare cwd-relative `content.db`. Set `SCOUT_CONTENT_DB` to pick
/// the path explicitly.
pub fn content_db_path() -> PathBuf {
    match env::var("SCOUT_CONTENT_DB") {
        Ok(v) => PathBuf::from(v),
        Err(_) => default_content_db_path(),
    }
}

fn default_content_db_path() -> PathBuf {
    match env::var("HOME") {
        Ok(home) => PathBuf::from(home)
            .join(crate::layout::AGENT_DIR)
            .join(crate::layout::SCOUT_DIR)
            .join(crate::layout::CONTENT_DB_FILE),
        Err(_) => PathBuf::from(crate::layout::CONTENT_DB_FILE),
    }
}

/// Opens the content database with the same WAL + busy_timeout=5000 treatment
/// and the same one-time agent-scope migration as `open_store`, applied to the
/// single `content` table.
///
/// Admission checks the resolved path’s owning index
/// before any `SQLite` operation.
pub fn open_content_store() -> Result<Connection, StoreOpenError> {
    let path = content_db_path();
    guard::admit(&path)?;
    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA journal_mode = WAL")?;
    conn.execute_batch("PRAGMA busy_timeout = 5000")?;
    conn.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS content {CONTENT_SCHEMA};"
    ))?;
    add_agent_scope(&conn, "content", CONTENT_SCHEMA, &CONTENT_COLS)?;
    Ok(conn)
}

/// A content-dedup row (`lookup_content`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentRow {
    /// The session id value.
    pub session_id: String,
    /// The agent id value.
    pub agent_id: String,
    /// The sha256 value.
    pub sha256: String,
    /// The root value.
    pub root: String,
    /// The rel path value.
    pub rel_path: String,
    /// The size value.
    pub size: i64,
    /// The lines value.
    pub lines: i64,
    /// The stub count value.
    pub stub_count: i64,
}

/// Looks up content freshness for a session, digest, and agent.
pub fn lookup_content(
    conn: &Connection,
    session_id: &str,
    sha256: &str,
    agent_id: &str,
) -> rusqlite::Result<Option<ContentRow>> {
    conn.query_row(
        "SELECT session_id, agent_id, sha256, root, rel_path, size, lines, stub_count FROM content WHERE session_id = ? AND agent_id = ? AND sha256 = ?",
        params![session_id, agent_id, sha256],
        |row| {
            Ok(ContentRow {
                session_id: row.get(0)?,
                agent_id: row.get(1)?,
                sha256: row.get(2)?,
                root: row.get(3)?,
                rel_path: row.get(4)?,
                size: row.get(5)?,
                lines: row.get(6)?,
                stub_count: row.get(7)?,
            })
        },
    )
    .optional()
}

/// Arguments for `record_content`. The first path to carry this content keeps
/// the naming rights: `ON CONFLICT DO NOTHING`.
pub struct RecordContent<'a> {
    /// The session id value.
    pub session_id: &'a str,
    /// The agent id value.
    pub agent_id: &'a str,
    /// The sha256 value.
    pub sha256: &'a str,
    /// The root value.
    pub root: &'a str,
    /// The rel path value.
    pub rel_path: &'a str,
    /// The size value.
    pub size: i64,
    /// The lines value.
    pub lines: i64,
}

/// Inserts or replaces the content-freshness row described by `p`.
pub fn record_content(conn: &Connection, p: &RecordContent) -> rusqlite::Result<()> {
    let now = now_ms();
    with_busy_retry(|| {
        conn.execute(
            "INSERT INTO content (session_id, agent_id, sha256, root, rel_path, size, lines, stub_count, first_seen_ts, last_read_ts)
             VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?)
             ON CONFLICT(session_id, agent_id, sha256) DO NOTHING",
            params![p.session_id, p.agent_id, p.sha256, p.root, p.rel_path, p.size, p.lines, now, now],
        )?;
        Ok(())
    })
}

/// Records another stubbed (cache-hit) read of content by digest.
pub fn bump_content_stub(
    conn: &Connection,
    session_id: &str,
    sha256: &str,
    agent_id: &str,
) -> rusqlite::Result<()> {
    let now = now_ms();
    with_busy_retry(|| {
        conn.execute(
            "UPDATE content SET stub_count = stub_count + 1, last_read_ts = ? WHERE session_id = ? AND agent_id = ? AND sha256 = ?",
            params![now, session_id, agent_id, sha256],
        )?;
        Ok(())
    })
}

/// Aggregate content-dedup statistics (`content_stats_for`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentStats {
    /// The distinct contents value.
    pub distinct_contents: i64,
    /// The total stubs value.
    pub total_stubs: i64,
    /// The bytes saved value.
    pub bytes_saved: i64,
}

/// Returns aggregate content-freshness statistics.
pub fn content_stats_for(conn: &Connection) -> rusqlite::Result<ContentStats> {
    conn.query_row(
        "SELECT COUNT(*) AS n, COALESCE(SUM(stub_count),0) AS stubs, COALESCE(SUM(size*stub_count),0) AS bytes_saved FROM content",
        [],
        |row| {
            Ok(ContentStats {
                distinct_contents: row.get(0)?,
                total_stubs: row.get(1)?,
                bytes_saved: row.get(2)?,
            })
        },
    )
}

// ---------------------------------------------------------------------------
// Unit tests -- retry helper, pragma read-backs, migration on a pre-migration
// fixture, and a same-process round-trip smoke test per table. Cross-process
// interop, concurrency, and schema comparison live in the integration suite,
// which needs to shell out to a separate process and does not belong in a
// `#[cfg(test)]` unit block.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;
