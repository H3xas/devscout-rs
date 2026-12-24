// One call of a query verb, captured: its exit status and the text it writes
// to stdout and to stderr. A single call prints the capture and exits with its
// status; a `batch` line puts the same capture in its record. Both go through
// this one function, so a batch answer cannot drift from the single call.

use std::borrow::Cow;
use std::path::Path;

use crate::exit::{EXIT_FAILURE, EXIT_OK};
use crate::printable::block;
use crate::usage;

use super::answer::{
    emit_freshness_warning, emit_zero_hit_note, ZERO_HIT_FIND, ZERO_HIT_IMPACT, ZERO_HIT_TESTS,
};
use super::arg_scan::{self, Answer as ScanAnswer};
use super::args::first_positional;
use super::coverage::cmd_tests;
use super::find::cmd_find;
use super::impact::cmd_impact;
use super::read::cmd_read;
use super::refs::cmd_refs;
use super::root::apply_global_options;
use super::session;

/// The verbs a call answers here, and the only verbs a batch line can run.
pub(crate) const QUERY_VERBS: [&str; 5] = ["find", "refs", "read", "impact", "tests"];

// The argument scan reads the verb at index 1, after a program name nothing
// prints.
const PROGRAM: &str = "devscout";

/// What one call printed and the status it ended with.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Captured {
    pub(crate) code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Captured {
    fn stdout_line(mut self, code: i32, text: &str) -> Captured {
        self.code = code;
        self.stdout.push_str(text);
        self.stdout.push('\n');
        self
    }
}

/// The verb of an argument list without its program name: the first argument
/// after the leading `-C <dir>` pairs, read as text only.
pub(crate) fn verb_of(argv: &[String]) -> Option<&str> {
    let mut idx = 0;
    while argv.get(idx).map(String::as_str) == Some("-C") {
        idx += 2;
    }
    argv.get(idx).map(String::as_str)
}

/// Whether the argument list names one of [`QUERY_VERBS`].
pub(crate) fn is_query_call(argv: &[String]) -> bool {
    verb_of(argv).is_some_and(|verb| QUERY_VERBS.contains(&verb))
}

/// Runs one query call from `start_dir`. `argv` is the argument list without
/// the program name, as a single call gets it.
///
/// The renderers escape repository text where they print it. The pass here
/// covers a field that a renderer passes on unescaped; it leaves out a JSON
/// answer, whose strings hold the exact text.
pub(crate) fn query_call(start_dir: &Path, argv: &[String]) -> Captured {
    let mut call = run_call(start_dir, argv);
    let json = verb_of(argv) != Some("find")
        && argv.iter().any(|arg| arg == "--json")
        && call.stdout.starts_with('{');
    if !json {
        make_printable(&mut call.stdout);
    }
    make_printable(&mut call.stderr);
    call
}

fn make_printable(text: &mut String) {
    let escaped = match block(text) {
        Cow::Owned(escaped) => escaped,
        Cow::Borrowed(_) => return,
    };
    *text = escaped;
}

fn run_call(start_dir: &Path, argv: &[String]) -> Captured {
    if argv.iter().any(|arg| arg.contains('\0')) {
        return Captured {
            code: crate::exit::EXIT_USAGE,
            stdout: String::new(),
            stderr: "devscout: arguments must not contain NUL bytes\n".to_string(),
        };
    }
    session::start_call();
    let mut args = Vec::with_capacity(argv.len() + 1);
    args.push(PROGRAM.to_string());
    args.extend_from_slice(argv);
    let call = Captured::default();
    let (cwd, args) = match apply_global_options(start_dir, &args) {
        Ok(v) => v,
        Err(e) => return call.stdout_line(EXIT_FAILURE, &format!("error: {e}")),
    };
    // The shared scan answers help or a refusal before any verb runs, so no
    // verb parser reads an argument it does not declare.
    match arg_scan::scan(&args) {
        ScanAnswer::Run => {}
        ScanAnswer::Help(text) => return call.stdout_line(EXIT_OK, &text),
        ScanAnswer::Refuse {
            text,
            code,
            on_stderr,
        } => {
            let mut call = call;
            call.code = code;
            let stream = if on_stderr {
                &mut call.stderr
            } else {
                &mut call.stdout
            };
            stream.push_str(&text);
            stream.push('\n');
            return call;
        }
    }
    let rest = &args[2..];
    let (code, out, note, query) = match args.get(1).map(String::as_str) {
        Some("refs") => {
            let (code, out, note) = cmd_refs(&cwd, rest);
            (code, out, note, first_positional(rest).map(str::to_string))
        }
        Some("read") => {
            let (code, out, note) = cmd_read(&cwd, rest);
            (code, out, note, first_positional(rest).map(str::to_string))
        }
        Some("impact") => {
            let (code, out) = cmd_impact(&cwd, rest);
            (code, out, Some(ZERO_HIT_IMPACT.into()), None)
        }
        Some("tests") => {
            let (code, out) = cmd_tests(&cwd, rest);
            (code, out, Some(ZERO_HIT_TESTS.into()), None)
        }
        Some("find") => {
            // `--resources` is parsed out first, then every remaining argument
            // becomes one space-joined query.
            let resources = rest.iter().any(|a| a == "--resources");
            let query = rest
                .iter()
                .filter(|a| a.as_str() != "--resources")
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            let (code, out) = cmd_find(&cwd, &query, resources);
            (code, out, Some(ZERO_HIT_FIND.into()), Some(query))
        }
        _ => {
            let mut call = call;
            call.code = EXIT_FAILURE;
            call.stderr.push_str(usage::COMMANDS_USAGE);
            call.stderr.push('\n');
            return call;
        }
    };
    let mut call = call.stdout_line(code, &out);
    emit_freshness_warning(&mut call.stderr, &cwd);
    emit_zero_hit_note(
        &mut call.stderr,
        code,
        note.as_ref(),
        &cwd,
        query.as_deref(),
    );
    call
}
