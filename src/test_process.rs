//! The one start a test uses for a Git process or the devscout binary.
//!
//! A Git hook exports names such as `GIT_DIR` and `GIT_INDEX_FILE`. A test
//! that inherits them can read or write another repository, so every test
//! start removes those names first and then sets the fixture identity.

use std::env;
use std::ffi::{OsStr, OsString};
use std::process::Command;

/// The author and committer name every fixture commit carries.
pub const FIXTURE_NAME: &str = "devscout-test";

/// The author and committer address every fixture commit carries.
pub const FIXTURE_EMAIL: &str = "devscout-test@example.com";

fn is_inherited_git_name(name: &OsStr) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        name.as_bytes().starts_with(b"GIT_")
    }
    #[cfg(not(unix))]
    {
        name.to_str().is_some_and(|text| text.starts_with("GIT_"))
    }
}

/// A command for `program` with every `GIT_` name in `vars` removed, then the
/// fixture configuration and identity set.
///
/// A value that the caller sets on the returned command wins, because a later
/// `env` call replaces the one set here.
pub fn clean_command_from<S: AsRef<OsStr>>(program: S, vars: &[(OsString, OsString)]) -> Command {
    let mut command = Command::new(program);
    for (name, _) in vars {
        if is_inherited_git_name(name) {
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
    command
}

/// A command for `program` with the inherited environment cleaned.
pub fn clean_command<S: AsRef<OsStr>>(program: S) -> Command {
    clean_command_from(program, &env::vars_os().collect::<Vec<_>>())
}

/// A Git command with the inherited environment cleaned.
pub fn git_command() -> Command {
    clean_command("git")
}
