//! The scratch directories of the fact-export harness: a name that an earlier
//! run left behind is never reopened.
//!

mod test_process;

#[path = "fact_export_support/mod.rs"]
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use support::Fixture;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = test_process::git_command()
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00+00:00")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00+00:00")
        .output()
        .expect("git must run");
    assert!(out.status.success(), "git {args:?} failed: {out:?}");
    String::from_utf8(out.stdout).expect("git stdout is UTF-8")
}

fn commit_all(dir: &Path) {
    git(dir, &["init", "-q"]);
    git(dir, &["config", "user.email", "fixture@example.com"]);
    git(dir, &["config", "user.name", "fixture"]);
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "earlier run"]);
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("create dest dir");
    for entry in fs::read_dir(src).expect("read source dir") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if entry.file_type().expect("entry type").is_dir() {
            copy_tree(&path, &dst.join(entry.file_name()));
        } else {
            fs::copy(&path, dst.join(entry.file_name())).expect("copy fixture file");
        }
    }
}

/// Every entry under `path` with its kind and content, so a comparison catches
/// a changed byte, a new file, a removed file and a retargeted link alike.
fn snapshot(path: &Path) -> Vec<(PathBuf, String, Vec<u8>)> {
    let mut entries = Vec::new();
    collect(path, path, &mut entries);
    entries.sort();
    entries
}

fn collect(root: &Path, path: &Path, entries: &mut Vec<(PathBuf, String, Vec<u8>)>) {
    let rel = path.strip_prefix(root).expect("under root").to_path_buf();
    let meta = fs::symlink_metadata(path).expect("stat a taken path");
    if meta.file_type().is_symlink() {
        let target = fs::read_link(path).expect("read link");
        entries.push((
            rel,
            "link".into(),
            target.into_os_string().into_encoded_bytes(),
        ));
    } else if meta.is_dir() {
        entries.push((rel, "dir".into(), Vec::new()));
        for entry in fs::read_dir(path).expect("read a taken dir") {
            collect(root, &entry.expect("dir entry").path(), entries);
        }
    } else {
        entries.push((
            rel,
            "file".into(),
            fs::read(path).expect("read a taken file"),
        ));
    }
}

fn assert_claims_after(wanted: &Path) {
    let name = wanted.file_name().unwrap().to_string_lossy().into_owned();
    let mut claims = Vec::new();
    for attempt in 1..=2 {
        let claimed = test_process::claim_dir(wanted.to_path_buf());
        assert_eq!(claimed, wanted.with_file_name(format!("{name}-{attempt}")));
        let meta = fs::symlink_metadata(&claimed).expect("stat the claimed dir");
        assert!(
            meta.is_dir() && !meta.file_type().is_symlink(),
            "{claimed:?}"
        );
        assert_eq!(fs::read_dir(&claimed).unwrap().count(), 0, "{claimed:?}");
        claims.push(claimed);
    }
}

#[test]
fn fact_export_scratch_ac_1_a_taken_name_of_any_kind_is_never_reopened() {
    crate::test_process::run_test(None, || {
        let parent = test_process::fresh_dir("scout-fact-export-claim");

        let repo = parent.join("taken-repo");
        fs::create_dir(&repo).unwrap();
        fs::write(repo.join("a.txt"), "earlier run\n").unwrap();
        commit_all(&repo);
        let head = git(&repo, &["rev-parse", "HEAD"]);
        let repo_before = snapshot(&repo);
        assert_claims_after(&repo);
        assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
        assert_eq!(git(&repo, &["status", "--porcelain"]), "");
        assert_eq!(snapshot(&repo), repo_before);

        let file = parent.join("taken-file");
        fs::write(&file, "earlier run\n").unwrap();
        assert_claims_after(&file);
        assert_eq!(fs::read(&file).unwrap(), b"earlier run\n");
    })
}

#[cfg(unix)]
#[test]
fn fact_export_scratch_ac_1_a_taken_link_to_a_directory_is_never_followed() {
    crate::test_process::run_test(None, || {
        let parent = test_process::fresh_dir("scout-fact-export-claim-link");
        let target = parent.join("target");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("a.txt"), "earlier run\n").unwrap();
        let link = parent.join("taken-link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let target_before = snapshot(&target);

        assert_claims_after(&link);
        assert_eq!(fs::read_link(&link).unwrap(), target);
        assert_eq!(snapshot(&target), target_before);
    })
}

#[test]
fn fact_export_scratch_ac_1_parallel_claims_of_one_name_get_distinct_directories() {
    crate::test_process::run_test(None, || {
        let parent = test_process::fresh_dir("scout-fact-export-claim-race");
        let wanted = parent.join("shared");
        let context = test_process::TestScope::current();
        let claims: Vec<test_process::TestPath> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| context.attach(|| test_process::claim_dir(wanted.clone()))))
                .collect();
            workers.into_iter().map(|w| w.join().unwrap()).collect()
        });
        let mut names: Vec<String> = claims
            .iter()
            .map(|c| c.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let mut expected: Vec<String> = std::iter::once("shared".to_string())
            .chain((1..8).map(|k| format!("shared-{k}")))
            .collect();
        expected.sort();
        assert_eq!(names, expected);
    })
}

#[test]
fn fact_export_scratch_ac_2_a_committed_copy_at_the_first_scratch_name_is_skipped() {
    crate::test_process::run_test(None, || {
        let parent = test_process::fresh_dir("export-collision");
        let first = parent.as_path().join("fixture");
        fs::create_dir(&first).unwrap();
        let planted = first.join("repo");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/fact-export/csharp");
        copy_tree(&source, &planted);
        commit_all(&planted);
        let before = snapshot(&first);
        let claimed = test_process::claim_dir(&first);
        assert_eq!(claimed, parent.as_path().join("fixture-1"));
        let fixture = Fixture::build_at(&source, "csharp", claimed);

        assert_eq!(
            git(&fixture.root, &["rev-list", "--count", "HEAD"]).trim(),
            "1"
        );
        assert_eq!(snapshot(&first), before, "the first name keeps its bytes");
    })
}
