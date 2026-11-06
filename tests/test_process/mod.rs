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
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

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
/// The process id and a counter of this process keep two starts of one run
/// apart, so no start reads a store that another start wrote.
fn fresh_home() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let home = env::temp_dir().join(format!(
        "devscout-test-home-{}-{serial}",
        std::process::id()
    ));
    std::fs::create_dir_all(&home).expect("a temporary HOME is writable");
    home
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
