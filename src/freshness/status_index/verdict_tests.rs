//! The comparison seen from its bytes: every position outside the stat fields,
//! and every input the reader must refuse.
//!
//! Each fixture is a Git-written pair: the real index as the source, and the
//! bytes Git leaves in a copy of it after one status run.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use sha1::{Digest, Sha1};

use super::fixtures::{git, repo, scratch, touch, write};
use super::frame::{self, HEADER_LEN, TRAILER_LEN};
use super::verdict::{self, Verdict, PERMITTED};

const THREE: [&str; 3] = ["a.txt", "src/b.txt", "src/c.txt"];

/// The bytes Git leaves in a copy of `source` after one status run in `root`.
fn refreshed(root: &Path, source: &[u8]) -> Vec<u8> {
    let snapshot = scratch("pair").join("snapshot");
    fs::write(&snapshot, source).unwrap();
    let modified = fs::metadata(root.join(".git/index"))
        .unwrap()
        .modified()
        .unwrap();
    fs::File::options()
        .write(true)
        .open(&snapshot)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let out = crate::test_process::git_command()
        .args([
            "-c",
            "core.splitIndex=false",
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--",
            ".",
        ])
        .current_dir(root)
        .env("GIT_INDEX_FILE", &snapshot)
        .env("GIT_OPTIONAL_LOCKS", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    fs::read(&snapshot).unwrap()
}

fn pair(
    label: &str,
    prepare: impl FnOnce(&Path),
) -> (crate::test_process::TestPath, Vec<u8>, Vec<u8>) {
    let root = repo(label);
    prepare(&root);
    let source = fs::read(root.join(".git/index")).unwrap();
    let snapshot = refreshed(&root, &source);
    (root, source, snapshot)
}

fn stale(root: &Path) {
    touch(root, &THREE);
}

/// A repository whose status run writes the fsmonitor, untracked-cache and
/// end-of-entries blocks.
fn permitted(root: &Path) {
    let hook = root.join(".git/every-path-changed");
    fs::write(&hook, "#!/bin/sh\nn=$(cat \"$0.count\" 2>/dev/null || printf 0)\nn=$((n + 1))\nprintf '%s' \"$n\" > \"$0.count\"\nprintf 'token-%s\\0/\\0' \"$n\"\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    git(root, &["config", "core.fsmonitor", hook.to_str().unwrap()]);
    git(root, &["config", "core.untrackedCache", "true"]);
    git(root, &["config", "index.recordEndOfIndexEntries", "true"]);
    write(root, "untracked.txt", "u\n");
    stale(root);
}

fn fixtures() -> Vec<(
    &'static str,
    crate::test_process::TestPath,
    Vec<u8>,
    Vec<u8>,
)> {
    let mut out = vec![
        {
            let (root, source, snapshot) = pair("pair-v2", stale);
            ("version 2", root, source, snapshot)
        },
        {
            let (root, source, snapshot) = pair("pair-v3", |root| {
                write(root, "new.txt", "n\n");
                git(root, &["add", "-N", "new.txt"]);
                stale(root);
            });
            ("version 3", root, source, snapshot)
        },
        {
            let (root, source, snapshot) = pair("pair-v4", |root| {
                git(root, &["update-index", "--index-version", "4"]);
                stale(root);
            });
            ("version 4", root, source, snapshot)
        },
        {
            let (root, source, snapshot) = pair("pair-split", |root| {
                git(root, &["update-index", "--split-index"]);
                stale(root);
            });
            ("split first read", root, source, snapshot)
        },
        {
            let (root, source, snapshot) = pair("pair-permitted", permitted);
            ("permitted extensions", root, source, snapshot)
        },
    ];
    out.retain(|_| true);
    out
}

/// The file positions of the seven stat fields, over every entry.
fn stat_positions(index: &frame::Frame) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    for entry in &index.entries {
        let base = HEADER_LEN + entry.offset;
        out.extend((0..24).map(|offset| base + offset));
        out.extend((28..40).map(|offset| base + offset));
    }
    out
}

/// The file positions of each permitted extension's payload.
fn permitted_positions(index: &frame::Frame) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    for block in &index.extensions {
        if PERMITTED.contains(&block.name()) {
            let base = HEADER_LEN + block.offset + 8;
            out.extend(base..base + block.payload.len());
        }
    }
    out
}

fn seeds(current: u8) -> Vec<u8> {
    [0x00u8, 0x5A, 0xA5, 0xFF]
        .into_iter()
        .filter(|value| *value != current)
        .collect()
}

fn rehash(bytes: &mut [u8]) {
    let body = bytes.len() - TRAILER_LEN;
    let digest = Sha1::digest(&bytes[..body]);
    bytes[body..].copy_from_slice(&digest);
}

#[test]
fn stat_only_refresh_ac_3_each_fixture_keeps_its_snapshot() {
    crate::test_process::run_test(None, || {
        for (label, root, source, snapshot) in fixtures() {
            assert!(
                matches!(
                    verdict::compare(&source, &snapshot, &root.join(".git")),
                    Verdict::StatOnly | Verdict::PermittedExtension
                ),
                "{label}"
            );
        }
    })
}

