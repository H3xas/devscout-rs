//! Concurrent initialization of one fresh `SQLite` cache across processes.

mod test_process;

use devscout_rs::store;
use rusqlite::Connection;
use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

const CHILD: &str = "CACHE_OPEN_CHILD";
const LIMIT: Duration = Duration::from_secs(30);

fn schema_is_complete(conn: &Connection) -> Result<(), String> {
    for (table, expected, key) in [
        ("reads", "session_id,agent_id,rel_path,sha256,size,mtime,first_seen_ts,lines,stub_count,last_read_ts,read_count,bytes_delivered", "rel_path"),
        ("bash_reads", "session_id,agent_id,cache_key,sha256,size,lines,stub_count,first_seen_ts,last_read_ts", "cache_key"),
    ] {
        let mut statement = conn.prepare(&format!("PRAGMA table_info({table})")).map_err(|e| e.to_string())?;
        let columns = statement.query_map([], |row| Ok((row.get::<_, String>(1)?, row.get::<_, u32>(5)?)))
            .map_err(|e| e.to_string())?.collect::<rusqlite::Result<Vec<_>>>().map_err(|e| e.to_string())?;
        if columns.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(",") != expected {
            return Err(format!("incomplete {table}: {columns:?}"));
        }
        let primary = columns.iter().filter(|(_, pk)| *pk > 0).map(|(name, pk)| (name.as_str(), *pk)).collect::<Vec<_>>();
        if primary != [("session_id", 1), ("agent_id", 2), (key, 3)] {
            return Err(format!("incorrect primary key: {primary:?}"));
        }
    }
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if mode != "wal" {
        return Err(format!("journal mode: {mode}"));
    }
    Ok(())
}

fn wait_for_release(root: &Path, identity: &str) {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join(format!("ready-{identity}")))
        .unwrap();
    let deadline = Instant::now() + LIMIT;
    while !root.join("release").exists() {
        assert!(
            Instant::now() < deadline,
            "child {identity}: release deadline"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn cache_open_child() {
    test_process::run_test(None, || {
        let Ok(identity) = std::env::var(CHILD) else {
            return;
        };
        let root = std::env::current_dir().unwrap();
        wait_for_release(&root, &identity);
        match std::env::var("CACHE_OPEN_MODE").unwrap().as_str() {
            "fail" => panic!("deliberate child failure"),
            "stall" => {
                let deadline = Instant::now() + LIMIT;
                while Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            "incomplete" => {
                let conn = Connection::open(root.join(".scout/cache.db")).unwrap();
                schema_is_complete(&conn).unwrap();
            }
            "open" => {
                let conn = store::open_store(&root).unwrap();
                schema_is_complete(&conn).unwrap();
            }
            mode => panic!("unknown child mode: {mode}"),
        }
    })
}

fn ready_children(
    root: &Path,
    children: &mut [test_process::TestChild],
    limit: Duration,
) -> Result<(), String> {
    let deadline = Instant::now() + limit;
    loop {
        let mut ready = 0;
        for (identity, child) in children.iter_mut().enumerate() {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                return Err(format!("child {identity} exited before release: {status}"));
            }
            ready += usize::from(root.join(format!("ready-{identity}")).exists());
        }
        if ready == children.len() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("readiness deadline: {ready}/{}", children.len()));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn run_cohort(
    root: &test_process::TestPath,
    cohort: usize,
    modes: &[&str],
    limit: Duration,
) -> Result<(), String> {
    fs::create_dir(root.join(".scout")).unwrap();
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let mut children = Vec::new();
    for (identity, mode) in modes.iter().enumerate() {
        let child = test_process::clean_command(std::env::current_exe().unwrap())
            .args(["--exact", "cache_open_child", "--nocapture"])
            .lease(root)
            .current_dir(root)
            .env(CHILD, identity.to_string())
            .env("CACHE_OPEN_MODE", mode)
            .env("HOME", &home)
            .env("SCOUT_REGISTRY", home.join("registry.json"))
            .env("SCOUT_CONTENT_DB", home.join("content.db"))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        children.push(child);
    }
    let readiness = ready_children(root, &mut children, limit);
    assert!(
        !root.join(".scout/cache.db").exists(),
        "cache exists before release"
    );
    if readiness.is_err() {
        for child in &mut children {
            let _ = child.kill();
        }
    } else {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(root.join("release"))
            .unwrap();
    }
    let mut diagnostics = format!("cohort {cohort}, readiness: {readiness:?}\n");
    let mut failed = readiness.is_err();
    std::thread::scope(|scope| {
        let collectors = children
            .into_iter()
            .enumerate()
            .map(|(identity, child)| {
                let test_scope = test_process::TestScope::current();
                scope.spawn(move || {
                    test_scope.attach(|| {
                        (
                            identity,
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                test_process::wait_with_output_deadline(child, limit)
                            })),
                        )
                    })
                })
            })
            .collect::<Vec<_>>();
        for collector in collectors {
            let (identity, output) = collector.join().unwrap();
            match output {
                Ok(output) => {
                    failed |= !output.status.success();
                    diagnostics.push_str(&format!(
                        "child {identity}: status {}, stdout {}, stderr {}\n",
                        output.status,
                        String::from_utf8_lossy(&output.stdout),
                        String::from_utf8_lossy(&output.stderr)
                    ));
                }
                Err(_) => {
                    failed = true;
                    diagnostics.push_str(&format!(
                        "child {identity}: completion deadline or collector failure\n"
                    ));
                }
            }
        }
    });
    if !failed {
        let conn = Connection::open(root.join(".scout/cache.db")).map_err(|e| e.to_string())?;
        let check = schema_is_complete(&conn).and_then(|()| {
            let integrity: String = conn
                .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if integrity == "ok" {
                Ok(())
            } else {
                Err(integrity)
            }
        });
        diagnostics.push_str(&format!("final schema and integrity: {check:?}\n"));
        failed |= check.is_err();
    }
    fs::write(root.join("diagnostics.txt"), &diagnostics).unwrap();
    if failed {
        Err(diagnostics)
    } else {
        Ok(())
    }
}

#[test]
fn cache_open_ac_2_four_processes_initialize_one_hundred_fresh_caches() {
    test_process::run_test(None, || {
        for cohort in 0..100 {
            let root = test_process::fresh_dir("cache-open fresh Ω");
            run_cohort(&root, cohort, &["open"; 4], LIMIT).unwrap();
        }
        eprintln!("completed 100 fresh-cache cohorts, 400 children, zero failures");
    })
}

#[test]
fn cache_open_ac_2_failed_child_and_incomplete_schema_are_rejected() {
    test_process::run_test(None, || {
        for mode in ["fail", "incomplete"] {
            let root = test_process::fresh_dir("cache-open-negative");
            let error = run_cohort(&root, 0, &[mode], LIMIT).unwrap_err();
            assert!(error.contains("child 0: status"), "{error}");
            assert!(root.join("diagnostics.txt").exists());
        }
    })
}

#[test]
fn cache_open_ac_2_completion_deadline_is_rejected_and_child_reaped() {
    test_process::run_test(None, || {
        let root = test_process::fresh_dir("cache-open-deadline");
        let error = run_cohort(&root, 0, &["stall"], Duration::from_secs(1)).unwrap_err();
        assert!(error.contains("completion deadline"), "{error}");
    })
}
