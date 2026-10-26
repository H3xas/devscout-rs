//! The unit seam of the shared fixture directory rule.

use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::test_process::{fresh_dir, git_command};

fn unique_label(test: &str) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock is after the epoch")
        .as_nanos();
    format!("devscout-claim-{test}-{}-{stamp}", std::process::id())
}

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

fn first_base_name(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("{label}-{}-0", std::process::id()))
}

#[test]
fn fixture_dir_claim_ac_2_the_unit_seam_skips_a_taken_base_name() {
    let label = unique_label("unit");
    let first = first_base_name(&label);
    fs::create_dir(&first).expect("the first base name of the label is free");
    let planted_head = commit_repo(&first);

    let claimed = fresh_dir(&label);
    let expected = first.with_file_name(format!(
        "{}-1",
        first.file_name().expect("a base name").to_string_lossy()
    ));
    assert_eq!(claimed, expected, "the taken base name is not skipped");
    assert_eq!(
        claimed.parent(),
        Some(std::env::temp_dir().as_path()),
        "the claimed directory is not under the system temporary folder"
    );
    assert_eq!(
        fs::read_dir(&claimed)
            .expect("read the claimed directory")
            .count(),
        0,
        "the claimed directory is not empty"
    );

    let second = fresh_dir(&label);
    let expected_second = std::env::temp_dir().join(format!("{label}-{}-1", std::process::id()));
    assert_eq!(
        second, expected_second,
        "the second call does not use the next serial"
    );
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
}
