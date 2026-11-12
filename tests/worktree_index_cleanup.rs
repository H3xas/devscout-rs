//! Map-only reclamation of removed-worktree index namespaces.

#[path = "freshness_fixture/mod.rs"]
mod fixture;
#[path = "worktree_index_fixture/mod.rs"]
mod support;
mod test_process;

use fixture::{Fixture, BASELINE};
use std::fs;

#[test]
fn worktree_index_ac_5_map_sweeps_manual_deletions_but_queries_do_not() {
    test_process::run_test(None, || {
        let (f, _) = Fixture::mapped("worktree-cleanup", BASELINE);
        for name in ["first", "second", "nested"] {
            let path = if name == "nested" {
                let path = f.root.join("worktrees/nested");
                fixture::git(
                    &f.root,
                    &[
                        "worktree",
                        "add",
                        "--detach",
                        path.to_str().unwrap(),
                        "HEAD",
                    ],
                );
                path
            } else {
                f.add_worktree(name)
            };
            support::map(&f, &path, ".");
            let store = support::store(&path);
            let live = support::inventory(&support::store(&f.root));
            fs::remove_dir_all(&path).unwrap();
            let orphan = support::inventory(&store);
            support::answers(&f, &f.root);
            assert_eq!(support::inventory(&store), orphan);
            assert_eq!(support::inventory(&support::store(&f.root)), live);
            support::map(&f, &f.root, ".");
            assert!(!store.exists());
        }
    });
}

#[test]
fn worktree_index_claim_child() {
    let Some(path) = std::env::var_os("WORKTREE_TEST_CLAIM") else {
        return;
    };
    let entered = std::env::var_os("WORKTREE_TEST_ENTERED").unwrap();
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    file.lock().unwrap();
    fs::write(entered, b"locked").unwrap();
    let mut release = [0];
    std::io::Read::read_exact(&mut std::io::stdin(), &mut release).unwrap();
    drop(file);
}

#[test]
fn worktree_index_ac_7_busy_orphan_is_reclaimed_after_holder_exit() {
    test_process::run_test(None, || {
        use std::io::Write;
        use std::process::Stdio;
        use std::time::{Duration, Instant};
        let (f, _) = Fixture::mapped("worktree-busy-child", BASELINE);
        let path = f.add_worktree("busy");
        support::map(&f, &path, ".");
        let store = support::store(&path);
        let entered = f.base.join("entered");
        let mut child = test_process::clean_command(std::env::current_exe().unwrap())
            .args(["--exact", "worktree_index_claim_child", "--nocapture"])
            .env("WORKTREE_TEST_CLAIM", store.join("map.lock"))
            .env("WORKTREE_TEST_ENTERED", &entered)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while !entered.is_file() {
            assert!(child.try_wait().unwrap().is_none());
            assert!(Instant::now() < deadline, "claim acknowledgement timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
        fs::remove_dir_all(&path).unwrap();
        let before = support::inventory(&store);
        support::map(&f, &f.root, ".");
        assert_eq!(support::inventory(&store), before);
        child.stdin.take().unwrap().write_all(b"x").unwrap();
        assert!(wait_status(child).success());
        support::map(&f, &f.root, ".");
        assert!(!store.exists());
    });
}

#[test]
fn worktree_index_ac_7_a_waiting_map_does_not_block_sibling_publication_or_queries() {
    test_process::run_test(None, || {
        use std::io::BufRead;
        use std::process::Stdio;
        use std::time::Duration;
        let (f, _) = Fixture::mapped("worktree-concurrent-map", BASELINE);
        let sibling = f.add_worktree("sibling");
        support::map(&f, &sibling, ".");
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(support::store(&f.root).join("map.lock"))
            .unwrap();
        file.lock().unwrap();
        let mut blocked = f
            .devscout_in(&f.root)
            .args(["map", "."])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = blocked.stderr.take().unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut line = String::new();
            let mut reader = std::io::BufReader::new(stderr);
            reader.read_line(&mut line).unwrap();
            send.send(line).unwrap();
            std::io::copy(&mut reader, &mut std::io::sink()).unwrap();
        });
        assert!(receive
            .recv_timeout(Duration::from_secs(20))
            .unwrap()
            .contains("waiting"));
        let before = support::answers(&f, &sibling);
        support::map(&f, &sibling, ".");
        assert_eq!(support::answers(&f, &sibling), before);
        assert!(blocked.try_wait().unwrap().is_none());
        drop(file);
        assert!(wait_status(blocked).success());
        reader.join().unwrap();
    });
}

fn wait_status(mut child: test_process::TestChild) -> std::process::ExitStatus {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        assert!(std::time::Instant::now() < deadline, "child exit timed out");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
