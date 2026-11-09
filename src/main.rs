//! Executable entry point for the `devscout` command-line interface.

#![cfg_attr(not(test), deny(clippy::too_many_lines, clippy::cognitive_complexity))]

fn main() {
    let mut argv = vec!["devscout".to_string()];
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(arg) => argv.push(arg),
            Err(_) => {
                eprintln!("devscout: arguments must be valid UTF-8; use symbol queries for non-UTF-8 source paths");
                std::process::exit(devscout_rs::exit::EXIT_USAGE);
            }
        }
    }
    devscout_rs::cli::dispatch(argv);
}
