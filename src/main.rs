//! Executable entry point for the `devscout` command-line interface.

#![cfg_attr(not(test), deny(clippy::too_many_lines, clippy::cognitive_complexity))]

fn main() {
    devscout_rs::cli::dispatch(std::env::args().collect());
}
