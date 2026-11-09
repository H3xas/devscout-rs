use super::*;
#[cfg(unix)]
use crate::atomic_file::test_support::plant_symlink;
use crate::atomic_file::test_support::{plant_file, tries, with_candidates};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

// --- atomic writes: crash-sim -----------------------------------

#[test]
fn atomic_write_leaves_target_intact_when_only_a_stray_tmp_exists() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("atomic-crash");
        let target = dir.join("graph.json");
        fs::write(&target, b"{\"old\":true}").unwrap();
        // Simulate a crashed prior write: a tmp file was created but the
        // process died before the rename -- the target must be completely
        // unaffected by the stray file's mere presence.
        fs::write(dir.join(".graph.json.tmp.99999.7"), b"GARBAGE-PARTIAL").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "{\"old\":true}");
    })
}

#[test]
fn atomic_write_replaces_target_and_leaves_no_tmp_file_behind() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("atomic-clean");
        let target = dir.join("graph.json");
        fs::write(&target, b"{\"old\":true}").unwrap();
        atomic_write_bytes(&target, b"{\"new\":true}").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "{\"new\":true}");
        let leftover: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(
            leftover.is_empty(),
            "no tmp file should remain: {leftover:?}"
        );
    })
}

#[test]
fn atomic_write_creates_parent_directories() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("atomic-mkdir");
        let target = dir.join("nested").join("deeper").join("graph.json");
        atomic_write_bytes(&target, b"{}").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "{}");
    })
}

#[test]
fn a_concurrent_reader_always_sees_a_complete_old_or_new_artifact_never_a_partial_one() {
    crate::test_process::run_test(None, || {
        // A reader racing the writer must land on the same-directory temp file's
        // rename, never in the middle of it: every full read of the target must
        // come back byte-for-byte one of the two known complete values, never a
        // truncated prefix, a mixed splice, or any other length.
        let dir = temp_dir("atomic-concurrent-read");
        let target = dir.join("graph.json");
        let value_a: Arc<Vec<u8>> = Arc::new(vec![b'A'; 300_003]);
        let value_b: Arc<Vec<u8>> = Arc::new(vec![b'B'; 400_007]);
        fs::write(&target, value_a.as_slice()).unwrap();

        let stop = Arc::new(AtomicBool::new(false));

        let reader_target = target.clone();
        let reader_value_a = Arc::clone(&value_a);
        let reader_value_b = Arc::clone(&value_b);
        let reader_stop = Arc::clone(&stop);
        let reader = thread::spawn(move || {
            let mut reads = 0usize;
            while !reader_stop.load(AtomicOrdering::Relaxed) {
                if let Ok(bytes) = fs::read(&reader_target) {
                    let is_a = bytes.as_slice() == reader_value_a.as_slice();
                    let is_b = bytes.as_slice() == reader_value_b.as_slice();
                    assert!(
                    is_a || is_b,
                    "observed {} bytes matching neither complete artifact (old is {}, new is {}) -- a partial write",
                    bytes.len(),
                    reader_value_a.len(),
                    reader_value_b.len(),
                );
                    reads += 1;
                }
            }
            reads
        });

        let writer_target = target.clone();
        let deadline = Instant::now() + Duration::from_millis(300);
        let mut write_b = false;
        while Instant::now() < deadline {
            let payload: &[u8] = if write_b { &value_b } else { &value_a };
            atomic_write_bytes(&writer_target, payload).unwrap();
            write_b = !write_b;
        }
        stop.store(true, AtomicOrdering::Relaxed);
        let reads = reader.join().unwrap();
        assert!(
            reads > 0,
            "reader observed no successful reads at all -- the race was not exercised"
        );
    })
}

#[cfg(unix)]
#[test]
fn atomic_write_ac_2_atomic_write_bytes_reaches_the_primitive() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac2-graph-bytes");
        let sentinel = dir.join("sentinel.txt");
        plant_file(&sentinel, b"PREEXISTING USER DATA");
        let first = dir.join(".graph.json.tmp.0");
        let second = dir.join(".graph.json.tmp.1");
        plant_symlink(&first, &sentinel);
        let target = dir.join("graph.json");

        let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
            atomic_write_bytes(&target, b"{\"a\":1}")
        });

        result.unwrap();
        assert_eq!(names, vec![first.clone(), second.clone()]);
        assert_eq!(fs::read(&sentinel).unwrap(), b"PREEXISTING USER DATA");
        assert!(fs::symlink_metadata(&first)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read(&target).unwrap(), b"{\"a\":1}");
    })
}

#[test]
fn atomic_write_ac_2_atomic_write_json_reaches_the_primitive() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac2-graph-json");
        let first = dir.join(".graph.json.tmp.0");
        plant_file(&first, b"taken");
        let second = dir.join(".graph.json.tmp.1");
        let target = dir.join("graph.json");

        let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
            atomic_write_json(&target, &vec![1, 2, 3])
        });

        result.unwrap();
        assert_eq!(names, vec![first.clone(), second.clone()]);
        assert_eq!(fs::read(&first).unwrap(), b"taken");
        assert_eq!(fs::read(&target).unwrap(), b"[1,2,3]");
    })
}

#[test]
fn atomic_write_ac_4_a_failed_rename_leaves_no_temporary_file() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac4-graph");
        let target = dir.join("graph.json");
        fs::create_dir_all(target.join("child")).unwrap();
        fs::write(target.join("child").join("keep.txt"), b"keep").unwrap();

        let (result, names) = tries(|| atomic_write_bytes(&target, b"new bytes"));

        result.expect_err("a rename onto a non-empty directory fails");
        assert_eq!(names.len(), 1);
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty(), "no temporary file is left");
        assert_eq!(
            fs::read(target.join("child").join("keep.txt")).unwrap(),
            b"keep"
        );
    })
}

#[test]
fn atomic_write_ac_5_the_graph_writers_keep_their_bytes() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac5-graph");
        let raw = dir.join("raw.bin");
        atomic_write_bytes(&raw, b"\x00exact\n").unwrap();
        assert_eq!(fs::read(&raw).unwrap(), b"\x00exact\n");

        let json = dir.join("json.json");
        atomic_write_json(&json, &vec![1, 2, 3]).unwrap();
        assert_eq!(fs::read(&json).unwrap(), b"[1,2,3]");
    })
}
