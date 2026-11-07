// The `batch` verb: many query calls in one process, so a caller with many
// lookups pays for one graph read and one index build per root rather than
// one per call.
//
// Each stdin line is one JSON array, the argument list a single call gets
// after the program name. Each line gets one JSON record on stdout, in input
// order, flushed before the next line is read, so a caller can write one line
// and wait for its answer. The record carries the exit status, stdout and
// stderr of the single call with the same arguments, made through the same
// call function.
//
// A line is not trusted. Anything other than an array of one or more strings,
// and any verb outside the five query verbs, gets the one usage record and
// runs nothing: a line cannot map, clear or write.

use std::io::{self, BufRead, Write};
use std::path::Path;

use serde_json::Value;

use crate::exit::{EXIT_FAILURE, EXIT_OK, EXIT_USAGE};
use crate::experimental::{self, Switch};
use crate::usage::BATCH_USAGE;

use super::call::{self, Captured};
use super::session;

/// The version of the record shape, separate from the query answers' own.
const RECORD_SCHEMA_VERSION: u32 = 1;

const OFF: &str = "error: `batch` is Experimental; set SCOUT_EXPERIMENTAL=batch to turn it on";

/// Why a batch stopped before the end of its input.
#[derive(Debug)]
pub(crate) enum Stop {
    /// Stdin could not be read.
    Read(io::Error),
    /// Stdout is closed; nothing more can reach the caller.
    Write,
}

/// Runs `batch` from `start_dir` and returns the process status.
pub(crate) fn cmd_batch(start_dir: &Path, args: &[String]) -> i32 {
    let switch = Switch::parse(std::env::var_os(experimental::VARIABLE).as_deref());
    if switch == Switch::Malformed {
        return refuse(EXIT_FAILURE, experimental::MALFORMED);
    }
    if !switch.allows("batch") {
        return refuse(EXIT_FAILURE, OFF);
    }
    if !args.is_empty() {
        return refuse(EXIT_USAGE, BATCH_USAGE);
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    match run(start_dir, &mut stdin.lock(), &mut stdout.lock()) {
        Ok(()) | Err(Stop::Write) => EXIT_OK,
        Err(Stop::Read(e)) => {
            let _ = writeln!(io::stderr().lock(), "error: cannot read stdin: {e}");
            EXIT_FAILURE
        }
    }
}

// A refusal prints on stdout, as every query verb's refusal does.
fn refuse(code: i32, text: &str) -> i32 {
    let _ = writeln!(io::stdout().lock(), "{text}");
    code
}

/// Answers every line of `input` on `output`, one record per line.
pub(crate) fn run(
    start_dir: &Path,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> Result<(), Stop> {
    let _batch = session::enter_batch();
    let mut line_bytes = Vec::new();
    let mut number: u64 = 0;
    loop {
        line_bytes.clear();
        if input
            .read_until(b'\n', &mut line_bytes)
            .map_err(Stop::Read)?
            == 0
        {
            return Ok(());
        }
        if line_bytes.last() == Some(&b'\n') {
            line_bytes.pop();
        }
        number += 1;
        let record = answer_line(start_dir, number, &line_bytes);
        output
            .write_all(record.as_bytes())
            .and_then(|()| output.flush())
            .map_err(|_| Stop::Write)?;
    }
}

// One line's record, newline included.
fn answer_line(start_dir: &Path, number: u64, bytes: &[u8]) -> String {
    let Some(argv) = parse_line(bytes) else {
        return record(number, None, &usage_capture());
    };
    if !call::is_query_call(&argv) {
        return record(number, Some(&argv), &usage_capture());
    }
    let answer = call::query_call(start_dir, &argv);
    record(number, Some(&argv), &answer)
}

// The argument list a line holds: one JSON array of one or more strings, with
// only JSON white space around it. Any other line is `None`.
fn parse_line(bytes: &[u8]) -> Option<Vec<String>> {
    // The JSON parser refuses bytes that are not UTF-8, so such a line is
    // malformed like any other.
    let Value::Array(items) = serde_json::from_slice::<Value>(bytes).ok()? else {
        return None;
    };
    if items.is_empty() {
        return None;
    }
    items
        .into_iter()
        .map(|item| match item {
            Value::String(arg) => Some(arg),
            _ => None,
        })
        .collect()
}

fn usage_capture() -> Captured {
    Captured {
        code: EXIT_USAGE,
        stdout: format!("{BATCH_USAGE}\n"),
        stderr: String::new(),
    }
}

// The keys are written in their documented order by hand, because a parsed
// map does not keep an order a consumer can rely on.
fn record(number: u64, argv: Option<&[String]>, answer: &Captured) -> String {
    let argv = argv.map_or_else(|| "null".to_string(), json_value);
    format!(
        "{{\"schema_version\":{RECORD_SCHEMA_VERSION},\"line\":{number},\"argv\":{argv},\"exit\":{},\"stdout\":{},\"stderr\":{}}}\n",
        answer.code,
        json_value(&answer.stdout),
        json_value(&answer.stderr),
    )
}

fn json_value<T: serde::Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).expect("strings and string lists always encode as JSON")
}
