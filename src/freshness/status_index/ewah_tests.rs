use std::fs;
use std::path::{Path, PathBuf};

use super::fixtures::*;
use super::verdict::Verdict;
use super::{frame, split, verdict, Outcome};
use crate::freshness::status::shared_status_paths;

#[derive(Clone, Copy, Debug)]
enum Shape {
    Boundary(usize),
    Deletions,
    Replacements,
}

fn shape_repo(shape: Shape) -> crate::test_process::TestPath {
    let root = scratch("ewah-shape");
    git(&root, &["init", "-q", "-b", "main", "."]);
    git(&root, &["config", "splitIndex.maxPercentChange", "100"]);
    let count = match shape {
        Shape::Boundary(count) => count,
        _ => 193,
    };
    for i in 0..count {
        let name = format!("f{i:03}.txt");
        write(&root, &name, "original\n");
        touch_ago(&root, &[&name], 120);
    }
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    git(&root, &["update-index", "--split-index"]);
    if !matches!(shape, Shape::Boundary(_)) {
        git(&root, &["update-index", "--split-index"]);
        let names: Vec<String> = (64..129).map(|i| format!("f{i:03}.txt")).collect();
        let mut args = if matches!(shape, Shape::Deletions) {
            vec!["rm", "-q", "--"]
        } else {
            for name in &names {
                write(&root, name, "replacement\n");
            }
            vec!["add", "--"]
        };
        args.extend(names.iter().map(String::as_str));
        git(&root, &args);
    }
    for i in 0..count {
        let name = format!("f{i:03}.txt");
        if root.join(&name).exists() {
            touch(&root, &[&name]);
        }
    }
    if matches!(shape, Shape::Boundary(_)) {
        git(&root, &["update-index", "-q", "--refresh"]);
        for i in 0..count {
            touch_ago(&root, &[&format!("f{i:03}.txt")], 60);
        }
    }
    fs::create_dir(root.join(".git/scout")).unwrap();
    settle(&root);
    root
}

fn link(index: &frame::Frame) -> &[u8] {
    &index
        .extensions
        .iter()
        .find(|e| e.name() == b"link")
        .unwrap()
        .payload
}

#[derive(Debug)]
struct EncodedBitmap {
    bits: usize,
    runs: Vec<(bool, usize, usize)>,
}

fn encoded_bitmaps(index: &frame::Frame) -> [EncodedBitmap; 2] {
    let payload = link(index);
    let mut at = 20;
    std::array::from_fn(|_| {
        let bits = u32::from_be_bytes(payload[at..at + 4].try_into().unwrap()) as usize;
        let count = u32::from_be_bytes(payload[at + 4..at + 8].try_into().unwrap()) as usize;
        at += 8;
        let words: Vec<u64> = payload[at..at + 8 * count]
            .as_chunks::<8>()
            .0
            .iter()
            .map(|w| u64::from_be_bytes(*w))
            .collect();
        at += 8 * count + 4;
        let mut i = 0;
        let mut runs = Vec::new();
        while i < count {
            let word = words[i];
            let literals = (word >> 33) as usize;
            runs.push((
                word & 1 != 0,
                ((word >> 1) & 0xffff_ffff) as usize,
                literals,
            ));
            i += 1 + literals;
        }
        assert_eq!(i, count);
        EncodedBitmap { bits, runs }
    })
}

fn assert_shape(source: &[u8], shape: Shape) {
    let index = frame::parse(source).unwrap();
    let bitmaps = encoded_bitmaps(&index);
    let selected = if matches!(shape, Shape::Deletions) {
        0
    } else {
        1
    };
    let bitmap = &bitmaps[selected];
    assert!(
        bitmap.runs.iter().any(|&(set, count, _)| set && count > 0),
        "{shape:?}: {bitmaps:?}"
    );
    match shape {
        Shape::Boundary(count) => assert_eq!(bitmap.bits, count),
        _ => {
            assert_eq!(bitmap.bits, 129);
            assert!(
                bitmap.runs.iter().enumerate().any(|(i, &(set, count, _))| {
                    !set && count > 0 && bitmap.runs[i..].iter().any(|r| r.2 > 0)
                }),
                "{shape:?}: {bitmaps:?}"
            );
        }
    }
    if !matches!(shape, Shape::Boundary(64)) {
        assert_ne!(bitmap.bits % 64, 0, "{shape:?}");
    }
}

fn shapes() -> [Shape; 4] {
    [
        Shape::Boundary(64),
        Shape::Boundary(65),
        Shape::Deletions,
        Shape::Replacements,
    ]
}

