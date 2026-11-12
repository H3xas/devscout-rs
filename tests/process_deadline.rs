//! Subprocess deadline and pipe invariants.

mod test_process;

use std::io::{Read, Write};
use std::process::Stdio;
use std::time::Duration;

fn child(test: &str) -> (test_process::TestChild, test_process::TestPath) {
    let home = test_process::fresh_dir("process-deadline");
    let child = test_process::clean_command(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("DEADLINE_HELPER_CHILD", "1")
        .env("HOME", &home)
        .env("SCOUT_REGISTRY", home.join("repos.json"))
        .env("SCOUT_CONTENT_DB", home.join("content.db"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    (child, home)
}

#[test]
fn deadline_wait_captures_both_streams_beyond_pipe_capacity() {
    crate::test_process::run_test(None, || {
        const BYTES: usize = 256 * 1024;
        if std::env::var_os("DEADLINE_HELPER_CHILD").is_some() {
            std::io::stdout().write_all(&vec![0xa5; BYTES]).unwrap();
            std::io::stderr().write_all(&vec![0xf1; BYTES]).unwrap();
            return;
        }
        let (child, _home) = child("deadline_wait_captures_both_streams_beyond_pipe_capacity");
        let output = test_process::wait_with_output_deadline(child, Duration::from_secs(20));
        assert!(output.status.success());
        assert_eq!(output.stdout.iter().filter(|&&b| b == 0xa5).count(), BYTES);
        assert_eq!(output.stderr.iter().filter(|&&b| b == 0xf1).count(), BYTES);
    })
}

#[test]
fn deadline_wait_keeps_stdin_open_and_reports_the_limit() {
    crate::test_process::run_test(None, || {
        if std::env::var_os("DEADLINE_HELPER_CHILD").is_some() {
            std::io::stdin().read_exact(&mut [0]).unwrap();
            return;
        }
        let (child, _home) = child("deadline_wait_keeps_stdin_open_and_reports_the_limit");
        let result = std::panic::catch_unwind(|| {
            test_process::wait_with_output_deadline(child, Duration::from_secs(2))
        });
        let panic = result.expect_err("an open stdin read must reach the deadline");
        let message = panic.downcast_ref::<String>().unwrap();
        assert!(message.contains("did not exit within 2s"), "{message}");
    })
}
