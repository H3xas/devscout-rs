//! The one start a test uses for a Git process or the devscout binary, and
//! the one rule that claims a fresh test directory.
//!
//! A Git hook exports names such as `GIT_DIR` and `GIT_INDEX_FILE`. A test
//! that inherits them can read or write another repository, so every test
//! start removes those names first and then sets the fixture identity.

#![allow(dead_code)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::process::Command;

#[path = "test_process/command.rs"]
mod command;
#[path = "test_process/directory.rs"]
mod directory;
#[path = "test_process/inputs.rs"]
mod inputs;
#[path = "test_process/scope.rs"]
mod scope;
#[allow(unused_imports)]
pub use command::{TestChild, TestCommand};
#[allow(unused_imports)]
pub use directory::{claim_dir, fresh_dir, TestPath};
pub use inputs::{inputs_from, Inputs};
#[allow(unused_imports)]
pub use scope::{run_test, TestScope};

pub struct OwnedValue<T> {
    value: T,
    _owner: TestPath,
}

impl<T> OwnedValue<T> {
    pub fn new(value: T, owner: TestPath) -> Self {
        Self {
            value,
            _owner: owner,
        }
    }
}
impl<T> std::ops::Deref for OwnedValue<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}
impl<T> std::ops::DerefMut for OwnedValue<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}
impl<T: serde::Serialize> serde::Serialize for OwnedValue<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(serializer)
    }
}

/// The author and committer name every fixture commit carries.
pub const FIXTURE_NAME: &str = "devscout-test";

/// The author and committer address every fixture commit carries.
pub const FIXTURE_EMAIL: &str = "devscout-test@example.com";

pub fn inherited_name_starts_with(name: &OsStr, prefix: &[u8]) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        name.as_bytes().starts_with(prefix)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let head: Vec<u16> = name.encode_wide().take(prefix.len()).collect();
        head.len() == prefix.len()
            && head
                .iter()
                .zip(prefix)
                .all(|(&a, &b)| a <= 0x7f && (a as u8).eq_ignore_ascii_case(&b))
    }
    #[cfg(not(any(unix, windows)))]
    {
        name.to_str()
            .is_some_and(|text| text.as_bytes().starts_with(prefix))
    }
}

/// A command for `program` with every `GIT_` name in `vars` removed, then the
/// fixture configuration and identity set.
///
/// A value that the caller sets on the returned command wins, because a later
/// `env` call replaces the one set here.
pub fn clean_command_from<S: AsRef<OsStr>>(
    program: S,
    vars: &[(OsString, OsString)],
) -> TestCommand {
    let mut command = Command::new(program);
    for (name, _) in vars {
        if inherited_name_starts_with(name, b"GIT_") {
            command.env_remove(name);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", FIXTURE_NAME)
        .env("GIT_AUTHOR_EMAIL", FIXTURE_EMAIL)
        .env("GIT_COMMITTER_NAME", FIXTURE_NAME)
        .env("GIT_COMMITTER_EMAIL", FIXTURE_EMAIL);
    TestCommand::from_raw(command)
}

/// A command for `program` with the inherited environment cleaned.
pub fn clean_command<S: AsRef<OsStr>>(program: S) -> TestCommand {
    clean_command_from(program, &env::vars_os().collect::<Vec<_>>())
}

/// A Git command with every `GIT_` name in `vars` removed and automatic
/// maintenance off.
///
/// A commit can leave detached maintenance running, which adds and removes
/// files under `.git` while a test reads or deletes the repository. The
/// controls are command options because tests compare `.git/config` bytes and
/// set `GIT_CONFIG_COUNT` themselves.
pub fn git_command_from(vars: &[(OsString, OsString)]) -> TestCommand {
    let mut command = clean_command_from("git", vars);
    command.args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"]);
    command
}

/// A Git command with the inherited environment cleaned.
pub fn git_command() -> TestCommand {
    git_command_from(&env::vars_os().collect::<Vec<_>>())
}
