//! Tests for the exclusive writer: a taken name is skipped, a full candidate
//! list refuses, a failed rename removes only this run's file, and concurrent
//! writers keep complete artifacts.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};

use super::test_support::{
    plant_dir, plant_file, snapshot_entry, tries, with_candidates, EntryKind, EntrySnapshot,
};
#[cfg(unix)]
use super::test_support::{plant_socket, plant_symlink};
use super::{create_exclusive, create_exclusive_with, publish_if_absent, replace, replace_via};

static SCRATCH: AtomicU64 = AtomicU64::new(0);

fn scratch(label: &str) -> PathBuf {
    let n = SCRATCH.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("scout-atomic-{label}-{}-{n}", std::process::id()));
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("read the scratch dir")
        .map(|entry| {
            entry
                .expect("read a scratch entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

fn two_names(dir: &Path, stem: &str) -> (PathBuf, PathBuf) {
    (
        dir.join(format!(".{stem}.tmp.0")),
        dir.join(format!(".{stem}.tmp.1")),
    )
}

fn unchanged(before: EntrySnapshot, path: &Path) {
    assert_eq!(before, snapshot_entry(path), "{} changed", path.display());
}

#[cfg(unix)]
#[test]
fn atomic_write_ac_1_a_symlink_at_the_first_name_is_skipped() {
    let dir = scratch("symlink");
    let sentinel = dir.join("sentinel.txt");
    plant_file(&sentinel, b"sentiNEL bytes");
    let (first, second) = two_names(&dir, "target");
    plant_symlink(&first, &sentinel);
    let target = dir.join("target.json");

    let before = snapshot_entry(&first);
    assert_eq!(before.kind, EntryKind::Symlink);
    let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
        replace(&target, b"new bytes")
    });

    result.expect("the next free name is used");
    assert_eq!(names, vec![first.clone(), second.clone()]);
    unchanged(before, &first);
    assert_eq!(
        fs::read(&sentinel).expect("read the sentinel"),
        b"sentiNEL bytes"
    );
    assert_eq!(fs::read(&target).expect("read the target"), b"new bytes");
    assert!(
        !second.exists(),
        "the used name was renamed onto the target"
    );
}

#[cfg(unix)]
#[test]
fn atomic_write_ac_1_a_dangling_symlink_is_skipped() {
    let dir = scratch("dangling");
    let missing = dir.join("never-created.txt");
    let (first, second) = two_names(&dir, "target");
    plant_symlink(&first, &missing);
    let target = dir.join("target.json");

    let before = snapshot_entry(&first);
    let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
        replace(&target, b"new bytes")
    });

    result.expect("the next free name is used");
    assert_eq!(names, vec![first.clone(), second.clone()]);
    unchanged(before, &first);
    assert!(!missing.exists(), "the link gained no referent");
    assert_eq!(fs::read(&target).expect("read the target"), b"new bytes");
}

#[test]
fn atomic_write_ac_1_a_regular_file_at_the_first_name_is_skipped() {
    let dir = scratch("file");
    let (first, second) = two_names(&dir, "target");
    plant_file(&first, b"unrelated bytes");
    let target = dir.join("target.json");

    let before = snapshot_entry(&first);
    let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
        replace(&target, b"new bytes")
    });

    result.expect("the next free name is used");
    assert_eq!(names, vec![first.clone(), second.clone()]);
    unchanged(before, &first);
    assert_eq!(fs::read(&target).expect("read the target"), b"new bytes");
}

#[test]
fn atomic_write_ac_1_a_directory_at_the_first_name_is_skipped() {
    let dir = scratch("directory");
    let (first, second) = two_names(&dir, "target");
    plant_dir(&first, "child.txt", b"child bytes");
    let target = dir.join("target.json");

    let before = snapshot_entry(&first);
    let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
        replace(&target, b"new bytes")
    });

    result.expect("the next free name is used");
    assert_eq!(names, vec![first.clone(), second.clone()]);
    unchanged(before, &first);
    assert_eq!(fs::read(&target).expect("read the target"), b"new bytes");
}

