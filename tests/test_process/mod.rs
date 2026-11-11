//! The test-start helpers shared by integration tests.
//!
//! The removal rule lives once, in `src/test_process.rs`, which the library
//! uses for its own unit tests. An integration test links a library built
//! without that module, so it includes the same file by path and adds the
//! binary start, whose path variable exists only for an integration target.

#![allow(dead_code)]

#[path = "../../src/test_process.rs"]
mod shared;

pub use shared::*;

use std::env;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::{Child, Command, Output};
use std::time::{Duration, Instant};

pub fn wait_with_output_deadline(mut child: Child, limit: Duration) -> Output {
    fn reader(mut pipe: impl std::io::Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).expect("read child output");
            bytes
        })
    }

    let deadline = Instant::now() + limit;
    let stdin = child.stdin.take();
    let stdout = reader(child.stdout.take().expect("piped stdout"));
    let stderr = reader(child.stderr.take().expect("piped stderr"));
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll child") {
            break status;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            let _ = child.kill();
            break child.wait().expect("reap child after deadline");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    drop(stdin);
    let output = Output {
        status,
        stdout: stdout.join().expect("join stdout reader"),
        stderr: stderr.join().expect("join stderr reader"),
    };
    assert!(
        !timed_out,
        "child {} did not exit within {limit:?}",
        child.id()
    );
    output
}

pub(crate) fn is_inherited_scout_name(name: &OsStr) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        name.as_bytes().starts_with(b"SCOUT_")
    }
    #[cfg(not(unix))]
    {
        name.to_str().is_some_and(|text| text.starts_with("SCOUT_"))
    }
}

/// An empty folder for the `HOME` of one start.
///
/// The shared rule keeps two starts of one run apart, so no start reads a
/// store that another start wrote.
fn fresh_home() -> PathBuf {
    shared::fresh_dir("devscout-test-home")
}

/// A devscout start with the inherited environment cleaned.
pub fn devscout_command() -> Command {
    devscout_command_from(&env::vars_os().collect::<Vec<_>>())
}

/// A devscout start built from `vars`: every `GIT_` and `SCOUT_` name removed,
/// the fixture Git identity set, and `HOME` set to a fresh empty folder.
///
/// A value that the caller sets on the returned command wins, because a later
/// `env` call replaces the one set here.
pub fn devscout_command_from(vars: &[(OsString, OsString)]) -> Command {
    let mut command = clean_command_from(env!("CARGO_BIN_EXE_devscout"), vars);
    for (name, _) in vars {
        if is_inherited_scout_name(name) {
            command.env_remove(name);
        }
    }
    command.env("HOME", fresh_home());
    command
}
