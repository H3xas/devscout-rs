//! `SQLite` admission against repository-owned indexes and native store paths.

#[path = "tracked_sqlite_store/cache.rs"]
mod cache;
#[path = "tracked_sqlite_store/callers.rs"]
mod callers;
#[path = "tracked_sqlite_store/content.rs"]
mod content;
#[path = "tracked_sqlite_store/failures.rs"]
mod failures;
#[path = "tracked_sqlite_store/fixtures.rs"]
mod fixtures;
#[path = "tracked_sqlite_store/ownership.rs"]
mod ownership;
mod test_process;