#[cfg(unix)]
#[test]
fn atomic_write_ac_1_a_socket_at_the_first_name_is_skipped() {
    let dir = scratch("sock");
    let first = dir.join("s");
    let second = dir.join("t");
    let _socket = plant_socket(&first);
    let target = dir.join("target.json");

    let before = snapshot_entry(&first);
    assert_eq!(before.kind, EntryKind::Socket);
    let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
        replace(&target, b"new bytes")
    });

    result.expect("the next free name is used");
    assert_eq!(names, vec![first.clone(), second.clone()]);
    unchanged(before, &first);
    assert_eq!(fs::read(&target).expect("read the target"), b"new bytes");
}

// APFS and HFS+ reject a non-UTF-8 name with EILSEQ, so only Linux can write
// this target.
#[cfg(target_os = "linux")]
#[test]
fn atomic_write_ac_1_a_non_utf8_target_name_gets_a_neutral_temporary_name() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let dir = scratch("non-utf8");
    let target = dir.join(OsStr::from_bytes(b"bad-\xff.json"));

    let (result, names) = tries(|| replace(&target, b"new bytes"));

    result.expect("a non-UTF-8 target name is still writable");
    assert_eq!(names.len(), 1);
    assert!(
        names[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(".artifact.tmp."),
        "the fallback name is neutral: {:?}",
        names[0]
    );
    assert_eq!(fs::read(&target).expect("read the target"), b"new bytes");
}

#[test]
fn atomic_write_ac_1_an_entry_created_during_the_run_is_skipped() {
    let dir = scratch("lazy");
    let (first, second) = two_names(&dir, "target");
    let third = dir.join(".target.tmp.2");
    plant_file(&first, b"unrelated bytes");
    let target = dir.join("target.json");
    let late = second.clone();

    let names = std::iter::once(first.clone())
        .chain(std::iter::once_with(move || {
            plant_file(&late, b"planted mid-run");
            late.clone()
        }))
        .chain(std::iter::once(third.clone()));
    replace_via(&target, b"new bytes", names).expect("the next free name is used");

    assert_eq!(
        fs::read(&first).expect("read the first name"),
        b"unrelated bytes"
    );
    assert_eq!(
        fs::read(&second).expect("read the second name"),
        b"planted mid-run"
    );
    assert!(!third.exists(), "the free name was renamed onto the target");
    assert_eq!(fs::read(&target).expect("read the target"), b"new bytes");
}

#[test]
fn atomic_write_ac_3_replace_refuses_when_every_name_is_taken() {
    let dir = scratch("full");
    let target = dir.join("target.json");
    plant_file(&target, b"earlier bytes");
    let (first, second) = two_names(&dir, "target");
    plant_file(&first, b"one");
    plant_file(&second, b"two");
    let listed = entries(&dir);

    let before_first = snapshot_entry(&first);
    let before_second = snapshot_entry(&second);
    let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
        replace(&target, b"new bytes")
    });

    let error = result.expect_err("every name is taken");
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(
        error.to_string(),
        "every temporary name beside the output is taken"
    );
    assert_eq!(names, vec![first.clone(), second.clone()]);
    assert_eq!(
        fs::read(&target).expect("read the target"),
        b"earlier bytes"
    );
    unchanged(before_first, &first);
    unchanged(before_second, &second);
    assert_eq!(entries(&dir), listed, "the refusal adds no entry");
}

