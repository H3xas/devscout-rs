use super::*;
#[cfg(unix)]
use crate::atomic_file::test_support::plant_symlink;
use crate::atomic_file::test_support::{plant_file, tries, with_candidates};
use std::collections::BTreeMap;

pub(super) fn scratch(label: &str) -> crate::test_process::TestPath {
    crate::test_process::fresh_dir(&format!("scout-freshness-record-{label}"))
}

fn sample() -> Record {
    Record {
        format: RECORD_FORMAT.to_string(),
        version: RECORD_VERSION,
        state: "published".to_string(),
        owner: "/tmp/repo/.git".to_string(),
        generation: new_generation("/tmp/repo/.git"),
        indexed_head: Some("abc".to_string()),
        scope: vec![".".to_string()],
        indexed_at: "2026-01-01T00:00:00Z".to_string(),
        file_count: 2,
        dirty_at_map: Some(vec!["src/a.cs".to_string()]),
        config_inputs: BTreeMap::new(),
        artifacts: Artifacts {
            graph: None,
            manifest: None,
        },
    }
}

#[test]
fn a_missing_record_is_missing() {
    crate::test_process::run_test(None, || {
        assert_eq!(read_record(&scratch("missing")), RecordState::Missing);
    })
}

#[test]
fn a_record_round_trips() {
    crate::test_process::run_test(None, || {
        let dir = scratch("roundtrip");
        let r = sample();
        write_record(&dir, &r).unwrap();
        assert_eq!(read_record(&dir), RecordState::Published(Box::new(r)));
    })
}

#[test]
fn cold_map_output_parity_ac5_matched_publication_metadata_preserves_raw_bytes() {
    crate::test_process::run_test(None, || {
        let root = scratch("matched-publication");
        let generation = "c3c4a95caaef4f88b2d8879d47dd25be";
        let mut record = sample();
        record.owner = "/example/repo/.git".into();
        record.generation = generation.into();
        record.artifacts.graph = Some(ArtifactIdentity {
            len: 4096,
            modified_ns: 1729,
            dev: Some(19),
            ino: Some(23),
        });
        write_digests(
            &root,
            generation,
            &BTreeMap::from([("src/a.cs".into(), sha256_hex(b""))]),
        )
        .unwrap();
        write_record(&root, &record).unwrap();
        assert_eq!(
            fs::read(record_path(&root).unwrap()).unwrap(),
            br#"{
  "format": "devscout-index-state",
  "version": 3,
  "state": "published",
  "owner": "/example/repo/.git",
  "generation": "c3c4a95caaef4f88b2d8879d47dd25be",
  "indexed_head": "abc",
  "scope": [
    "."
  ],
  "indexed_at": "2026-01-01T00:00:00Z",
  "file_count": 2,
  "dirty_at_map": [
    "src/a.cs"
  ],
  "config_inputs": {},
  "artifacts": {
    "graph": {
      "len": 4096,
      "modified_ns": 1729,
      "dev": 19,
      "ino": 23
    },
    "manifest": null
  }
}
"#
        );
        assert_eq!(
            fs::read(digest_path(&root).unwrap()).unwrap(),
            br#"{
  "format": "devscout-index-digests",
  "version": 2,
  "generation": "c3c4a95caaef4f88b2d8879d47dd25be",
  "files": {
    "src/a.cs": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  }
}
"#
        );
    })
}

#[test]
fn the_legacy_shape_is_uncertifiable() {
    crate::test_process::run_test(None, || {
        let dir = scratch("legacy");
        fs::create_dir_all(state_dir(&dir).unwrap()).unwrap();
        fs::write(
        record_path(&dir).unwrap(),
        r#"{"head": "abc", "dirty": false, "indexed_at": "x", "file_count": 1, "dirty_indexed_files": []}"#,
    )
    .unwrap();
        assert_eq!(read_record(&dir), RecordState::Uncertifiable);
    })
}

