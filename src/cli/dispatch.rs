// Top-level argument dispatch: matches the subcommand, wires each verb's
// return value to stdout/stderr and the process exit code.
//
// Alongside the user-facing verbs (README.md), four dev/diagnostic subcommands
// are wired here and nowhere else: `noop` (cold-start floor), `parse` and
// `spans` (seed AST dumps), and `extract-dump` (full-extraction JSON).
//
// `init` dispatches through `initcmd::cmd_init_full`, NOT `cmd_init` directly --
// see initcmd.rs for why that split is load-bearing rather than stylistic.

use std::io::{Read, Write};
use std::process;

use crate::audit;
use crate::exit::{EXIT_FAILURE, EXIT_OK};
use crate::extract;
use crate::hookio;
use crate::initcmd;
use crate::parse;
use crate::usage;

use super::admin::{cmd_clear, cmd_map, cmd_stats};
use super::answer::{
    emit_freshness_warning, emit_zero_hit_note, ZERO_HIT_FIND, ZERO_HIT_IMPACT, ZERO_HIT_TESTS,
};
use super::arg_scan::{self, Answer as ScanAnswer};
use super::args::first_positional;
use super::compiler_facts::cmd_compiler_facts;
use super::coverage::cmd_tests;
use super::find::cmd_find;
use super::impact::cmd_impact;
use super::import_edges::cmd_import_edges;
use super::read::cmd_read;
use super::refs::cmd_refs;
use super::root::{apply_global_options, current_dir};

// Command output writer. `println!` PANICS on a broken pipe ("failed printing to
// stdout"), which would kill `devscout find | head` noisily the moment `head`
// closed its end. Exit silently there instead: write through `write_all` and
// swallow the error -- on stdout that error is effectively only EPIPE, and the
// exit code the command already computed still gets delivered by the caller's
// `process::exit`.
fn print_out(out: &str) {
    use std::io::Write;
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    let _ = lock
        .write_all(out.as_bytes())
        .and_then(|()| lock.write_all(b"\n"));
}

// A verb whose answer carries a note beside its stdout answer prints it here,
// so the dispatch arm stays one call per step.
fn emit_note(note: Option<String>) {
    if let Some(note) = note {
        eprintln!("{note}");
    }
}

// `devscout help` / `--help`. Written to stdout with exit 0 so a shell
// `devscout --help` is a success, unlike the usage line the unknown-command
// arm sends to stderr.
//
// The footer's URL is folded from the crate metadata at compile time, so a
// released binary points at the documentation of its own tag rather than at a
// page that has moved on since. The version bump is therefore also a
// regeneration of the CLI reference, which carries this text verbatim.
const HELP: &str = concat!(
    "\
devscout -- fast code index for C# and TypeScript codebases.

usage: devscout <command> [args]

index
  init [scope ...]           register this repo, install hooks, first map
                             [--label L] [--no-hooks] [--no-map]
  map [scope ...] [--refresh] [--no-semantic]  build the index for the given scopes
  clear --all                drop the whole freshness cache
  clear --older-than <days>  drop freshness rows older than N days
  clear --session <id>       drop one session's freshness rows

query
  find <query> [--resources] search the manifest by name or purpose
  at <file>:<line>           enclosing declarations [--json] (Experimental)
  refs <symbol>              references to a symbol   [--out --all --no-guess --no-dispatch --no-bus --pick N|all --json|--compact]
  read <symbol>              decl span + inbound refs [--no-guess --no-dispatch --no-bus --pick N|all --json|--compact]
  impact <file|symbol>       blast radius             [--hops N --no-guess --no-dispatch --no-bus --no-imports --pick N|all --json|--compact]
  tests <symbol>             tests reaching a symbol  [--no-guess --no-dispatch --no-bus --pick N|all --json|--compact]
  import-edges <file> --repo <id>  load a cross-repo edge export for `impact` to read
  compiler-facts run|import|status  optional engine-derived facts [--target --configuration --platform]
  export [--out FILE]        write this repository's whole fact set as NDJSON
  stats                      index + cache summary for this repo

plumbing
  parse <file.cs>            dump the parse tree
  spans <file.cs>            dump declaration spans
  extract-dump <file.cs>     dump extraction records
  audit --semantic <refs.jsonl>  score uses-member edges against a semantic oracle [--units F] [--defs F] [--json] [--assert F] [--fp-sites F]
  hook <read|bash>           agent hook filters, stdin -> stdout
  noop                       exit 0 (harness probe)

  -C <dir>                   run as if devscout started in <dir>
  -h, --help                 show this help
  -V, --version              show the version

",
    "docs: ",
    env!("CARGO_PKG_REPOSITORY"),
    "/tree/v",
    env!("CARGO_PKG_VERSION"),
    "/docs\n",
);