#[test]
fn atomic_write_ac_3_replace_refuses_and_leaves_an_absent_target_absent() {
    let dir = scratch("full-absent");
    let target = dir.join("target.json");
    let (first, second) = two_names(&dir, "target");
    plant_file(&first, b"one");
    plant_file(&second, b"two");
    let listed = entries(&dir);

    let (result, _) = with_candidates(vec![first, second], || replace(&target, b"new bytes"));

    assert_eq!(
        result.expect_err("every name is taken").kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert!(!target.exists(), "the target stays absent");
    assert_eq!(entries(&dir), listed, "the refusal adds no entry");
}

#[test]
fn atomic_write_ac_3_create_exclusive_refuses_when_every_name_is_taken() {
    let dir = scratch("full-create");
    let (first, second) = two_names(&dir, "target");
    plant_file(&first, b"one");
    plant_file(&second, b"two");
    let listed = entries(&dir);

    let before_first = snapshot_entry(&first);
    let before_second = snapshot_entry(&second);
    let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
        create_exclusive(super::tmp_names(Path::new("unused")), b"new bytes")
    });

    let error = result.expect_err("every name is taken");
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(names, vec![first.clone(), second.clone()]);
    unchanged(before_first, &first);
    unchanged(before_second, &second);
    assert_eq!(entries(&dir), listed, "the refusal adds no entry");
}

#[test]
fn atomic_write_ac_4_a_failed_rename_removes_only_the_run_own_file() {
    let dir = scratch("rename-fails");
    let target = dir.join("target.json");
    plant_dir(&target, "child.txt", b"child bytes");
    let (first, second) = two_names(&dir, "target");
    plant_file(&first, b"unrelated bytes");
    let listed = entries(&dir);

    let before = snapshot_entry(&first);
    let before_target = snapshot_entry(&target);
    let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
        replace(&target, b"new bytes")
    });

    result.expect_err("a rename onto a non-empty directory fails");
    assert_eq!(names, vec![first.clone(), second.clone()]);
    unchanged(before, &first);
    unchanged(before_target, &target);
    assert!(!second.exists(), "the run's own file is removed");
    assert_eq!(
        entries(&dir),
        listed,
        "no temporary entry of the run is left"
    );
}

#[test]
fn atomic_write_ac_6_concurrent_writers_keep_complete_artifacts() {
    const THREADS: usize = 8;
    const ROUNDS: usize = 25;

    let dir = scratch("concurrent");
    let target = dir.join("target.json");
    plant_file(&target, b"initial bytes");
    let barrier = Arc::new(Barrier::new(THREADS));

    let mut handles = Vec::new();
    for thread in 0..THREADS {
        let target = target.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            let payload = format!("payload-{thread}");
            barrier.wait();
            let (_, names) = tries(|| {
                for _ in 0..ROUNDS {
                    replace(&target, payload.as_bytes()).expect("every write succeeds");
                }
            });
            names
        }));
    }

    let mut names = Vec::new();
    for handle in handles {
        names.extend(handle.join().expect("the writer thread finished"));
    }

    let unique: HashSet<PathBuf> = names.iter().cloned().collect();
    assert_eq!(unique.len(), names.len(), "no two writes share a name");
    assert_eq!(names.len(), THREADS * ROUNDS);

    let body = fs::read(&target).expect("read the target");
    let expected: Vec<Vec<u8>> = (0..THREADS)
        .map(|thread| format!("payload-{thread}").into_bytes())
        .collect();
    assert!(
        expected.contains(&body),
        "the target holds one complete payload"
    );
    let leftovers = entries(&dir)
        .into_iter()
        .filter(|name| name.contains(".tmp."))
        .count();
    assert_eq!(leftovers, 0, "no temporary entry is left");
}

// The file-size limit and the signal disposition are process state, so a child
// process applies them: the runner's own limits must survive for later writes.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn atomic_partial_write_ac_1_a_post_create_write_failure_leaves_no_temporary_file() {
    partial_write::check_parent();
}