#[test]
fn a_missing_required_field_is_uncertifiable() {
    crate::test_process::run_test(None, || {
        let dir = scratch("missing-field");
        fs::create_dir_all(state_dir(&dir).unwrap()).unwrap();
        let mut value = serde_json::to_value(sample()).unwrap();
        value.as_object_mut().unwrap().remove("owner");
        fs::write(record_path(&dir).unwrap(), value.to_string()).unwrap();
        assert_eq!(read_record(&dir), RecordState::Uncertifiable);
    })
}

#[test]
fn corrupt_bytes_are_uncertifiable_not_missing() {
    crate::test_process::run_test(None, || {
        let dir = scratch("corrupt");
        fs::create_dir_all(state_dir(&dir).unwrap()).unwrap();
        fs::write(record_path(&dir).unwrap(), "{not json").unwrap();
        assert_eq!(read_record(&dir), RecordState::Uncertifiable);
    })
}

#[test]
fn a_marker_reads_as_in_progress() {
    crate::test_process::run_test(None, || {
        let dir = scratch("marker");
        write_marker(&dir, "/tmp/repo/.git").unwrap();
        match read_record(&dir) {
            RecordState::InProgress(m) => assert_eq!(m.owner, "/tmp/repo/.git"),
            other => panic!("expected a marker, got {other:?}"),
        }
    })
}

