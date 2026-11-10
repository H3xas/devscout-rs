use devscout_rs::store;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

const LABELS: [&str; 2] = ["v0.10.0", "early-0.11.0"];
const KEYS: [(&str, &str); 4] = [
    ("session-one", "agent-a"),
    ("session-one", "agent-b"),
    ("session-two", "agent-a"),
    ("session-one", ""),
];

fn seal(conn: Connection) {
    let page_size: i64 = conn
        .query_row("PRAGMA page_size", [], |r| r.get(0))
        .unwrap();
    let encoding: String = conn.query_row("PRAGMA encoding", [], |r| r.get(0)).unwrap();
    assert_eq!((page_size, encoding.as_str()), (4096, "UTF-8"));
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(integrity, "ok");
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE;")
        .unwrap();
    conn.close().unwrap();
}

fn generate_pair(root: &Path, offset: i64) {
    std::fs::create_dir(root).unwrap();
    std::fs::create_dir(root.join(".scout")).unwrap();
    let content_path = root.join("content.db");
    std::env::set_var("SCOUT_CONTENT_DB", &content_path);
    for path in [root.join(".scout/cache.db"), content_path.clone()] {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch("PRAGMA page_size=4096; PRAGMA encoding='UTF-8';")
            .unwrap();
        conn.close().unwrap();
    }
    let cache = store::open_store(root).unwrap();
    let content = store::open_content_store().unwrap();
    let version: String = cache
        .query_row("SELECT sqlite_version()", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, "3.53.2");
    assert_eq!(rusqlite::version(), "3.53.2");
    for (i, (session, agent)) in KEYS.into_iter().enumerate() {
        let i = i as i64;
        let hash = if offset == 0 { "a" } else { "b" }.repeat(64);
        let size = offset + 40 + i;
        let lines = 7 + i;
        store::record_fresh(
            &cache,
            &store::RecordFresh {
                session_id: session,
                agent_id: agent,
                rel_path: "src/shared café.rs",
                sha256: &hash,
                size,
                mtime: 123_456 + offset + i,
                lines,
                delivered: i % 2 == 0,
            },
        )
        .unwrap();
        store::record_bash_fresh(
            &cache,
            &store::RecordBashFresh {
                session_id: session,
                agent_id: agent,
                cache_key: "printf 'hello world'",
                sha256: &hash,
                size,
                lines,
            },
        )
        .unwrap();
        store::record_content(
            &content,
            &store::RecordContent {
                session_id: session,
                agent_id: agent,
                sha256: &hash,
                root: "invented-repo",
                rel_path: "src/shared café.rs",
                size,
                lines,
            },
        )
        .unwrap();
        let first = 1_700_000_000_000 + offset + i;
        let last = first + 100;
        cache.execute(
            "UPDATE reads SET first_seen_ts=?1, last_read_ts=?2, stub_count=?3, read_count=?4, bytes_delivered=?5 WHERE session_id=?6 AND agent_id=?7",
            params![first, last, i, i + 1, if i % 2 == 0 { size * (i + 1) } else { 0 }, session, agent],
        ).unwrap();
        cache.execute(
            "UPDATE bash_reads SET first_seen_ts=?1, last_read_ts=?2, stub_count=?3 WHERE session_id=?4 AND agent_id=?5",
            params![first, last, i, session, agent],
        ).unwrap();
        content.execute(
            "UPDATE content SET first_seen_ts=?1, last_read_ts=?2, stub_count=?3 WHERE session_id=?4 AND agent_id=?5",
            params![first, last, i, session, agent],
        ).unwrap();
    }
    seal(cache);
    seal(content);
    std::fs::rename(root.join(".scout/cache.db"), root.join("cache.db")).unwrap();
    std::fs::remove_dir(root.join(".scout")).unwrap();
    let mut names = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["cache.db", "content.db"]);
}

fn generate(root: &Path) {
    std::fs::create_dir(root).expect("output directory must be new");
    for (i, label) in LABELS.into_iter().enumerate() {
        let output = Command::new(std::env::current_exe().unwrap())
            .arg("--pair")
            .arg(root.join(label))
            .arg((i * 1000).to_string())
            .env("HOME", root)
            .env("SCOUT_REGISTRY", root.join("registry.json"))
            .env("SCOUT_CONTENT_DB", root.join(label).join("content.db"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}

fn manifest(root: &Path) -> String {
    let mut result = String::new();
    for label in LABELS {
        for name in ["cache.db", "content.db"] {
            let path = format!("{label}/{name}");
            let digest = Sha256::digest(std::fs::read(root.join(&path)).unwrap());
            let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            result.push_str(&format!("{hex}  {path}\n"));
        }
    }
    result
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 3 && args[0] == "--pair" {
        let offset: i64 = args[2].to_str().unwrap().parse().unwrap();
        assert!([0, 1000].contains(&offset));
        generate_pair(Path::new(&args[1]), offset);
    } else if args.len() == 1 && args[0] == "--verify-reproducible" {
        let scratch = std::env::temp_dir().join(format!(
            "sqlite-old-writer-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&scratch).unwrap();
        let first = scratch.join("first");
        let second = scratch.join("second");
        generate(&first);
        generate(&second);
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let expected = std::fs::read_to_string(fixtures.join("SHA256SUMS")).unwrap();
        assert_eq!(manifest(&first), manifest(&second));
        assert_eq!(manifest(&first), expected);
        assert_eq!(manifest(fixtures), expected);
        std::fs::remove_dir_all(scratch).unwrap();
        println!("SQLite 3.53.2: two independent generations and committed files match SHA256SUMS");
    } else if args.len() == 1 && !args[0].to_string_lossy().starts_with('-') {
        let root = PathBuf::from(&args[0]);
        generate(&root);
        print!("{}", manifest(&root));
    } else {
        panic!("usage: sqlite-upgrade-fixture-writer NEW_OUTPUT_DIR | --verify-reproducible");
    }
}