// The child mode of the case above. Without its directory value it returns at
// once, so the ordinary suite runs it green.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn atomic_partial_write_ac_1_child_writes_past_the_limit() {
    partial_write::run_child_body();
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod partial_write {
    use super::*;
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const TARGET: &str = "target.json";
    const SENTINEL: &str = "sentinel.txt";
    const TARGET_BYTES: &[u8] = b"earlier target bytes";
    const SENTINEL_BYTES: &[u8] = b"unrelated sentinel bytes";
    const CHILD_DIR: &str = "SCOUT_ATOMIC_PARTIAL_WRITE_DIR";
    const CHILD_TEST: &str =
        "atomic_file::tests::atomic_partial_write_ac_1_child_writes_past_the_limit";
    const CHILD_COMPLETE: &str = "atomic-partial-write-child=complete";
    const CHILD_LIMIT: libc::rlim_t = 1024;
    const PAYLOAD: usize = 8192;
    const CHILD_WAIT: Duration = Duration::from_secs(120);

    fn payload() -> Vec<u8> {
        vec![b'w'; PAYLOAD]
    }

    pub(super) fn check_parent() {
        let dir = scratch("partial-write");
        let target = dir.join(TARGET);
        let sentinel = dir.join(SENTINEL);
        plant_file(&target, TARGET_BYTES);
        plant_file(&sentinel, SENTINEL_BYTES);
        let before_target = snapshot_entry(&target);
        let before_sentinel = snapshot_entry(&sentinel);
        let before_entries = entries(&dir);
        let before_limit = fsize_limit();

        let child = run_child(&dir);
        let stdout = String::from_utf8_lossy(&child.stdout);
        let stderr = String::from_utf8_lossy(&child.stderr);
        assert!(
            child.status.success(),
            "the child did not exit cleanly: {} -- {stderr}",
            child.status
        );
        assert!(
            stdout.contains(CHILD_COMPLETE),
            "the child never reported the write failure -- {stdout}"
        );

        assert_eq!(
            fsize_limit(),
            before_limit,
            "the parent's file-size limit changed"
        );
        unchanged(before_target, &target);
        unchanged(before_sentinel, &sentinel);
        assert_eq!(
            entries(&dir),
            before_entries,
            "the failed run left an entry behind"
        );

        let after = scratch("partial-write-after");
        let after_target = after.join(TARGET);
        replace(&after_target, &payload()).expect("the parent writes past the child's limit");
        assert_eq!(
            fs::read(&after_target).expect("read the new target"),
            payload()
        );
    }

    pub(super) fn run_child_body() {
        let Some(dir) = std::env::var_os(CHILD_DIR) else {
            return;
        };
        let dir = PathBuf::from(dir);
        let target = dir.join(TARGET);

        ignore_size_signal();
        limit_file_size(CHILD_LIMIT);

        let error = replace(&target, &payload()).expect_err("the write exceeds the limit");
        assert_eq!(
            error.raw_os_error(),
            Some(libc::EFBIG),
            "the failure must come from the write, not a create or a rename: {error}"
        );
        println!("{CHILD_COMPLETE}");
    }

    fn ignore_size_signal() {
        let previous = unsafe { libc::signal(libc::SIGXFSZ, libc::SIG_IGN) };
        assert_ne!(
            previous,
            libc::SIG_ERR,
            "ignoring SIGXFSZ failed: {}",
            std::io::Error::last_os_error()
        );
    }

    fn limit_file_size(bytes: libc::rlim_t) {
        let limit = libc::rlimit {
            rlim_cur: bytes,
            rlim_max: bytes,
        };
        let status = unsafe { libc::setrlimit(libc::RLIMIT_FSIZE, &limit) };
        assert_eq!(
            status,
            0,
            "setting the file-size limit failed: {}",
            std::io::Error::last_os_error()
        );
    }

    fn fsize_limit() -> (libc::rlim_t, libc::rlim_t) {
        let mut limit = std::mem::MaybeUninit::<libc::rlimit>::zeroed();
        let status = unsafe { libc::getrlimit(libc::RLIMIT_FSIZE, limit.as_mut_ptr()) };
        assert_eq!(status, 0, "reading the file-size limit failed");
        let limit = unsafe { limit.assume_init() };
        (limit.rlim_cur, limit.rlim_max)
    }

    struct ChildRun {
        status: std::process::ExitStatus,
        stdout: Vec<u8>,
        stderr: Vec<u8>,
    }

    // The child gets no inherited environment and exactly one test, so a name
    // that reaches nothing shows up as a missing completion line.
    fn run_child(dir: &Path) -> ChildRun {
        let exe = std::env::current_exe().expect("resolve the test executable");
        let mut child = Command::new(exe)
            .args([CHILD_TEST, "--exact", "--nocapture", "--test-threads=1"])
            .env_clear()
            .env(CHILD_DIR, dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start the child test executable");

        let deadline = Instant::now() + CHILD_WAIT;
        let status = loop {
            match child.try_wait().expect("poll the child") {
                Some(status) => break status,
                None if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("the child did not finish within {CHILD_WAIT:?}");
                }
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        };

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        child
            .stdout
            .take()
            .expect("a piped child stdout")
            .read_to_end(&mut stdout)
            .expect("read the child stdout");
        child
            .stderr
            .take()
            .expect("a piped child stderr")
            .read_to_end(&mut stderr)
            .expect("read the child stderr");
        ChildRun {
            status,
            stdout,
            stderr,
        }
    }
}

#[test]
fn a_filled_create_writes_through_its_handle_and_a_failed_fill_leaves_nothing() {
    use std::io::Write as _;

    let dir = scratch("fill");
    let (first, second) = two_names(&dir, "copy");
    let made = create_exclusive_with(std::iter::once(first.clone()), |file| {
        file.write_all(b"streamed")
    });
    assert_eq!(made.expect("the fill succeeds"), first);
    assert_eq!(fs::read(&first).unwrap(), b"streamed");

    let failed = create_exclusive_with(std::iter::once(second.clone()), |_| {
        Err(std::io::Error::other("the source failed"))
    });
    assert!(failed.is_err());
    assert_eq!(snapshot_entry(&second).kind, EntryKind::Missing);
}

#[test]
fn publication_takes_an_absent_name_and_removes_the_created_file() {
    let dir = scratch("publish");
    let created = dir.join(".copy.tmp.0");
    let target = dir.join("copy");
    plant_file(&created, b"first");

    assert!(publish_if_absent(&created, &target).unwrap());

    assert_eq!(fs::read(&target).unwrap(), b"first");
    assert_eq!(entries(&dir), vec!["copy".to_string()]);
}

#[test]
fn publication_never_replaces_an_entry_at_the_name() {
    let dir = scratch("publish-taken");
    let target = dir.join("copy");
    plant_file(&target, b"published");
    let created = dir.join(".copy.tmp.0");
    plant_file(&created, b"late");
    let before = snapshot_entry(&target);

    assert!(!publish_if_absent(&created, &target).unwrap());

    unchanged(before, &target);
    assert_eq!(entries(&dir), vec!["copy".to_string()]);
}

#[cfg(unix)]
#[test]
fn publication_never_follows_a_symlink_at_the_name() {
    let dir = scratch("publish-link");
    let sentinel = dir.join("sentinel.txt");
    plant_file(&sentinel, b"sentinel bytes");
    let target = dir.join("copy");
    plant_symlink(&target, &sentinel);
    let created = dir.join(".copy.tmp.0");
    plant_file(&created, b"late");
    let link = snapshot_entry(&target);
    let kept = snapshot_entry(&sentinel);

    assert!(!publish_if_absent(&created, &target).unwrap());

    unchanged(link, &target);
    unchanged(kept, &sentinel);
    assert!(!created.exists());
}

#[test]
fn a_failed_publication_still_removes_the_created_file() {
    let dir = scratch("publish-fail");
    let created = dir.join(".copy.tmp.0");
    plant_file(&created, b"orphan");

    let result = publish_if_absent(&created, &dir.join("missing").join("copy"));

    assert!(result.is_err());
    assert_eq!(entries(&dir), Vec::<String>::new());
}
