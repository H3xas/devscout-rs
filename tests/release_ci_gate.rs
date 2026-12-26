//! The release check of the CI result, without a network.

mod test_process;

use std::io::Write;
use std::path::Path;
use std::process::{Output, Stdio};

use serde_json::{json, Value};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const OTHER: &str = "89abcdef0123456789abcdef0123456789abcdef";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn run(number: u64, status: &str, conclusion: Value) -> Value {
    json!({
        "head_sha": COMMIT,
        "event": "push",
        "path": ".github/workflows/ci.yml",
        "run_number": number,
        "status": status,
        "conclusion": conclusion,
        "html_url": format!("https://example.invalid/runs/{number}"),
    })
}

fn passed(number: u64) -> Value {
    run(number, "completed", json!("success"))
}

fn with(mut run: Value, key: &str, value: &str) -> Value {
    run[key] = json!(value);
    run
}

fn list(runs: &[Value]) -> String {
    json!({ "total_count": runs.len(), "workflow_runs": runs }).to_string()
}

fn check(stdin: &str, waiver: &str) -> Output {
    let mut child = test_process::clean_command("python3")
        .arg("-B")
        .arg(root().join("tools/check-ci-result.py"))
        .arg(COMMIT)
        .env("RELEASE_CI_WAIVER", waiver)
        .env_remove("GITHUB_STEP_SUMMARY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("python3 must run");
    let mut input = child.stdin.take().unwrap();
    input.write_all(stdin.as_bytes()).unwrap();
    drop(input);
    child.wait_with_output().unwrap()
}

fn accepted(stdin: &str, waiver: &str) -> String {
    let out = check(stdin, waiver);
    assert_eq!(out.status.code(), Some(0), "{stdin}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn refused(stdin: &str, waiver: &str, reason: &str) {
    let out = check(stdin, waiver);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stdin}: {out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(stderr.starts_with("release refused: "), "{stderr}");
    assert!(stderr.contains(reason), "missing {reason:?}: {stderr}");
}

#[test]
fn release_ci_ac_6_passes_on_the_newest_push_run() {
    crate::test_process::run_test(None, || {
        let failed = |number| run(number, "completed", json!("failure"));
        let out = accepted(&list(&[passed(7)]), "");
        assert!(out.contains(COMMIT) && out.contains("runs/7"), "{out}");
        // The number decides, not the order of the list.
        accepted(&list(&[failed(6), passed(7)]), "");
        refused(&list(&[passed(6), failed(7)]), "", "failure");
        let pull_request = with(failed(8), "event", "pull_request");
        accepted(&list(&[pull_request, passed(7)]), "");
    })
}

#[test]
fn release_ci_ac_6_refuses_each_other_result() {
    crate::test_process::run_test(None, || {
        for conclusion in ["failure", "cancelled", "timed_out", "skipped", "neutral"] {
            let runs = list(&[run(7, "completed", json!(conclusion))]);
            refused(&runs, "", conclusion);
        }
        for status in ["queued", "in_progress", "waiting"] {
            refused(&list(&[run(7, status, Value::Null)]), "", status);
        }
        refused(&list(&[]), "", "no push run");
        for (key, value) in [
            ("event", "pull_request"),
            ("event", "workflow_dispatch"),
            ("head_sha", OTHER),
            ("path", ".github/workflows/release.yml"),
        ] {
            refused(&list(&[with(passed(7), key, value)]), "", "no push run");
        }
    })
}

#[test]
fn release_ci_ac_6_refuses_an_unreadable_list() {
    crate::test_process::run_test(None, || {
        let waiver = format!("{COMMIT} no runner is available");
        let partial = json!({ "total_count": 2, "workflow_runs": [passed(7)] });
        // An unreadable row must not count as an older run.
        for (key, value) in [
            ("run_number", json!(true)),
            ("run_number", json!("9")),
            ("run_number", json!(9.5)),
            ("run_number", Value::Null),
            ("run_number", json!(0)),
            ("run_number", json!(-1)),
            // The number of the other run, whatever started this one.
            ("run_number", json!(7)),
            ("status", Value::Null),
            ("conclusion", json!(1)),
            ("event", json!(["push"])),
            ("head_sha", Value::Null),
            ("path", json!({})),
            ("html_url", json!(0)),
        ] {
            let mut odd = run(9, "completed", json!("failure"));
            odd[key] = value;
            for runs in [[passed(7), odd.clone()], [odd, passed(7)]] {
                refused(&list(&runs), "", "unreadable");
                refused(&list(&runs), &waiver, "unreadable");
            }
        }
        let same_number = with(passed(7), "event", "pull_request");
        refused(&list(&[passed(7), same_number]), &waiver, "unreadable");
        let mut unnumbered = passed(7);
        unnumbered.as_object_mut().unwrap().remove("run_number");
        for (stdin, reason) in [
            (String::new(), "unreadable"),
            ("not json".to_string(), "unreadable"),
            ("[]".to_string(), "unreadable"),
            ("{}".to_string(), "unreadable"),
            (json!({ "message": "Not Found" }).to_string(), "unreadable"),
            (list(&[json!(null)]), "unreadable"),
            (list(&[unnumbered]), "unreadable"),
            (partial.to_string(), "incomplete: 1 of 2"),
        ] {
            refused(&stdin, "", reason);
            refused(&stdin, &waiver, reason);
        }
    })
}

#[test]
fn release_ci_ac_6_waiver_for_one_commit() {
    crate::test_process::run_test(None, || {
        let waiver = format!("{COMMIT} no macOS runner is available");
        let cancelled = list(&[run(7, "completed", json!("cancelled"))]);
        for (stdin, result) in [(&cancelled, "cancelled"), (&list(&[]), "no push run")] {
            let out = accepted(stdin, &waiver);
            assert!(out.contains(result), "{out}");
            assert!(out.contains("Waived: no macOS runner is available"));
        }
        // A passed run needs no waiver, so none is reported.
        assert!(!accepted(&list(&[passed(7)]), &waiver).contains("Waived"));
        let other = format!("{OTHER} no macOS runner is available");
        refused(&cancelled, &other, "names another commit");
        for malformed in [
            COMMIT.to_string(),
            format!("{COMMIT} "),
            format!("{} short", &COMMIT[..12]),
            format!("{} upper case", COMMIT.to_uppercase()),
            "yes".to_string(),
            format!("{COMMIT} first\n::notice::second"),
        ] {
            refused(&cancelled, &malformed, "must be a full commit id");
        }
    })
}

#[cfg(unix)]
#[test]
fn release_ci_ac_6_each_attempt_reads_the_result_again() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_process::run_test(None, || {
        let dir = test_process::fresh_dir("release-ci-script");
        let (answer, asked) = (dir.join("answer.json"), dir.join("asked"));
        let git = format!("test \"$*\" = 'rev-parse HEAD^{{commit}}' && echo {COMMIT}");
        let gh = format!(
            "echo \"$*\" >> '{}'; cat '{}'",
            asked.display(),
            answer.display()
        );
        for (name, body) in [("git", git), ("gh", gh)] {
            std::fs::write(dir.join(name), format!("#!/bin/sh\n{body}\n")).unwrap();
            let mode = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(dir.join(name), mode).unwrap();
        }
        let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
        let attempt = || {
            test_process::clean_command("bash")
                .arg("tools/require-passed-ci.sh")
                .current_dir(root())
                .env("PATH", &path)
                .env("PYTHONDONTWRITEBYTECODE", "1")
                .env("GITHUB_REPOSITORY", "owner/name")
                .env_remove("GITHUB_STEP_SUMMARY")
                .env_remove("RELEASE_CI_WAIVER")
                .output()
                .unwrap()
        };
        std::fs::write(&answer, list(&[passed(7)])).unwrap();
        let first = attempt();
        assert!(first.status.success(), "{first:?}");
        let failed = run(8, "completed", json!("failure"));
        std::fs::write(&answer, list(&[passed(7), failed])).unwrap();
        let again = attempt();
        assert!(!again.status.success(), "{again:?}");
        std::fs::remove_file(&answer).unwrap();
        assert!(!attempt().status.success(), "a failed request passed");
        let request = format!(
            "api repos/owner/name/actions/workflows/ci.yml/runs?head_sha={COMMIT}&event=push&per_page=100"
        );
        let asked = std::fs::read_to_string(&asked).unwrap();
        assert_eq!(asked.lines().collect::<Vec<_>>(), [request.as_str(); 3]);
    })
}

#[test]
fn release_ci_ac_6_the_step_summary_repeats_the_result() {
    crate::test_process::run_test(None, || {
        let summary = test_process::fresh_dir("release-ci-summary").join("summary.md");
        let mut child = test_process::clean_command("python3")
            .arg("-B")
            .arg(root().join("tools/check-ci-result.py"))
            .arg(COMMIT)
            .env("RELEASE_CI_WAIVER", format!("{COMMIT} no runner"))
            .env("GITHUB_STEP_SUMMARY", summary.as_os_str())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("python3 must run");
        let mut input = child.stdin.take().unwrap();
        input.write_all(list(&[]).as_bytes()).unwrap();
        drop(input);
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let written = std::fs::read(&summary).unwrap();
        assert_eq!(written, out.stdout);
        assert!(String::from_utf8(written).unwrap().contains("no runner"));
    })
}