#[test]
fn stat_only_refresh_ac_3_no_change_outside_the_stat_fields_is_stat_only() {
    crate::test_process::run_test(None, || {
        for (label, root, source, snapshot) in fixtures() {
            let common = root.join(".git");
            let index = frame::parse(&snapshot).expect("the snapshot frames");
            let stat = stat_positions(&index);
            let permitted = permitted_positions(&index);
            let unchanged = verdict::compare(&source, &snapshot, &common);
            let mut checked = 0usize;
            for at in 0..snapshot.len() - TRAILER_LEN {
                if stat.contains(&at) {
                    continue;
                }
                for value in seeds(snapshot[at]) {
                    let mut changed = snapshot.clone();
                    changed[at] = value;
                    rehash(&mut changed);
                    let got = verdict::compare(&source, &changed, &common);
                    if permitted.contains(&at) {
                        assert_eq!(got, Verdict::PermittedExtension, "{label} byte {at}");
                    } else {
                        assert!(
                            !matches!(got, Verdict::StatOnly),
                            "{label} byte {at} answered {got:?}"
                        );
                    }
                    checked += 1;
                }
            }
            assert!(checked > 0, "{label}");
            for at in &stat {
                let mut changed = snapshot.clone();
                changed[*at] ^= 0xFF;
                rehash(&mut changed);
                assert_eq!(
                    verdict::compare(&source, &changed, &common),
                    unchanged,
                    "{label} stat byte {at}"
                );
            }
        }
    })
}

fn with_version(snapshot: &[u8], version: u32) -> Vec<u8> {
    let mut out = snapshot.to_vec();
    out[4..8].copy_from_slice(&version.to_be_bytes());
    rehash(&mut out);
    out
}

fn with_extra_entry(snapshot: &[u8]) -> Vec<u8> {
    let count = u32::from_be_bytes(snapshot[8..12].try_into().unwrap()) + 1;
    let mut out = snapshot.to_vec();
    out[8..12].copy_from_slice(&count.to_be_bytes());
    rehash(&mut out);
    out
}

fn with_unknown_extension(snapshot: &[u8]) -> Vec<u8> {
    let body = snapshot.len() - TRAILER_LEN;
    let mut out = snapshot[..body].to_vec();
    out.extend_from_slice(b"zzzz");
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&snapshot[body..]);
    rehash(&mut out);
    out
}

#[test]
fn stat_only_refresh_ac_4_unreadable_inputs_stop() {
    crate::test_process::run_test(None, || {
        let (root, source, snapshot) = pair("pair-refuse", stale);
        let common = root.join(".git");
        let mut short = snapshot.clone();
        short.pop();
        let mut wrong_signature = snapshot.clone();
        wrong_signature[0] = b'X';
        let mut wrong_trailer = snapshot.clone();
        let last = wrong_trailer.len() - 1;
        wrong_trailer[last] ^= 0xFF;
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("empty", Vec::new()),
            ("eleven bytes", snapshot[..11].to_vec()),
            ("header only", snapshot[..12].to_vec()),
            ("cut in an entry", snapshot[..snapshot.len() / 2].to_vec()),
            ("one byte short", short),
            ("wrong signature", wrong_signature),
            ("version 1", with_version(&snapshot, 1)),
            ("version 5", with_version(&snapshot, 5)),
            ("wrong trailer", wrong_trailer),
            ("an entry past the end", with_extra_entry(&snapshot)),
            (
                "an unknown required extension",
                with_unknown_extension(&snapshot),
            ),
        ];
        for (label, bytes) in cases {
            assert_eq!(
                verdict::compare(&source, &bytes, &common),
                Verdict::Stop,
                "{label}"
            );
        }
    })
}

#[test]
fn stat_only_refresh_ac_4_unreadable_split_inputs_stop() {
    crate::test_process::run_test(None, || {
        let (root, source, _) = pair("pair-split-refuse", |root| {
            git(root, &["update-index", "--split-index"]);
            stale(root);
        });
        let common = root.join(".git");
        let shared: Vec<PathBuf> = fs::read_dir(&common)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("sharedindex.")
            })
            .collect();
        assert_eq!(shared.len(), 1, "{shared:?}");
        let bytes = fs::read(&shared[0]).unwrap();

        fs::remove_file(&shared[0]).unwrap();
        assert_eq!(
            verdict::compare(&source, &source, &common),
            Verdict::Stop,
            "a split original whose shared index is missing"
        );

        let mut bad = bytes.clone();
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        fs::write(&shared[0], bad).unwrap();
        assert_eq!(
            verdict::compare(&source, &source, &common),
            Verdict::Stop,
            "a shared index with a wrong checksum"
        );

        fs::write(&shared[0], bytes).unwrap();
        assert_eq!(
            verdict::compare(&source, &source, &common),
            Verdict::StatOnly
        );
    })
}

#[test]
fn stat_only_refresh_ac_4_a_sha256_repository_stops() {
    crate::test_process::run_test(None, || {
        let (root, source, snapshot) = pair("pair-sha256", stale);
        let common = root.join(".git");
        let config = common.join("config");
        let before = fs::read_to_string(&config).unwrap();

        fs::write(
            &config,
            format!("{before}\n[extensions]\n\tobjectFormat = sha256\n"),
        )
        .unwrap();
        assert_eq!(
            verdict::compare(&source, &snapshot, &common),
            Verdict::Stop,
            "a sha256 repository"
        );

        fs::write(
            &config,
            format!("{before}\n[extensions]\n\tobjectFormat = sha1\n"),
        )
        .unwrap();
        assert_eq!(
            verdict::compare(&source, &snapshot, &common),
            Verdict::StatOnly,
            "a sha1 repository that states its format"
        );
    })
}