#[test]
fn generations_are_unique_and_are_32_hex_characters() {
    crate::test_process::run_test(None, || {
        let a = new_generation("owner");
        let b = new_generation("owner");
        assert_ne!(a, b);
        assert_eq!(a.len(), 32);
        assert!(a
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    })
}

#[test]
fn freshness_identity_ac3_detects_a_same_length_atomic_replacement() {
    crate::test_process::run_test(None, || {
        let dir = scratch("identity");
        let path = dir.join("artifact.json");
        fs::write(&path, b"one").unwrap();
        let first = ArtifactIdentity::of(&path).unwrap();
        crate::atomic_file::replace(&path, b"one").unwrap();
        let replacement = ArtifactIdentity::of(&path).unwrap();
        assert_eq!(first.len, replacement.len);
        #[cfg(any(unix, windows))]
        {
            assert_eq!(first.dev, replacement.dev);
            assert_ne!(first.ino, replacement.ino);
        }
    })
}

#[test]
fn the_digest_table_round_trips_and_rejects_another_format() {
    crate::test_process::run_test(None, || {
        let dir = scratch("digests");
        let mut files = BTreeMap::new();
        files.insert("src/a.cs".to_string(), sha256_hex(b"a"));
        write_digests(&dir, "gen", &files).unwrap();
        let read = read_digests(&dir).unwrap();
        assert_eq!(read.generation, "gen");
        assert_eq!(read.files, files);

        fs::write(
            digest_path(&dir).unwrap(),
            r#"{"format":"other","version":1}"#,
        )
        .unwrap();
        assert!(read_digests(&dir).is_none());
    })
}

#[test]
fn removing_state_clears_the_record_and_digest_table() {
    crate::test_process::run_test(None, || {
        let dir = scratch("remove");
        write_record(&dir, &sample()).unwrap();
        write_digests(&dir, "gen", &BTreeMap::new()).unwrap();
        remove_state(&dir).unwrap();
        assert_eq!(read_record(&dir), RecordState::Missing);
        assert!(read_digests(&dir).is_none());
    })
}

#[test]
fn map_in_progress_ac_3_a_restore_puts_the_bytes_back() {
    crate::test_process::run_test(None, || {
        let dir = scratch("restore-bytes");
        let record = sample();
        write_record(&dir, &record).unwrap();
        let prior = read_record_file(&dir);
        let RecordFile::Bytes(bytes) = &prior else {
            panic!("expected the record's bytes, got {prior:?}");
        };
        write_marker(&dir, "/tmp/repo/.git").unwrap();

        restore_record(&dir, &prior).unwrap();

        assert_eq!(&fs::read(record_path(&dir).unwrap()).unwrap(), bytes);
        assert_eq!(read_record(&dir), RecordState::Published(Box::new(record)));
    })
}

#[test]
fn map_in_progress_ac_3_a_restore_of_no_record_removes_the_marker_only() {
    crate::test_process::run_test(None, || {
        let dir = scratch("restore-absent");
        write_digests(&dir, "gen", &BTreeMap::new()).unwrap();
        let prior = read_record_file(&dir);
        assert_eq!(prior, RecordFile::Absent);
        write_marker(&dir, "/tmp/repo/.git").unwrap();

        restore_record(&dir, &prior).unwrap();
        restore_record(&dir, &prior).unwrap();

        assert!(!record_path(&dir).unwrap().exists());
        assert_eq!(read_digests(&dir).unwrap().generation, "gen");
    })
}

#[test]
fn map_in_progress_ac_3_an_unreadable_record_is_not_restored() {
    crate::test_process::run_test(None, || {
        let dir = scratch("restore-unreadable");
        fs::create_dir_all(record_path(&dir).unwrap()).unwrap();
        let prior = read_record_file(&dir);
        assert_eq!(prior, RecordFile::Unreadable);
        assert_eq!(prior.state(), RecordState::Missing);
        assert_eq!(read_record(&dir), RecordState::Missing);

        restore_record(&dir, &prior).expect_err("unknown bytes cannot be restored");
        assert!(record_path(&dir).unwrap().is_dir());
    })
}

#[test]
fn a_record_that_is_not_utf8_reads_as_missing() {
    crate::test_process::run_test(None, || {
        let dir = scratch("not-utf8");
        fs::create_dir_all(state_dir(&dir).unwrap()).unwrap();
        fs::write(record_path(&dir).unwrap(), [0xff, 0xfe, b'{']).unwrap();
        assert_eq!(read_record(&dir), RecordState::Missing);
        assert_eq!(read_record_file(&dir).state(), RecordState::Missing);
    })
}

#[test]
fn sha256_hex_is_lowercase_and_64_characters() {
    crate::test_process::run_test(None, || {
        let hex = sha256_hex(b"hello");
        assert_eq!(hex.len(), 64);
        assert_eq!(
            hex,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    })
}

#[cfg(unix)]
#[test]
fn atomic_write_ac_2_write_atomic_reaches_the_primitive() {
    crate::test_process::run_test(None, || {
        let dir = scratch("ac2-record");
        let sentinel = dir.join("sentinel.txt");
        plant_file(&sentinel, b"PREEXISTING USER DATA");
        let path = dir.join("record.json");
        let first = dir.join(".record.json.tmp.0");
        let second = dir.join(".record.json.tmp.1");
        plant_symlink(&first, &sentinel);

        let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
            write_atomic(&path, &[1, 2, 3])
        });

        result.unwrap();
        assert_eq!(names, vec![first.clone(), second.clone()]);
        assert_eq!(fs::read(&sentinel).unwrap(), b"PREEXISTING USER DATA");
        assert!(fs::symlink_metadata(&first)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read(&path).unwrap(), b"[\n  1,\n  2,\n  3\n]\n");
    })
}

#[test]
fn atomic_write_ac_4_a_failed_rename_leaves_no_temporary_file() {
    crate::test_process::run_test(None, || {
        let dir = scratch("ac4-record");
        let path = dir.join("record.json");
        fs::create_dir_all(path.join("child")).unwrap();
        fs::write(path.join("child").join("keep.txt"), b"keep").unwrap();

        let (result, names) = tries(|| write_atomic(&path, &[1, 2, 3]));

        result.expect_err("a rename onto a non-empty directory fails");
        assert_eq!(names.len(), 1);
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty(), "no temporary file is left");
        assert_eq!(
            fs::read(path.join("child").join("keep.txt")).unwrap(),
            b"keep"
        );
    })
}

#[test]
fn atomic_write_ac_5_write_atomic_keeps_pretty_json_and_creates_the_parent() {
    crate::test_process::run_test(None, || {
        let dir = scratch("ac5-record");
        let path = dir.join("nested").join("deeper").join("record.json");

        write_atomic(&path, &[1, 2, 3]).unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"[\n  1,\n  2,\n  3\n]\n");
    })
}
