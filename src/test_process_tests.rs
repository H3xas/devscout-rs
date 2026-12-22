//! The unit seam of the shared fixture directory rule.

use std::fs;
use std::path::Path;

use crate::test_process::{fresh_dir, git_command};

fn run_git(dir: &Path, args: &[&str]) -> String {
    let output = git_command()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must run");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("git output is utf-8")
        .trim()
        .to_string()
}

fn commit_repo(dir: &Path) -> String {
    run_git(dir, &["init", "-q"]);
    run_git(dir, &["config", "user.email", "fixture@example.invalid"]);
    run_git(dir, &["config", "user.name", "fixture"]);
    fs::write(dir.join("planted.txt"), "earlier run\n").expect("write the planted file");
    run_git(dir, &["add", "."]);
    run_git(dir, &["commit", "-q", "-m", "planted"]);
    run_git(dir, &["rev-parse", "HEAD"])
}

#[test]
fn fixture_git_starts_no_background_maintenance() {
    crate::test_process::run_test(None, || {
        let dir = fresh_dir("no-maintenance");
        commit_repo(&dir);
        let linked = fresh_dir("no-maintenance-linked");
        run_git(
            &dir,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                linked.to_str().unwrap(),
            ],
        );
        for root in [&dir, &linked] {
            let output = git_command()
                .args(["commit", "-q", "--allow-empty", "-m", "traced"])
                .env("GIT_TRACE", "1")
                .current_dir(root)
                .output()
                .expect("git must run");
            let trace = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{trace}");
            assert!(trace.contains("commit"), "git wrote no trace: {trace}");
            for background in ["maintenance run", "gc --auto"] {
                assert!(
                    !trace.contains(background),
                    "a fixture commit started `git {background}`: {trace}"
                );
            }
        }
    })
}

#[test]
fn fixture_dir_claim_ac_2_the_unit_seam_skips_a_taken_base_name() {
    crate::test_process::run_test(None, || {
        let parent = fresh_dir("unit-claims");
        let first = parent.as_path().join("taken");
        fs::create_dir(&first).expect("the first base name of the label is free");
        let planted_head = commit_repo(&first);

        let claimed = crate::test_process::claim_dir(&first);
        let expected = first.with_file_name(format!(
            "{}-1",
            first.file_name().expect("a base name").to_string_lossy()
        ));
        assert_eq!(claimed, expected, "the taken base name is not skipped");
        assert_eq!(
            claimed.parent(),
            Some(parent.as_path()),
            "the claimed directory is not under the system temporary folder"
        );
        assert_eq!(
            fs::read_dir(&claimed)
                .expect("read the claimed directory")
                .count(),
            0,
            "the claimed directory is not empty"
        );

        let second = fresh_dir("second");
        assert_ne!(claimed, second);
        assert_eq!(
            fs::read_dir(&second)
                .expect("read the second directory")
                .count(),
            0,
            "the second directory is not empty"
        );

        assert_eq!(
            run_git(&first, &["rev-parse", "HEAD"]),
            planted_head,
            "the planted repository lost its head"
        );
        assert_eq!(
            run_git(&first, &["status", "--porcelain"]),
            "",
            "the planted repository is not clean"
        );
    })
}

#[test]
fn fixture_cleanup_ac_1_drop_final_derived_owner_removes_nested_tree() {
    crate::test_process::run_test(None, || {
        let dir = fresh_dir("nested-drop");
        let raw = dir.as_path().to_path_buf();
        let clone = dir.clone();
        let nested = dir.join("nested/child");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("data"), "owned").unwrap();
        let canonical = nested.canonicalize().unwrap();
        drop(dir);
        drop(clone);
        drop(nested);
        assert!(raw.is_dir());
        assert_eq!(fs::read_to_string(canonical.join("data")).unwrap(), "owned");
        drop(canonical);
        assert!(!raw.exists());
    });
}

#[test]
fn fixture_cleanup_ac_1_caught_panic_removes_partial_nested_tree() {
    crate::test_process::run_test(None, || {
        let mut raw = None;
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let dir = fresh_dir("partial-construction");
            raw = Some(dir.as_path().to_path_buf());
            let nested = dir.join("nested/child");
            fs::create_dir_all(&nested).unwrap();
            fs::write(nested.join("data"), "owned").unwrap();
            assert!(dir.is_dir());
            panic!("partial fixture construction");
        }));
        assert!(caught.is_err());
        assert!(!raw.unwrap().exists());
    });
}