fn whole_index(root: &Path, source: &[u8]) -> Vec<u8> {
    let path = scratch("ewah-whole").join("index");
    fs::write(&path, source).unwrap();
    git_with_index(root, &path, &["update-index", "--no-split-index"]);
    fs::read(path).unwrap()
}

#[test]
fn split_ewah_ac_1_git_written_runs_reconstruct_the_whole_index() {
    crate::test_process::run_test(None, || {
        for shape in shapes() {
            let root = shape_repo(shape);
            let source = fs::read(root.join(".git/index")).unwrap();
            assert_shape(&source, shape);
            let whole = frame::parse(&whole_index(&root, &source)).unwrap();
            let rebuilt =
                split::resolve(frame::parse(&source).unwrap(), &root.join(".git")).unwrap();
            let expected_paths: Vec<Vec<u8>> = (0..match shape {
                Shape::Boundary(n) => n,
                _ => 193,
            })
                .filter(|i| !matches!(shape, Shape::Deletions) || !(64..129).contains(i))
                .map(|i| format!("f{i:03}.txt").into_bytes())
                .collect();
            assert_eq!(
                rebuilt
                    .entries
                    .iter()
                    .map(|e| e.path.clone())
                    .collect::<Vec<_>>(),
                expected_paths
            );
            let meaning = |entries: Vec<frame::Entry>| {
                entries
                    .into_iter()
                    .map(|e| (e.masked_head(), e.extended, e.path, e.stage))
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                meaning(rebuilt.entries),
                meaning(whole.entries),
                "{shape:?}"
            );
        }
    })
}

fn shared_bytes(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    shared_indexes(root)
        .into_iter()
        .map(|path| {
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect()
}

#[test]
fn split_ewah_ac_3_shape_reads_preserve_answers_and_real_inputs() {
    crate::test_process::run_test(None, || {
        for shape in shapes() {
            let root = shape_repo(shape);
            let before = real_index_state(&root);
            assert_shape(&before.0, shape);
            let shared = shared_bytes(&root);
            assert_eq!(shared.len(), 1);
            for round in 1..=2 {
                let shared_answer = shared_status_paths(&root, &all(), None);
                assert_eq!(
                    private(&root, None),
                    Outcome::Private(shared_answer),
                    "{shape:?} round {round}"
                );
                assert_eq!(copies(&root).len(), 1, "{shape:?} round {round}");
                assert_eq!(real_index_state(&root), before, "{shape:?} round {round}");
                assert_eq!(shared_bytes(&root), shared, "{shape:?} round {round}");
            }
        }
    })
}

#[test]
fn split_ewah_ac_4_malformed_bitmaps_stop_before_reconstruction() {
    crate::test_process::run_test(None, || {
        let root = shape_repo(Shape::Deletions);
        let source = fs::read(root.join(".git/index")).unwrap();
        let parsed = frame::parse(&source).unwrap();
        let payload = link(&parsed);
        let delete_words = u32::from_be_bytes(payload[24..28].try_into().unwrap()) as usize;
        let replace_at = 20 + 8 + delete_words * 8 + 4;
        let mut cases = Vec::new();
        for cut in [20, 27, 28 + delete_words * 8 - 1, payload.len() - 1] {
            cases.push(("truncated storage", payload[..cut].to_vec()));
        }
        let mut missing_literal = payload.to_vec();
        missing_literal[28..36].copy_from_slice(&(10u64 << 33).to_be_bytes());
        cases.push(("missing literals", missing_literal));
        let mut oversized = payload.to_vec();
        oversized[20..24].copy_from_slice(&194u32.to_be_bytes());
        cases.push(("oversized bit count", oversized));
        let mut overlap = payload[..replace_at].to_vec();
        overlap.extend_from_slice(&payload[20..replace_at]);
        cases.push(("overlapping delete and replace", overlap));
        for (label, bytes) in cases {
            let mut changed = parsed.clone();
            changed
                .extensions
                .iter_mut()
                .find(|e| e.name() == b"link")
                .unwrap()
                .payload = bytes;
            assert_eq!(
                split::resolve(changed, &root.join(".git")),
                Err(frame::Stop),
                "{label}"
            );
        }
        assert!(split::resolve(parsed, &root.join(".git")).is_ok());
        assert!(matches!(
            verdict::compare(&source, &whole_index(&root, &source), &root.join(".git")),
            Verdict::StatOnly
        ));
    })
}