/// Parses and executes a `devscout` command from its argument vector.
#[allow(
    clippy::too_many_lines,
    reason = "one flat match over every subcommand; splitting it would scatter the dispatch table across files"
)]
pub fn dispatch(args: Vec<String>) {
    let (cwd, args) = match apply_global_options(&current_dir(), &args) {
        Ok(v) => v,
        Err(e) => {
            print_out(&format!("error: {e}"));
            process::exit(EXIT_FAILURE);
        }
    };
    // The shared scan answers help or a refusal before any verb arm runs, so
    // no verb parser reads an argument it does not declare.
    match arg_scan::scan(&args) {
        ScanAnswer::Run => {}
        ScanAnswer::Help(text) => {
            print_out(&text);
            process::exit(EXIT_OK);
        }
        ScanAnswer::Refuse {
            text,
            code,
            on_stderr,
        } => {
            if on_stderr {
                eprintln!("{text}");
            } else {
                print_out(&text);
            }
            process::exit(code);
        }
    }
    match args.get(1).map(String::as_str) {
        Some("noop") => process::exit(EXIT_OK),
        Some("help") | Some("--help") | Some("-h") => {
            print!("{HELP}");
            process::exit(EXIT_OK);
        }
        Some("--version") | Some("-V") => {
            println!("devscout {}", env!("CARGO_PKG_VERSION"));
            process::exit(EXIT_OK);
        }
        Some("parse") => {
            let Some(path) = args.get(2) else {
                eprintln!("{}", usage::PARSE_USAGE);
                process::exit(EXIT_FAILURE);
            };
            parse::run_parse(path);
        }
        Some("spans") => {
            let Some(path) = args.get(2) else {
                eprintln!("{}", usage::SPANS_USAGE);
                process::exit(EXIT_FAILURE);
            };
            parse::run_spans(path);
        }
        Some("extract-dump") => {
            let Some(path) = args.get(2) else {
                eprintln!("{}", usage::EXTRACT_DUMP_USAGE);
                process::exit(EXIT_FAILURE);
            };
            extract::run_extract_dump(path);
        }
        Some("audit") => {
            let (code, out) = audit::cmd_audit(&cwd, &args[2..]);
            // Empty only when an `audit --json` error already went to stderr.
            if !out.is_empty() {
                print_out(&out);
            }
            process::exit(code);
        }
        Some("hook") => match args.get(2).map(String::as_str) {
            Some("read") => run_hook(hookio::run_read),
            Some("bash") => run_hook(hookio::run_bash),
            _ => {
                eprintln!("{}", usage::HOOK_USAGE);
                process::exit(EXIT_FAILURE);
            }
        },
        Some("refs") => {
            let (code, out, note) = cmd_refs(&cwd, &args[2..]);
            print_out(&out);
            emit_freshness_warning(&cwd);
            emit_zero_hit_note(code, note, &cwd, first_positional(&args[2..]));
            process::exit(code);
        }
        Some("read") => {
            let (code, out, note) = cmd_read(&cwd, &args[2..]);
            print_out(&out);
            emit_freshness_warning(&cwd);
            emit_zero_hit_note(code, note, &cwd, first_positional(&args[2..]));
            process::exit(code);
        }
        Some("impact") => {
            let (code, out) = cmd_impact(&cwd, &args[2..]);
            print_out(&out);
            emit_freshness_warning(&cwd);
            emit_zero_hit_note(code, Some(ZERO_HIT_IMPACT), &cwd, None);
            process::exit(code);
        }
        Some("tests") => {
            let (code, out) = cmd_tests(&cwd, &args[2..]);
            print_out(&out);
            emit_freshness_warning(&cwd);
            emit_zero_hit_note(code, Some(ZERO_HIT_TESTS), &cwd, None);
            process::exit(code);
        }
        Some("at") => {
            let (code, out, note) = super::at::cmd_at(&cwd, &args[2..]);
            print_out(&out);
            emit_note(note);
            process::exit(code);
        }
        Some("find") => {
            // `--resources` is parsed out first, then every remaining arg after
            // the subcommand becomes one space-joined query, same as before the
            // flag existed.
            let resources = args[2..].iter().any(|a| a == "--resources");
            let query_str = args[2..]
                .iter()
                .filter(|a| a.as_str() != "--resources")
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            let (code, out) = cmd_find(&cwd, &query_str, resources);
            print_out(&out);
            emit_freshness_warning(&cwd);
            emit_zero_hit_note(code, Some(ZERO_HIT_FIND), &cwd, Some(query_str.as_str()));
            process::exit(code);
        }
        Some("import-edges") => {
            let (code, out) = cmd_import_edges(&cwd, &args[2..]);
            print_out(&out);
            process::exit(code);
        }
        Some("compiler-facts") => {
            let (code, out) = cmd_compiler_facts(&cwd, &args[2..]);
            print_out(&out);
            process::exit(code);
        }
        // The one verb that writes its own output: `print_out` appends a
        // newline, and the export already terminates every line it writes.
        Some("export") => process::exit(super::export::cmd_export(&cwd, &args[2..])),
        Some("map") => {
            let (code, out) = cmd_map(&cwd, &args[2..]);
            print_out(&out);
            process::exit(code);
        }
        Some("stats") => {
            let (code, out) = cmd_stats(&cwd);
            print_out(&out);
            process::exit(code);
        }
        Some("clear") => {
            let (code, out) = cmd_clear(&cwd, &args[2..]);
            print_out(&out);
            process::exit(code);
        }
        Some("init") => {
            let (code, out) = initcmd::cmd_init_full(&cwd, &args[2..]);
            print_out(&out);
            process::exit(code);
        }
        _ => {
            eprintln!("{}", usage::COMMANDS_USAGE);
            process::exit(EXIT_FAILURE);
        }
    }
}

// Shared `hook read`/`hook bash` plumbing: read all of stdin (best-effort -- a
// stdin read failure just means an empty/partial buffer goes into the fail-open
// decision path, same outcome), run the hook, write stdout only if non-empty,
// exit 0 unconditionally. Fail-open: a broken scout must never break the tool
// call whose result it is post-processing, so this function itself must never
// propagate a nonzero exit or a panic.
fn run_hook(handler: fn(&[u8]) -> Vec<u8>) {
    let mut buf = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut buf);
    let out = handler(&buf);
    if !out.is_empty() {
        let _ = std::io::stdout().write_all(&out);
    }
    process::exit(EXIT_OK);
}
