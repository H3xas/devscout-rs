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

use std::process::Command;

/// A devscout start with the inherited environment cleaned.
pub fn devscout_command() -> Command {
    clean_command(env!("CARGO_BIN_EXE_devscout"))
}
