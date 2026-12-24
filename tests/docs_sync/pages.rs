//! The four generated reference pages, and the generator-owned prose they
//! carry.
//!
//! Every fact a page states comes from one of two places: a library constant
//! (`devscout_rs::{exit, layout, usage}` and the version constants their owners
//! expose), or the help text the binary printed. The prose around those facts
//! -- what a variable does, which conditions produce a status -- is owned here,
//! beside the checks that compare it with the source.
//!
//! Page content is produced by pure functions, so the same tree renders the
//! same bytes in a check, in a bless and in a diff of a stale page.

use devscout_rs::cli::arg_scan::{Refusal, VerbScan, VERBS};
use devscout_rs::exit;
use devscout_rs::graph;
use devscout_rs::layout;
use devscout_rs::telemetry;
use devscout_rs::usage;

/// The regenerate command every notice names.
pub const REGENERATE: &str = "BLESS=1 cargo test --test docs_sync";

/// The heading a page's notice sits under, shared by every page.
const NOTICE: &str =
    "> **Generated.** Every byte of this page is written by `tests/docs_sync.rs` from\n\
> the definitions the binary itself uses, and the page is never edited by hand: a change that\n\
> belongs here belongs in the source. Regenerate it with `BLESS=1 cargo test --test docs_sync`,\n\
> and resolve a merge conflict in it by regenerating rather than by merging edits.";

/// One `usage: devscout …` constant, by the name `cli.md` renders it under.
pub const USAGE_CONSTANTS: &[(&str, &str)] = &[
    ("AT_USAGE", usage::AT_USAGE),
    ("AUDIT_USAGE", usage::AUDIT_USAGE),
    ("BATCH_USAGE", usage::BATCH_USAGE),
    ("CLEAR_ALL_USAGE", usage::CLEAR_ALL_USAGE),
    ("CLEAR_OLDER_THAN_USAGE", usage::CLEAR_OLDER_THAN_USAGE),
    ("CLEAR_SESSION_USAGE", usage::CLEAR_SESSION_USAGE),
    ("COMMANDS_USAGE", usage::COMMANDS_USAGE),
    ("COMPILER_FACTS_USAGE", usage::COMPILER_FACTS_USAGE),
    (
        "COMPILER_FACTS_IMPORT_USAGE",
        usage::COMPILER_FACTS_IMPORT_USAGE,
    ),
    ("COMPILER_FACTS_RUN_USAGE", usage::COMPILER_FACTS_RUN_USAGE),
    (
        "COMPILER_FACTS_STATUS_USAGE",
        usage::COMPILER_FACTS_STATUS_USAGE,
    ),
    ("EXPORT_USAGE", usage::EXPORT_USAGE),
    ("EXTRACT_DUMP_USAGE", usage::EXTRACT_DUMP_USAGE),
    ("FIND_USAGE", usage::FIND_USAGE),
    ("HELP_USAGE", usage::HELP_USAGE),
    ("HOOK_USAGE", usage::HOOK_USAGE),
    ("IMPACT_USAGE", usage::IMPACT_USAGE),
    ("IMPORT_EDGES_USAGE", usage::IMPORT_EDGES_USAGE),
    ("INIT_USAGE", usage::INIT_USAGE),
    ("MAP_USAGE", usage::MAP_USAGE),
    ("NOOP_USAGE", usage::NOOP_USAGE),
    ("PARSE_USAGE", usage::PARSE_USAGE),
    ("READ_USAGE", usage::READ_USAGE),
    ("REFS_USAGE", usage::REFS_USAGE),
    ("SPANS_USAGE", usage::SPANS_USAGE),
    ("STATS_USAGE", usage::STATS_USAGE),
    ("TESTS_USAGE", usage::TESTS_USAGE),
];

/// The value a usage constant holds, by name.
pub fn usage_value(name: &str) -> Option<&'static str> {
    USAGE_CONSTANTS
        .iter()
        .find(|(constant, _)| *constant == name)
        .map(|(_, value)| *value)
}

/// Where a variable's default comes from, so the page composes the path from
/// the same constants the code builds it from.
pub enum DefaultValue {
    /// A sentence, for a value that is not a path.
    Text(&'static str),
    /// A file under `$HOME`'s agent directory and scout directory, named here.
    HomeStore(&'static str),
}

/// One environment variable's row.
pub struct EnvRow {
    pub name: &'static str,
    pub effect: &'static str,
    pub default_value: DefaultValue,
}

/// The variables a page documents, in the order it lists them.
pub const ENVIRONMENT: &[EnvRow] = &[
    EnvRow {
        name: "SCOUT_REGISTRY",
        effect: "Path to the registry JSON: the roots devscout knows about, and the scopes each \
                 was registered with.",
        default_value: DefaultValue::HomeStore(layout::REGISTRY_FILE),
    },
    EnvRow {
        name: "SCOUT_CONTENT_DB",
        effect: "Path to the shared content-dedup SQLite database. Written only by the agent \
                 hooks (`devscout hook read|bash`), which use it to answer a repeated read \
                 without walking the tree again.",
        default_value: DefaultValue::HomeStore(layout::CONTENT_DB_FILE),
    },
    EnvRow {
        name: "SCOUT_DEBUG",
        effect: "`1` turns on hook debug output, the same as creating a `.scout/debug` entry.",
        default_value: DefaultValue::Text("unset — no debug output"),
    },
    EnvRow {
        name: "SCOUT_TELEMETRY",
        effect: "Opt-in query telemetry. Export `1` in the shell that runs \
                 `find`/`refs`/`read`/`impact`/`tests` to append one JSON line per answered \
                 invocation to the telemetry log; a usage error, or a seed with no resolved \
                 repository or graph, logs nothing. Unset (or any other value) writes nothing. \
                 The agent hooks never run these verbs, so `devscout init` does not set this \
                 variable for them.",
        default_value: DefaultValue::Text("unset — nothing is written"),
    },
    EnvRow {
        name: "SCOUT_EXPERIMENTAL",
        effect: "Turns on the Experimental surfaces that its value names. The value is a \
                 comma-separated list of lowercase names such as `at`. Any other value is one \
                 refusal that names the variable, and a name the build does not know is \
                 ignored. Only an Experimental surface reads it.",
        default_value: DefaultValue::Text("unset — every Experimental surface is off"),
    },
    EnvRow {
        name: "SCOUT_COMPILER_ENGINE",
        effect: "Path to a built compiler-facts engine executable. Read only by \
                 `compiler-facts run`.",
        default_value: DefaultValue::Text("unset — no engine is located and nothing is downloaded"),
    },
    EnvRow {
        name: "SCOUT_EDGE_PROVENANCE",
        effect: "Path to a diagnostic artifact `map` writes while it resolves C# \
                 `uses-member` edges: one record per edge in graph order, naming the emission step \
                 that produced it, the line and character of its reference, and the number of type \
                 parameters of its target when the step proves one type. Rust edges are not in \
                 it. Written beside the artifacts named under [Storage](storage.md). No command \
                 reads it back; `bench/own_member_calls.py` does.",
        default_value: DefaultValue::Text("unset — the diagnostic artifact is not written"),
    },
    EnvRow {
        name: "HOME",
        effect: "Locates the registry, the content database and the agent settings file. On \
                 Windows, the user profile folder is used when `HOME` is not set. An empty \
                 `HOME` counts as not set for the registry and the settings file. Without a \
                 home folder, `init` needs `SCOUT_REGISTRY`, and `map` uses no registry.",
        default_value: DefaultValue::Text("the value the process was started with"),
    },
];

/// Names a page lists as read by no release, kept out of the table above so a
/// reader cannot set one expecting an effect.
pub const RETIRED: &[EnvRow] = &[EnvRow {
    name: "SCOUT_MTIME_REUSE",
    effect: "No effect. `map` keys fragment reuse on the content of the bytes it indexes, so \
             there is no mtime mode left to switch to, and the variable is not read.",
    default_value: DefaultValue::Text("not read"),
}];

/// One exit status's row.
pub struct ExitRow {
    pub constant: &'static str,
    pub value: i64,
    pub meaning: &'static str,
    pub produced_by: &'static str,
}

/// The four statuses, in value order.
pub const EXIT_CODES: &[ExitRow] = &[
    ExitRow {
        constant: "EXIT_OK",
        value: devscout_rs::exit::EXIT_OK as i64,
        meaning: "The command completed and answered.",
        produced_by: "`help`, `--help`, `-h` and every verb's own `--help` or `-h` answer; \
                      `noop`; `hook <read|bash>`; a `batch` run that answered its last line; and \
                      any `init`, with or without `--no-map`, `map`, `stats`, `clear`, `import-edges`, `compiler-facts` or \
                      `export` run that finished its work. Also an answer without a row: `refs` \
                      and `read` about a C# type, an enum member or a Rust item, `read` about a \
                      TypeScript declaration, and every resolved `tests` answer.",
    },
    ExitRow {
        constant: "EXIT_FAILURE",
        value: devscout_rs::exit::EXIT_FAILURE as i64,
        meaning: "The command ran and could not answer: a refusal, an ambiguous seed, an \
                  environment it cannot read.",
        produced_by: "an ambiguous seed; a refusal (`export`); an unreadable \
                      environment; `--json` together with `--compact`; a `-C <dir>` that cannot \
                      be applied; a Git ignore query that cannot be run or read, which stops \
                      `map` before it writes; an `init` whose first map failed, after it \
                      registered the root and installed the hooks, or one that finds no place \
                      for the registry, before it writes; a query, `find` included, without an \
                      index that this version can read; an `at` switch refusal or file refusal; a `batch` \
                      switch refusal, or a `batch` stdin that cannot be read; the usage \
                      paths of the plumbing verbs — \
                      `parse`, `spans` and `extract-dump` with no file, `hook` with no filter, an \
                      `audit` argument error, and the unknown-command line; and an unknown-flag \
                      refusal on a plumbing verb.",
    },
    ExitRow {
        constant: "EXIT_USAGE",
        value: devscout_rs::exit::EXIT_USAGE as i64,
        meaning: "The invocation was malformed, and the verb printed its usage line instead of \
                  doing any work.",
        produced_by: "a query verb's missing argument or unknown flag; an out-of-range \
                      `--pick N`, or a `--pick` value that is neither a positive integer nor \
                      `all`; `init` refusing a directory that itself contains git \
                      repositories; a malformed `clear` form -- bare `clear`, a positional \
                      argument, two forms or an unknown flag; an ambiguous `clear --session` \
                      prefix; a malformed `export` invocation; a `batch` with an argument; and an \
                      unknown-flag refusal on any verb other than a plumbing verb.",
    },
    ExitRow {
        constant: "EXIT_NO_RESULT",
        value: devscout_rs::exit::EXIT_NO_RESULT as i64,
        meaning: "The search ran and the answer is empty: the index was read, and it holds either \
                  no row for the name or no such name. Neither success nor failure.",
        produced_by: "`find`, `refs`, `read`, `impact` and `tests`, when nothing matches the \
                      seed; `impact`, when the seed reaches no other file, also for a C# type or \
                      a Rust item; `refs` and `read` about a C# member that is not an enum member, \
                      and `refs` about a TypeScript declaration, when the answer holds no row; and \
                      `at`, when no declaration holds the line.",
    },
];

/// One verb's refusal rule that the scan table cannot carry, because the verb
/// keeps its own parser and its stream depends on another argument.
pub struct OwnRefusal {
    /// The verb whose own parser refuses.
    pub verb: &'static str,
    /// The status every argument error returns.
    pub code: i32,
    /// Whether the message goes to stderr when `--json` is absent.
    pub text_on_stderr: bool,
    /// Whether the message goes to stderr when `--json` is present.
    pub json_on_stderr: bool,
}

/// `audit` refuses in its own parser, so the page states its streams from this
/// value and a check holds the value to the binary.
pub const AUDIT_REFUSAL: OwnRefusal = OwnRefusal {
    verb: "audit",
    code: exit::EXIT_FAILURE,
    text_on_stderr: false,
    json_on_stderr: true,
};

/// Verbs that refuse alike, in the order the table first shows the group.
struct RefusalGroup {
    code: i32,
    on_stderr: bool,
    verbs: Vec<&'static str>,
}

/// The unknown-flag sentence for the rows the scan itself refuses. A verb
/// appears once, so its sub-verb rows fold into it, and a verb carried by two
/// different refusals stops the render rather than stating both.
pub fn scan_refusal_text(rows: &[VerbScan]) -> String {
    let mut groups: Vec<RefusalGroup> = Vec::new();
    let mut seen: Vec<(&'static str, Option<(i32, bool)>)> = Vec::new();
    for row in rows {
        let key = match row.refusal {
            Refusal::Scan { code, on_stderr } => Some((code, on_stderr)),
            Refusal::VerbOwn => None,
        };
        if let Some((_, previous)) = seen.iter().find(|(verb, _)| *verb == row.verb) {
            assert!(
                *previous == key,
                "the scan table gives '{}' two different refusals, so one sentence cannot state it",
                row.verb
            );
            continue;
        }
        seen.push((row.verb, key));
        let Some((code, on_stderr)) = key else {
            continue;
        };
        match groups
            .iter_mut()
            .find(|group| group.code == code && group.on_stderr == on_stderr)
        {
            Some(group) => group.verbs.push(row.verb),
            None => groups.push(RefusalGroup {
                code,
                on_stderr,
                verbs: vec![row.verb],
            }),
        }
    }
    groups
        .iter()
        .map(|group| {
            let verb_word = if group.verbs.len() == 1 {
                "refuses"
            } else {
                "refuse"
            };
            format!(
                "{} {verb_word} with exit {} on {}.",
                verb_list(&group.verbs),
                group.code,
                stream_name(group.on_stderr)
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The verbs as inline code spans, in table order, joined as a written list.
fn verb_list(verbs: &[&str]) -> String {
    let spans: Vec<String> = verbs.iter().map(|verb| format!("`{verb}`")).collect();
    match spans.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The stream a message goes to.
fn stream_name(on_stderr: bool) -> &'static str {
    if on_stderr {
        "stderr"
    } else {
        "stdout"
    }
}

/// The stream half of an own-parser refusal rule, for a passage that states the
/// status already.
pub fn own_refusal_streams(rule: &OwnRefusal) -> String {
    let text_mode = stream_name(rule.text_on_stderr);
    let json_mode = stream_name(rule.json_on_stderr);
    let quiet = stream_name(!rule.json_on_stderr);
    format!(
        "In text mode its message and usage go to {text_mode}. With `--json` among the \
         arguments, they go to {json_mode} and {quiet} stays empty."
    )
}

/// The whole own-parser refusal rule, status included.
pub fn own_refusal_text(rule: &OwnRefusal) -> String {
    format!(
        "`{}` exits {} on an argument error. {}",
        rule.verb,
        rule.code,
        own_refusal_streams(rule)
    )
}

/// The own-parser rule as a verb section states it: the status set against the
/// usage status, then the streams.
pub fn own_refusal_line(rule: &OwnRefusal) -> String {
    format!(
        "An `{}` argument error exits {}, not {}. {}",
        rule.verb,
        rule.code,
        exit::EXIT_USAGE,
        own_refusal_streams(rule)
    )
}

const BARE_MEMBER_NAMES: &str = "\
### Bare member names

When several types declare a member, `refs Member` and `read Member` choose by recorded uses:

- If exactly one of the types has a recorded use of the member, the answer is for that type, with exit code 0.
- If two or more of them have one, the answer lists those types as candidates, with exit code 1.
- If none has one, the answer lists all of them, with exit code 1.

An `implements` or `overrides` row for the member counts like a use here. devscout records one when a dependency-injection registration names the interface and the implementing type. If only one type has a row and it is of this kind, the answer is for that type, with exit code 3.

A use inside the type itself counts, also one without a receiver, such as `Find(id)` in the class that declares `Find`. So the name of an interface member that other files call becomes ambiguous when the implementing class calls its own member of that name. `impact` and `tests` do not look at uses: they list the candidates whenever several types declare the member.

Two forms get to the callers from a candidate list:

- `devscout refs Type.Member` answers for one type.
- The bare name with `--pick all` answers for each candidate in its own section.

A member answer shows at most 30 `uses-member` rows for each candidate, also with `--all`. Its first line gives the full count, as in `40 inbound (showing 30)`.

";

/// Render `docs/reference/cli.md`.
pub fn cli_page(help: &str) -> String {
    let mut page = String::new();
    page.push_str("# CLI reference\n\n");
    page.push_str(NOTICE);
    page.push_str(
        "\n\n`devscout --help` prints the same command list. Every verb runs against the \
         repository that contains the current directory, or the one `-C <dir>` names.\n\n",
    );

    page.push_str("User arguments must be valid UTF-8. A native non-UTF-8 user argument exits 2 before dispatch with `devscout: arguments must be valid UTF-8; use symbol queries for non-UTF-8 source paths`. Unix source filenames may use native bytes; select them by UTF-8 symbol queries and candidate picks. Encoded output keys and byte-path objects are not CLI or batch input syntax. Repository roots, configured scopes and required configuration paths remain UTF-8. `find` remains text-only.\n\n");
    page.push_str("## Commands\n\n| Command | What you get |\n| --- | --- |\n");
    page.push_str(
        "| `devscout init [scope ...]` | Register the repo, create the artifact directory, \
         install the agent hooks, run a first map |\n",
    );
    page.push_str(
        "| `devscout map [scope ...]` | Build or refresh the index; incremental — unchanged \
         files are reused. `--no-semantic` skips an admitted compiler-facts artifact even when \
         one is present (see [Compiler facts](../guides/compiler-facts.md)) |\n",
    );
    page.push_str(
        "| `devscout find <query>` | Search the manifest by symbol name or by file purpose |\n",
    );
    page.push_str(
        "| `devscout at <file>:<line>` | Experimental: the declarations whose span holds one \
         line, innermost first. It answers only when `SCOUT_EXPERIMENTAL` names `at` |\n",
    );
    page.push_str(
        "| `devscout batch < lines.jsonl` | Experimental: answers `find`, `refs`, `read`, \
         `impact` and `tests` lines from stdin, one JSON record per line. It answers only when \
         `SCOUT_EXPERIMENTAL` names `batch` |\n",
    );
    page.push_str(
        "| `devscout refs <symbol>` | Inbound references to a symbol, grouped by edge kind \
         (`inherits`, `uses-type`, `uses-member`, `implements`, `overrides`), plus `bus-hop` \
         rows for a handler or for a type whose file publishes a message: possible routes from a \
         recognized publish or dispatch call to a matching handler, runtime routing unverified |\n",
    );
    page.push_str(
        "| `devscout read <symbol>` | The symbol's declaration span and verbatim source plus the \
         same inbound answer as `refs` |\n",
    );
    page.push_str(
        "| `devscout impact <file\\|symbol>` | Blast radius: the files reachable from a seed \
         within N hops |\n",
    );
    page.push_str(
        "| `devscout import-edges <file>` | Load a versioned cross-repo edge export; `--repo` is \
         required, because the repository id is never inferred. `impact` then reports files \
         reached only through it. See [Cross-repo impact](../guides/cross-repo-impact.md) |\n",
    );
    page.push_str(
        "| `devscout compiler-facts <run\\|import\\|status>` | Optional: acquire or import a \
         versioned compiler-derived fact artifact (see [Compiler \
         facts](../guides/compiler-facts.md)); `map` and every query never need it and never \
         start it |\n",
    );
    page.push_str(
        "| `devscout export` | Write the current repository's whole fact set as one versioned \
         NDJSON stream — the contract downstream tools read instead of querying symbol by \
         symbol. See [Fact export](fact-export.md) |\n",
    );
    page.push_str("| `devscout tests <symbol>` | The test files that reach a symbol |\n");
    page.push_str("| `devscout stats` | Index and cache summary for the current repo |\n");
    page.push_str(
        "| `devscout clear` | Drop freshness rows by age or by session, or the whole cache store \
         with `--all` |\n\n",
    );
    page.push_str("An unrecognized command prints this line and exits 1:\n\n");
    page.push_str(&usage_block("COMMANDS_USAGE"));

    page.push_str("## Plumbing verbs\n\n");
    page.push_str(
        "Plumbing verbs exist for debugging, for benchmarking and for the agent-hook \
         integration:\n\n",
    );
    page.push_str("| Command | What it does |\n| --- | --- |\n");
    page.push_str("| `devscout parse <file.cs>` | Dump the parse tree |\n");
    page.push_str("| `devscout spans <file.cs>` | Dump declaration spans |\n");
    page.push_str("| `devscout extract-dump <file.cs>` | Dump extraction records |\n");
    page.push_str(
        "| `devscout audit` | Score `uses-member` edges against a compiler oracle; see \
         [methodology](../benchmarks/methodology.md#resolver-precision) |\n",
    );
    page.push_str(
        "| `devscout hook <read\\|bash>` | The agent hook filters, stdin to stdout; see \
         [Agent hooks](../guides/agent-hooks.md) |\n",
    );
    page.push_str("| `devscout noop` | Exit 0, without doing anything |\n\n");
    page.push_str(
        "The `parse` and `spans` diagnostics show the raw tree, both arms of every preprocessor \
         group included.\n\n",
    );

    page.push_str("## Global options\n\n| Option | Effect |\n| --- | --- |\n");
    page.push_str("| `-C <dir>` | Run as if `devscout` started in `<dir>` |\n");
    page.push_str("| `-h`, `--help` | Show the command list |\n");
    page.push_str("| `-V`, `--version` | Show the version |\n\n");

    page.push_str("## Help text\n\n");
    page.push_str(
        "The whole help text, byte for byte, as `devscout help`, `devscout --help` and \
         `devscout -h` print it:\n\n",
    );
    page.push_str("```text\n");
    page.push_str(help);
    page.push_str("```\n\n");

    page.push_str("## Flags by verb\n\n");
    page.push_str("### init\n\n");
    page.push_str(&usage_block("INIT_USAGE"));
    page.push_str("| Flag | Effect |\n| --- | --- |\n");
    page.push_str(
        "| `scope ...` | Directories to index, relative to the repository root; none means the \
         whole root |\n",
    );
    page.push_str("| `--label L` | A label stored with the root in the registry |\n");
    page.push_str(
        "| `--no-hooks` | Skip the agent-hook install; see \
         [Agent hooks](../guides/agent-hooks.md) |\n",
    );
    page.push_str("| `--no-map` | Register the root without running the first map |\n\n");
    page.push_str(
        "`init` registers the root and installs the hooks before it maps. When only the map \
         fails, it says so and exits 1; use `--no-map` in a script that only registers. \
         Without a home folder and without `SCOUT_REGISTRY` it stops before its first write.\n\n",
    );
    page.push_str("### map\n\n");
    page.push_str(&usage_block("MAP_USAGE"));
    page.push_str("| Flag | Effect |\n| --- | --- |\n");
    page.push_str("| `scope ...` | Directories to index |\n");
    page.push_str("| `--refresh` | Accepted and ignored; every `map` is incremental |\n");
    page.push_str(
        "| `--no-semantic` | Skip an admitted compiler-facts artifact and rebuild the \
         syntax-only graph |\n\n",
    );
    page.push_str(
        "In a Git root, `map` also skips the untracked files and directories Git reports as \
         ignored -- `.gitignore` at any depth, `.git/info/exclude`, `core.excludesFile`, with \
         negations and tracked-file exceptions exactly as Git answers them -- so a local build \
         into `build/`, `lib/` or `out/` cannot duplicate a source definition. A tracked file is \
         always indexed, and a root with no `.git` entry is walked by the fixed directory-name \
         list alone, with no `git` needed. In a Git root the ignore query is required: when \
         `git` cannot be run, or its answer cannot be read, `map` exits 1 with `error: ignore \
         query failed (…)` and leaves the previous index in place.\n\n",
    );
    page.push_str(
        r#"The first line is the summary. When the walk passed files that can call C# code and that `map` does not read, a second line counts them by type: `not read: 12 .cshtml, 3 .vb`.

A `map` with a narrower scope keeps only the files of that scope in the graph. When it takes source files out of the index, it says how many: `left the index: 40 source files outside src`. Until the next `map` with a wider scope, every answer names the mapped folders.

A C# file whose syntax tree is more than 4,000 levels deep is skipped, and the other files are indexed as usual: `skipped: 1 file nested too deeply (src/Generated.cs)`.

"#,
    );
    page.push_str("### clear\n\n");
    page.push_str(&usage_block("CLEAR_ALL_USAGE"));
    page.push_str(&usage_block("CLEAR_OLDER_THAN_USAGE"));
    page.push_str(&usage_block("CLEAR_SESSION_USAGE"));
    page.push_str(
        "`clear` takes exactly one form. `--all` removes the whole `cache.db` file and prints \
         `cache cleared`. `--older-than <days>` drops freshness rows older than N days. \
         `--session <id-or-prefix>` drops one session's rows, and an ambiguous prefix is a usage \
         error. Bare `clear`, a positional argument and two forms are usage errors (exit 2), and \
         no file is touched.\n\n",
    );
    page.push_str("### stats\n\n");
    page.push_str(&usage_block("STATS_USAGE"));
    page.push_str(
        "`stats` prints the index and cache summary for the current repo. It takes no \
         argument.\n\n",
    );
    page.push_str("### find\n\n");
    page.push_str(&usage_block("FIND_USAGE"));
    page.push_str("| Flag | Effect |\n| --- | --- |\n");
    page.push_str(
        "| `--resources` | Include resource keys in the match list; by default they are reduced \
         to a one-line trailer |\n\n",
    );
    page.push_str(
        "A hit whose source file is not valid UTF-8 keeps its row. The row shows the undecodable \
         byte as U+FFFD.\n\n",
    );
    page.push_str("### at\n\n");
    page.push_str(&usage_block("AT_USAGE"));
    page.push_str(
        "`at` is Experimental, so it answers only when `SCOUT_EXPERIMENTAL` names it. It prints \
         one row per declaration that holds the line, as `<file>:<startLine>-<endLine> <kind> \
         <name>`, innermost first, and it exits 3 when no declaration holds the line. \
         `--json` gives the same answer as one object; see [JSON output](json-output.md#at).\n\n",
    );
    page.push_str("### batch\n\n");
    page.push_str(&usage_block("BATCH_USAGE"));
    page.push_str(
        "`batch` is Experimental, so it answers only when `SCOUT_EXPERIMENTAL` names it. Each \
         stdin line is one JSON array: the arguments of one `find`, `refs`, `read`, `impact` or \
         `tests` call, with optional `-C <dir>` pairs before the verb. Each line gets one JSON \
         record on stdout, in input order, written before the next line is read. The record \
         holds the exit status, stdout and stderr of the single call with the same arguments, \
         from the directory the batch started in. A batch reads the graph of each root once \
         and builds each index once. It checks the whole index once for each root. Each later \
         line compares the files that its answer shows, and checks the whole index again when \
         one of them differs from the last check. A change in any other file shows in the next \
         batch, or after the next such check. A line that is not an array of strings, or that names another verb, gets a usage record and runs \
         nothing. The batch exits 0 after its last line; see [JSON output](json-output.md#batch).\n\n",
    );
    page.push_str("### refs, read, impact and tests\n\n");
    for constant in ["REFS_USAGE", "READ_USAGE", "IMPACT_USAGE", "TESTS_USAGE"] {
        page.push_str(&usage_block(constant));
    }
    page.push_str(
        "A `read` answer keeps its declaration span when the source file is not valid UTF-8, and \
         an undecodable byte shows as U+FFFD.\n\n",
    );
    page.push_str("| Flag | Verbs | Effect |\n| --- | --- | --- |\n");
    page.push_str(
        "| `--json` | all four | A versioned, machine-readable answer; see \
         [JSON output](json-output.md) |\n",
    );
    page.push_str(
        "| `--compact` | all four | One line per hit, for piping; heuristic rows are marked `x` \
         (`ext`) and `h` (`guess`), and a row of a file that changed since the map `s` |\n",
    );
    page.push_str(
        "| `--pick N`, `all` | all four | Answer the nth (one-based) candidate of an ambiguous \
         seed, or every candidate in its own section with `all`. A member seed's candidates are \
         its declaring types, and a type seed's are the defs its name matches; an out-of-range \
         `N` and a value that is neither a positive integer nor `all` are usage errors (exit \
         code 2) |\n",
    );
    page.push_str("| `--no-guess` | all four | Drop the `guess` tier, keeping `ext` |\n");
    page.push_str(
        "| `--no-dispatch` | all four | Drop the `implements` and `overrides` edges that \
         dependency-injection registrations record |\n",
    );
    page.push_str(
        "| `--no-bus` | all four | Skip `bus-hop` edges and restore the traversal and hub \
         classification these verbs had before them |\n",
    );
    page.push_str("| `--out` | `refs` | Also list outbound references |\n");
    page.push_str(
        "| `--all` | `refs` | Lift the inbound and outbound row caps of a type answer. A \
         [member answer](#bare-member-names) keeps its cap |\n",
    );
    page.push_str("| `--hops N` | `impact` | How many hops from the seed to walk (at least 1) |\n");
    page.push_str(
        "| `--no-iface` | `impact` | Do not widen through an interface to its implementations' \
         callers |\n",
    );
    page.push_str(
        "| `--iface-max-fanin N` | `impact` | Treat an interface injected into more than N \
         constructors as infrastructure and stop widening through it; `0` disables the brake |\n",
    );
    page.push_str(
        "| `--hub-max-indegree N` | `impact` | Stop widening through a file that N or more other \
         files reference; `0` disables the in-degree half of the brake |\n",
    );
    page.push_str("| `--no-imports` | `impact` | Ignore an imported cross-repo edge export |\n\n");
    page.push_str(
        "The seed spellings these verbs accept are described in \
         [Concepts](../concepts.md#seeds).\n\n",
    );
    page.push_str(
        "`tests` answers a symbol that no test file references with `no test references found`, \
         and then a `hint (file name only, not a test reference):` block when a test file in the \
         index is named after the symbol. Each hint row names the production symbols that file \
         really references. A file name is not a test reference, so the block is a hint and never \
         evidence, and it leaves every row, count and outcome untouched.\n\n",
    );
    page.push_str(BARE_MEMBER_NAMES);
    page.push_str("### import-edges\n\n");
    page.push_str(&usage_block("IMPORT_EDGES_USAGE"));
    page.push_str(
        "`--repo` is required. See [Cross-repo impact](../guides/cross-repo-impact.md).\n\n",
    );
    page.push_str("### compiler-facts\n\n");
    for constant in [
        "COMPILER_FACTS_USAGE",
        "COMPILER_FACTS_RUN_USAGE",
        "COMPILER_FACTS_IMPORT_USAGE",
        "COMPILER_FACTS_STATUS_USAGE",
    ] {
        page.push_str(&usage_block(constant));
    }
    page.push_str(
        "See [Compiler facts](../guides/compiler-facts.md) for what each sub-command admits and \
         reports.\n\n",
    );
    page.push_str("### export\n\n");
    page.push_str(&usage_block("EXPORT_USAGE"));
    page.push_str(
        "Writes the header line, one line per fact and the trailer to stdout, or to `FILE` \
         through a temporary file in the same directory and a rename. The stream is documented \
         in [Fact export](fact-export.md).\n\n",
    );
    page.push_str("| Flag | Effect |\n| --- | --- |\n");
    page.push_str(
        "| `--out FILE` | Write the stream to `FILE` instead of stdout. The directory must \
         already exist; a failed run leaves no file at the path and keeps any file already \
         there |\n\n",
    );
    page.push_str(
        "Any other argument — a positional, an unknown flag, `--out` with no value or with a \
         value that is itself a flag, or `--out` given twice — is a usage error (exit 2) with \
         the usage line on stderr and nothing on stdout.\n\n",
    );
    page.push_str("### audit\n\n");
    page.push_str(&usage_block("AUDIT_USAGE"));
    page.push_str(&format!(
        "See [methodology](../benchmarks/methodology.md#resolver-precision). {}\n\n",
        own_refusal_line(&AUDIT_REFUSAL)
    ));
    page.push_str("### hook\n\n");
    page.push_str(&usage_block("HOOK_USAGE"));
    page.push_str(
        "`hook` always exits 0 when it runs a filter: the filters answer on stdout and a refusal \
         is a filter result, not a failed run. A usage error and an unknown-flag refusal exit 1 \
         with the usage line on stderr. See [Agent hooks](../guides/agent-hooks.md).\n\n",
    );
    page.push_str("### noop\n\n");
    page.push_str(&usage_block("NOOP_USAGE"));
    page.push_str("`noop` exits 0 and does nothing. It is the harness probe.\n\n");
    for constant in ["PARSE_USAGE", "SPANS_USAGE", "EXTRACT_DUMP_USAGE"] {
        let name = constant
            .trim_end_matches("_USAGE")
            .to_lowercase()
            .replace('_', "-");
        page.push_str(&format!("### {name}\n\n"));
        page.push_str(&usage_block(constant));
    }
    page.push_str("### help\n\n");
    page.push_str(&usage_block("HELP_USAGE"));
    page.push_str(
        "`help` declares no flag. It prints the [help text](#help-text) on stdout and exits 0, \
         and `-h` and `--help` give that text in any position. Any other flag-shaped argument \
         is refused with exit 2 on stdout, and the refusal prints this usage line.\n\n",
    );

    page.push_str("## Help and unknown flags\n\n");
    page.push_str(
        "Every verb answers `-h` and `--help` with its own usage on stdout, exit 0, before it \
         reads any other argument, the repository or stdin. A usage request changes no state. \
         When a verb prints several usage lines, `--help` prints all of them, one per line. \
         `help` answers `-h` and `--help` with the top-level help text, not with its usage.\n\n",
    );
    page.push_str("```text\n");
    page.push_str("$ devscout clear --help\n");
    page.push_str(&format!(
        "{}\n{}\n{}\n",
        usage::CLEAR_ALL_USAGE,
        usage::CLEAR_OLDER_THAN_USAGE,
        usage::CLEAR_SESSION_USAGE
    ));
    page.push_str("```\n\n");
    page.push_str(&format!(
        "A flag-shaped argument that a verb does not declare is refused before the verb runs. \
         The refusal names the token and then prints the verb's usage. {} {}\n\n",
        scan_refusal_text(VERBS),
        own_refusal_text(&AUDIT_REFUSAL)
    ));
    page.push_str("```text\n");
    page.push_str("$ devscout find Record --json\n");
    page.push_str(&format!(
        "error: unrecognized argument '--json'\n{}\n",
        usage::FIND_USAGE
    ));
    page.push_str("```\n\n");

    page.push_str("## Output formats\n\n");
    page.push_str(
        "Text output shows a control character or a direction mark in a name, a path or a source \
         line as an escape, such as `\\n`, `\\x1b` or `\\u{202e}`, so each row stays on one line. A \
         source line keeps its tabs, and the source block of `read` also keeps its line breaks. \
         `--json` holds the exact value.\n\n",
    );
    page.push_str(
        "`refs`, `read`, `impact`, and `tests` also take `--json` (machine-readable) or \
         `--compact` (one line per hit, for piping). A zero-hit query is reported as a zero hit, \
         not as an error — the tool never guesses a different symbol on your behalf, and an \
         ambiguous name prints every candidate instead of picking one. See \
         [JSON output](json-output.md) for the full contract.\n\n",
    );
    page.push_str(
        "A text or `--compact` answer to `refs`, `read`, `impact` and `tests` opens with the \
         **full** count before any row cap applies: `N inbound (showing M)` on `refs` and \
         `read`, `N files (showing M)` on `impact` and `tests`. A table that was truncated can \
         therefore never be mistaken for the whole answer. On `refs`/`read`, N counts the five \
         reference kinds and the five TypeScript kinds (`call`, `jsx-use`, `dispatch`, `import`, `value-use`) \
         and excludes the `bus-hop` rows, which are possible routes rather than references; on \
         `impact`, N is the number of files the walk reached, whether or not the row cap printed \
         them; on `tests`, no row cap applies and the two numbers agree. A resolved answer that \
         reached nothing states `0 inbound (showing 0)` or `0 files (showing 0)`. The line \
         belongs to those four verbs and those two formats: `--json` carries the same numbers as \
         its own table fields instead, `find` has neither the line nor a JSON shape, and an \
         ambiguous, not-found or fallback answer states no count at all.\n\n",
    );
    page.push_str(
        "JS/TS `refs` answers disclose `reference coverage: partial`. An empty resolved answer exits 3 \
         and says `no indexed references; this does not mean the symbol is unused.`; a missing symbol keeps \
         the separate not-found/fallback outcome. `read` qualifies its reference tables and retains its \
         declaration success. See [nested declarations](typescript-modules.md#nested-declarations-and-bounded-references).\n\n",
    );
    page.push_str(
        "A text or `--compact` answer to `refs`, `read`, `tests` and `impact`, and a text answer \
         to `find` — which has no format flag — ends with a `next:` line naming the cheapest \
         verb to run next:\n\n",
    );
    page.push_str("```text\n");
    page.push_str(
        "next: devscout tests Widgetworks.Catalog.InMemoryCatalogStore | devscout impact \
         InMemoryCatalogStore.cs\n",
    );
    page.push_str("```\n\n");
    page.push_str(
        r#"When the last `map` left something out, or when a resolved answer has no row, an answer can carry one more line, directly before `next:`:

```text
index coverage: only src; not read: 12 .cshtml, 3 .vb
```

`only` names the mapped folders and appears on every answer from an index with a narrower scope. `not read` counts the files of the types that `map` does not read, and appears where it can matter: on an answer without a row about a C# symbol, and for an unknown name. `skipped` names the C# files that are nested too deeply, on an answer without a row and for an unknown name. `not indexed` lists the uses that the index does not record, on a resolved answer without a row about a C#, Rust, TypeScript or JavaScript symbol. The exit code does not change. Under `--json`, [`indexCoverage`](json-output.md#indexcoverage) holds the facts of `only`, `not read` and `skipped` on every answer, also where the text line does not show them. It names at most 20 skipped files beside their full count, and it is absent when there is nothing to state. A file that Git ignores is in no count.

"#,
    );
    page.push_str(
        "The `next:` line is written to be pasted, so an argument a shell would read as its own — \
         a space, `#`, `$`, a quote, a glob — is single-quoted. Every suggestion was resolved \
         against the verb it names before it was printed, so each command on the line runs as it \
         stands. An answer with nothing left to suggest omits the line entirely. Under `--json` \
         the same suggestions arrive as a `next` array of argv arrays, without the binary name; \
         see [JSON output](json-output.md#next).\n\n",
    );

    page.push_str("## Exit codes\n\n");
    page.push_str(
        "Every status a verb returns is one of four named constants; \
         [Exit codes](exit-codes.md) lists them, what produces each, and the statuses of the \
         plumbing verbs that differ from the query verbs' convention. On `refs`, `read`, \
         `impact` and `tests` the exit code follows the answer's outcome, as \
         [JSON output](json-output.md#outcome) describes.\n\n",
    );

    page.push_str(
        r#"For an unresolved C# named type, `read` and `refs` can add “outside this index” on stderr
with one repository-relative source-use location. The type must have an exact, unambiguous
ordinary named-type use in the same fresh graph; a generic method's bound type parameter is
excluded. An explicitly qualified query needs that written qualification. `Type.Member` explains
only the owner type, without asserting that the member exists. The explanation replaces nearest-name
suggestions; otherwise existing advice remains. Stdout, JSON fields and exit 3 stay unchanged.
This establishes no package, assembly or external declaration identity. Run `devscout map` after
upgrading to refresh older indexes, which remain readable with their existing advice.

"#,
    );
    page.push_str("## read\n\n");
    page.push_str(
        "`devscout read <symbol>` returns the indexed declaration's start and end lines, the \
         verbatim source in that span, and its inbound references. `<symbol>` is a type name or \
         a member seed (see [Seeds](../concepts.md#seeds) — a bare name, `Type.Member`, or \
         `Namespace.Type.Member`); a member seed answers with its own declaration line and \
         inbound references, carrying no span (nothing records an end line for a member on its \
         own). Use `--compact` for a line-oriented summary or `--json` for structured output. \
         References that originate inside the target declaration itself are excluded from \
         inbound rows and counts, so recursive and other self-references do not look like \
         external callers.\n",
    );
    page
}

fn usage_block(constant: &str) -> String {
    let value = usage_value(constant).expect("a rendered usage constant is declared above");
    format!("```text\n{value}\n```\n\n")
}

/// Prose wrapped across source lines reads as one line in the page.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A table cell: one line, with a pipe escaped so it cannot end the cell.
fn cell(text: &str) -> String {
    one_line(text).replace('|', "\\|")
}

/// A row's default, composed from the constants the code builds the path from.
fn default_of(value: &DefaultValue) -> String {
    match value {
        DefaultValue::Text(text) => one_line(text),
        DefaultValue::HomeStore(name) => {
            format!("`$HOME/{}/{}/{name}`", layout::AGENT_DIR, layout::SCOUT_DIR)
        }
    }
}

/// Render `docs/reference/environment.md`.
pub fn environment_page() -> String {
    let mut page = String::new();
    page.push_str("# Environment variables\n\n");
    page.push_str(NOTICE);
    page.push_str("\n\n");
    page.push_str("| Variable | Effect | Default |\n| --- | --- | --- |\n");
    for row in ENVIRONMENT {
        page.push_str(&format!(
            "| `{}` | {} | {} |\n",
            row.name,
            one_line(row.effect),
            default_of(&row.default_value)
        ));
    }
    page.push_str("\n## Retired variables\n\n");
    page.push_str(
        "These names were read by earlier releases and are not read any more. Setting one has no \
         effect.\n\n",
    );
    page.push_str("| Variable | Status |\n| --- | --- |\n");
    for row in RETIRED {
        page.push_str(&format!("| `{}` | {} |\n", row.name, one_line(row.effect)));
    }
    page.push_str("\n## The content store follows `HOME`\n\n");
    page.push_str(
        "The content store follows `HOME` by default. Set `SCOUT_CONTENT_DB` to keep it at a \
         fixed path when `HOME` varies between invocations.\n\n",
    );
    page.push_str("Where each store lives: [Storage](storage.md).\n");
    page
}

/// Render `docs/reference/exit-codes.md`.
pub fn exit_codes_page() -> String {
    let mut page = String::new();
    page.push_str("# Exit codes\n\n");
    page.push_str(NOTICE);
    page.push_str("\n\n");
    page.push_str("| Code | Constant | Meaning | Produced by |\n| --- | --- | --- | --- |\n");
    for row in EXIT_CODES {
        page.push_str(&format!(
            "| {} | `{}` | {} | {} |\n",
            row.value,
            row.constant,
            cell(row.meaning),
            cell(row.produced_by)
        ));
    }
    page.push_str(
        "\n`hook` exits 0 when it runs a filter, and exits 1 on a usage error or an unknown-flag \
         refusal. The plumbing verbs' usage paths and refusals exit 1 where a query verb's would \
         exit 2.\n\n",
    );
    page.push_str(
        "A status devscout does not choose — a panic, a signal, a failure before `main` — is \
         reported by the runtime rather than by a verb, and is not one of these four.\n\n",
    );
    page.push_str("## Where the values live\n\n");
    page.push_str(&format!(
        "Each status is a named constant in the library's `exit` module, and a verb names the \
         constant rather than passing a bare number: `cargo test --test docs_sync` fails when a \
         numeric status appears in the source, or when a constant's value changes without this \
         page being regenerated with `{REGENERATE}`.\n",
    ));
    page
}

/// Render `docs/reference/storage.md`.
pub fn storage_page() -> String {
    let generation = graph::fragment_generation();
    let compiler_facts = graph::compiler_facts_file_name();
    let mut page = String::new();
    page.push_str("# Storage\n\n");
    page.push_str(NOTICE);
    page.push_str("\n\n## Where it stores things\n\n");
    page.push_str(
        "Inside a Git repository, each worktree keeps its own index under its canonical Git \
         administrative directory. These files never show up as untracked source files. The main \
         checkout uses `.git/scout/index/`; a linked checkout uses its own \
         `<git-common-dir>/worktrees/<entry>/scout/index/`:\n\n",
    );
    page.push_str("```text\n");
    let mut listing: Vec<(String, String)> = Vec::new();
    let common = format!("<git-admin-dir>/{}/index/", layout::SCOUT_DIR);
    let graph_dir = format!("{common}{}/", layout::GRAPH_DIR);
    let shared = format!("<git-common-dir>/{}/", layout::SCOUT_DIR);
    for (path, purpose) in [
        (
            format!("{common}{}", layout::MANIFEST_FILE),
            "file -> purpose + symbol index",
        ),
        (
            format!("{common}{}", layout::INDEX_STATE_FILE),
            "the freshness record: owner, generation, indexed HEAD, content digests, and the\n\
             identities of the two artifacts",
        ),
        (
            format!("{common}{}", layout::INDEX_DIGESTS_FILE),
            "per-file content digest for every indexed file, for this generation",
        ),
        (
            format!("{common}{}", layout::MAP_LOCK_FILE),
            "the lock a `map` holds while it publishes",
        ),
        (
            format!("{shared}{}/", layout::STATUS_INDEX_DIR),
            "the private Git index copies: `<worktree>.<identity>.pair` binds the input record to the index bytes a worktree \
             keeps, `<worktree>.publish.<pid>.<n>` prepares publication, \
             `<worktree>.snapshot.<pid>.<n>` is one read's snapshot of it, which \
             `git status` refreshes in place of the real index, and `<worktree>.readers` is the lock a \
             read of that worktree holds. A read also removes the files of a worktree that is gone. \
             devscout remakes them, so you can delete them, but only while no devscout process runs",
        ),
        (
            format!("{graph_dir}{}", layout::GRAPH_FILE),
            "definitions, edges, and project units",
        ),
        (
            format!("{graph_dir}{}", layout::FRAGMENT_CACHE_FILE),
            "per-file extraction cache (incremental map), stamped with its owning worktree",
        ),
        (
            format!("{graph_dir}{}", layout::FRAGMENT_INDEX_FILE),
            "the fragment cache's own index of what it holds",
        ),
        (
            format!("{graph_dir}{}", layout::PROJECT_UNITS_FILE),
            "csproj staleness sidecar (present only with a project model)",
        ),
        (
            format!("{graph_dir}{}", layout::RUST_CRATES_FILE),
            "Cargo crate-model staleness sidecar (present only with a Cargo package in scope)",
        ),
        (
            format!("{graph_dir}{}", layout::TRANSPORT_INPUTS_FILE),
            "transport-input staleness sidecar (present only with a transport site)",
        ),
        (
            format!("{graph_dir}{}", layout::TS_INPUTS_FILE),
            "TypeScript configuration-input staleness sidecar (present only when TypeScript \
             resolution read a configuration file)",
        ),
        (
            format!("{graph_dir}{}", layout::IMPORTED_EDGES_FILE),
            "the imported cross-repo edge set `import-edges` writes",
        ),
        (
            format!("{graph_dir}{compiler_facts}"),
            "optional versioned compiler-fact artifact; absent unless `compiler-facts \
             run|import` has admitted one",
        ),
        (
            format!("{shared}{}/{}", layout::LOG_DIR, layout::QUERIES_LOG_FILE),
            "query-verb telemetry, one JSON line per answered invocation (opt-in; \
             SCOUT_TELEMETRY=1)",
        ),
    ] {
        listing.push((path, one_line(purpose)));
    }
    let width = listing
        .iter()
        .map(|(path, _)| path.len())
        .max()
        .unwrap_or(0)
        + 2;
    for (path, purpose) in listing {
        page.push_str(&format!("{path:<width$}{purpose}\n"));
    }
    page.push_str("```\n\n");
    page.push_str(&format!(
        "Every name above is a literal, and every one of them comes from a named constant in the \
         source, so the fragment generation is the `{}` this build writes rather than a \
         placeholder. The [upgrading guide](../guides/upgrading.md) covers what to do when a \
         release changes the layout.\n\n",
        layout::FRAGMENT_CACHE_FILE
    ));

    page.push_str("## Schema versions\n\n");
    page.push_str("| Artifact | Version |\n| --- | --- |\n");
    for (name, version) in [
        (
            layout::GRAPH_FILE.to_string(),
            graph::GRAPH_SCHEMA_VERSION.to_string(),
        ),
        (
            layout::INDEX_STATE_FILE.to_string(),
            devscout_rs::freshness::record::RECORD_VERSION.to_string(),
        ),
        (
            layout::INDEX_DIGESTS_FILE.to_string(),
            devscout_rs::freshness::record::DIGESTS_VERSION.to_string(),
        ),
        (
            layout::IMPORTED_EDGES_FILE.to_string(),
            graph::IMPORTED_EDGES_ARTIFACT_SCHEMA_VERSION.to_string(),
        ),
        (
            compiler_facts.clone(),
            format!(
                "artifact {}, contract {}",
                graph::COMPILER_FACTS_ARTIFACT_SCHEMA_VERSION,
                graph::COMPILER_FACTS_CONTRACT_VERSION
            ),
        ),
        (
            layout::FRAGMENT_CACHE_FILE.to_string(),
            format!("generation {generation} in the name"),
        ),
        (
            layout::QUERIES_LOG_FILE.to_string(),
            telemetry::TELEMETRY_SCHEMA_VERSION.to_string(),
        ),
    ] {
        page.push_str(&format!("| `{name}` | {version} |\n"));
    }
    page.push_str(&format!(
        "\nThe fragment pair and the compiler-facts artifact carry their version in the name; \
         the rest carry a `version` field. `{}` carries none: the manifest is an ordered JSON \
         object whose own shape is its schema.",
        layout::MANIFEST_FILE
    ));
    page.push_str(
        r#" Its optional last key `coverage` holds what the last `map` saw and did not read: counts by file type, and the files nested too deeply; it is absent when there is nothing to state.

"#,
    );

    page.push_str("## Source path identities\n\nA current manifest declares `path_encoding: \"unix-hex-v1\"`. UTF-8 source keys remain literal strings. Other Unix keys contain a leading NUL, `unix:` and lowercase hex for the complete repository-relative native path. Empty, absolute, dot, parent, NUL-containing and noncanonical representations are refused before opening. Configuration inputs remain validated UTF-8 paths. These stored keys are not public input syntax. See [Upgrading](../guides/upgrading.md#native-source-names) for full-scope rebuild and downgrade procedures, and [JSON output](json-output.md#source-paths-and-identifiers) for public rendering.\n\n");
    page.push_str(
        r#"Graph schema 6 appends an optional `external_type_uses` collection after existing fields.
Each record carries `name`, optional source-written `qualified`, repository-relative `file` and
positive `line`. It is explanatory metadata, separate from definitions and edges. Empty collections
are omitted. Queries still read native-path schema 5 without this advice; map and export require
the current schema. Invalid optional evidence supplies no hint while valid core query data stays
readable. Public query JSON remains schema 2.

C# fragment references append optional `typeParameter` after existing fields. `true` identifies a
lexically bound type parameter, `false` positively identifies an ordinary named type, and omitted,
null or invalid values are unknown. Only known ordinary uses can support outside-index advice.
The changed source-content build identity rejects older fragment pairs even with unchanged source
mtimes: a normal map re-extracts source and rebuilds the graph. A further map can reuse the new
compatible fragments. The numeric fragment generation of this release is 66.

"#,
    );
    page.push_str("## Fragment release generation and build identity\n\n");
    page.push_str(
        "After the native source-path transition to generation 65, release preparation advances the numeric fragment cache/index generation once per release. \
         Feature changes take no new number. A build embeds a SHA256 identity over the complete \
         `src/` tree and `Cargo.lock`: sorted canonical relative names and framed raw contents, \
         independent of Git, timestamps or checkout location. Source packages build without Git. \
         Missing or unreadable required inputs fail the build.\n\n\
         Both top-level JSON headers require `build_identity` (64 lowercase hexadecimal characters), \
         the current `payload` form and the owning worktree. The index header also has `graph_sha256`, \
         the digest of the `graph.json` that the same `map` wrote. Reuse admits the entire pair, its \
         matching entry keys and that graph before extraction planning. If the graph has other bytes, \
         `map` extracts every file again. It does the same for a regular file on the \
         superseded list whose modification time is equal to or later than that of the index, or if \
         one of the two times cannot be read. Missing, malformed, incompatible or \
         disagreeing headers, foreign ownership and unsupported payloads make the pair unusable. \
         The next `map` extracts again and atomically replaces the same release-named files, \
         including recovery from an interruption between their writes. No digest-named files \
         accumulate. An identical build with unchanged input and configuration stays warm without \
         extraction or graph rebuild when the graph and cache pass the reuse checks. A superseded \
         file that survives cleanup can still force extraction under the timestamp rule. Strict fact \
         export refuses an unusable pair, or a pair of another graph, until remapped.\n\n",
    );

    page.push_str("## One owner per index\n\n");
    page.push_str(
        "Mapping one worktree changes none of another worktree's indexed answers or line spans. \
         Run `devscout map .` or the intended registered scopes separately in each worktree, \
         including nested worktrees. Nested roots are excluded from the outer map. Fragment \
         caches are reused only within their owning worktree; fragments are never shared across \
         worktrees. A copied foreign-owner artifact remains uncertifiable.\n\n",
    );
    page.push_str(
        "A map holds its own worktree's publication lock for the whole run. Same-worktree maps \
         serialize; maps in different live worktrees progress independently. The in-progress \
         marker precedes input reads, and the certifying record is published last. A query \
         racing a map or following an interrupted map never certifies an unfinished generation. \
         Attachment publication uses the same local lock.\n\n",
    );
    page.push_str(
        "A successful `git worktree remove` immediately removes that worktree's complete index \
         with its administrative directory. After a checkout folder is deleted by hand, the next \
         map in a surviving worktree sweeps its orphan index. Queries, hooks and exports do not \
         perform that scan. Locked entries, unreadable or malformed metadata and busy indexes \
         are retained; a later map can retry a busy index. Cleanup removes only the recognized \
         index namespace, preserving Git metadata and other stores. Malformed metadata at the \
         selected root refuses with `unreadable worktree metadata`.\n\n",
    );
    page.push_str(
        "Upgrades do not adopt or delete the old common-directory index or a Git root's legacy \
         `.scout/manifest.json`. A worktree without its new local index starts unmapped. Remap \
         each worktree and regenerate or re-import its compiler facts and imported edges. Legacy \
         bytes remain available for rollback; see [Upgrading](../guides/upgrading.md). Common \
         telemetry and the private Git-status cache keep their existing locations, and hook \
         SQLite stores remain per-root under `.scout`.\n\n",
    );
    page.push_str(
        "In Git checkouts, map and find use the worktree-local manifest. When map detects \
         `<root>/.scout/manifest.json` or `<git-common-dir>/scout/manifest.json`, it prints one \
         notice listing the paths it found. Those retired files can retain settings excerpts \
         from an older release. Delete the listed files to remove the stored excerpts. Outside \
         Git, `<root>/.scout/manifest.json` is the active manifest and map refreshes its settings \
         purposes.\n\n",
    );
    page.push_str(&format!(
        "Outside a git repository the same tree is written to `<root>/{}/` instead. `devscout \
         init` also adds that directory to the repository's local exclude file so the legacy \
         location is ignored when it is not already tracked.\n\n",
        layout::FALLBACK_DIR
    ));
    page.push_str(
        "The compiler-fact artifact is described in [Compiler facts](../guides/compiler-facts.md), \
         and the imported cross-repo edge set that `import-edges` writes beside the graph in \
         [Cross-repo impact](../guides/cross-repo-impact.md).\n\n",
    );

    page.push_str("## Stores outside the repository\n\n");
    page.push_str("Three stores live outside the repo:\n\n");
    page.push_str(&format!(
        "- **Registry** — `$HOME/{}/{}/{}`, the list of roots `devscout` knows about.\n",
        layout::AGENT_DIR,
        layout::SCOUT_DIR,
        layout::REGISTRY_FILE
    ));
    page.push_str(&format!(
        "- **Read-freshness cache** — `<root>/{}/{}` plus a content-addressed `{}`, both SQLite. \
         These are only written by the agent hooks (`devscout hook read|bash`); plain CLI use \
         does not touch them.\n",
        layout::FALLBACK_DIR,
        layout::CACHE_DB_FILE,
        layout::CONTENT_DB_FILE
    ));
    page.push_str(&format!(
        "- **Hook debug output** — `<root>/{}/{}`, appended to only while `SCOUT_DEBUG=1` or a \
         `<root>/{}/{}` entry turns it on.\n\n",
        layout::FALLBACK_DIR,
        layout::DEBUG_LOG_FILE,
        layout::FALLBACK_DIR,
        layout::DEBUG_MARKER
    ));
    page.push_str(
        "[Environment variables](environment.md) move the registry and the content database.\n\n",
    );

    page.push_str("## SQLite store admission and recovery\n\n");
    page.push_str(
        "Before opening `<root>/.scout/cache.db` or the resolved content database, devscout \
         checks the owning Git worktree's index for the database and its `-wal` and `-shm` \
         sidecars. A tracked path or tracked symlink component refuses that store before SQLite \
         runs, including staged entries and files missing from disk. Symlink targets and linked \
         worktrees use their own indexes. Ignoring an already tracked file does not untrack it.\n\n\
         The content database normally lives at `$HOME/.claude/scout/content.db`. An absolute or \
         relative `SCOUT_CONTENT_DB` may put it inside a repository; with `SCOUT_CONTENT_DB` unset \
         and no [home folder](environment.md) it is `content.db` relative to the current directory. \
         Those repository locations receive the same protection. An explicitly empty override \
         keeps SQLite's temporary-database behavior. Untracked and ignored stores, and genuinely \
         non-Git locations, keep their usual behavior. Git is required only for Git worktrees.\n\n\
         `stats` and the age/session forms of `clear` return exit 1 with an actionable error on \
         stdout. Hooks keep exit 0 and report refusal on stderr: a cache refusal leaves the tool \
         result untouched; a content refusal skips cross-repository dedup only. If tracking \
         cannot be established, `store tracking check failed` refuses the store too; check Git \
         availability and repository metadata before retrying.\n\n\
         Recovery is manual: stop processes using the store, remove the database and its named \
         sidecars from the owning index (for example, `git rm --cached --ignore-unmatch -- \
         .scout/cache.db .scout/cache.db-wal .scout/cache.db-shm`), then discard the untrusted \
         copies and let devscout regenerate them. Use the resolved content database's paths for \
         that store, and add an ignore rule to prevent tracking it again. Review and commit the \
         index changes as appropriate. Devscout performs none of these recovery steps. Admission \
         does not validate untracked bytes or defend against concurrent local path/index \
         replacement.\n\n",
    );

    page.push_str("## Ordering\n\n");
    page.push_str(
        "Artifact ordering is fixed and deterministic by design; do not rely on it staying \
         byte-identical across minor versions. Ordering is load-bearing but not a stability \
         promise.\n\n",
    );

    page.push_str("## What is a contract and what is not\n\n");
    page.push_str(
        "None of the files above is a contract. They are this tool's own storage: their shape, \
         their key order and even their names change between releases, and a consumer that reads \
         them is reading an implementation detail.\n\n",
    );
    page.push_str(
        "[`devscout export`](fact-export.md) is the contract. It reads these artifacts and writes \
         one versioned, schema-described stream, so a storage change stays an internal change \
         rather than becoming a release every consumer has to follow. A fact that is not in that \
         stream is not published, whatever the private files happen to contain.\n",
    );
    page
}

/// Every page, as (path relative to `docs/reference`, content).
pub fn pages(help: &str) -> Vec<(&'static str, String)> {
    vec![
        ("cli.md", cli_page(help)),
        ("environment.md", environment_page()),
        ("exit-codes.md", exit_codes_page()),
        ("storage.md", storage_page()),
    ]
}

/// The artifact names `storage.md` lists, for the single-definition check.
pub fn listed_artifact_names() -> Vec<String> {
    vec![
        layout::MANIFEST_FILE.to_string(),
        layout::REGISTRY_FILE.to_string(),
        layout::CACHE_DB_FILE.to_string(),
        layout::CONTENT_DB_FILE.to_string(),
        layout::INDEX_STATE_FILE.to_string(),
        layout::INDEX_DIGESTS_FILE.to_string(),
        layout::MAP_LOCK_FILE.to_string(),
        layout::STATUS_INDEX_DIR.to_string(),
        layout::GRAPH_FILE.to_string(),
        layout::FRAGMENT_CACHE_FILE.to_string(),
        layout::FRAGMENT_INDEX_FILE.to_string(),
        layout::PROJECT_UNITS_FILE.to_string(),
        layout::RUST_CRATES_FILE.to_string(),
        layout::TRANSPORT_INPUTS_FILE.to_string(),
        layout::TS_INPUTS_FILE.to_string(),
        layout::IMPORTED_EDGES_FILE.to_string(),
        layout::QUERIES_LOG_FILE.to_string(),
        layout::DEBUG_LOG_FILE.to_string(),
    ]
}

/// The section each usage constant is rendered under: the placement a check
/// reads back out of the page.
pub const USAGE_SECTIONS: &[(&str, &str)] = &[
    ("Commands", "COMMANDS_USAGE"),
    ("init", "INIT_USAGE"),
    ("map", "MAP_USAGE"),
    ("clear", "CLEAR_ALL_USAGE"),
    ("clear", "CLEAR_OLDER_THAN_USAGE"),
    ("clear", "CLEAR_SESSION_USAGE"),
    ("stats", "STATS_USAGE"),
    ("find", "FIND_USAGE"),
    ("at", "AT_USAGE"),
    ("batch", "BATCH_USAGE"),
    ("refs, read, impact and tests", "REFS_USAGE"),
    ("refs, read, impact and tests", "READ_USAGE"),
    ("refs, read, impact and tests", "IMPACT_USAGE"),
    ("refs, read, impact and tests", "TESTS_USAGE"),
    ("import-edges", "IMPORT_EDGES_USAGE"),
    ("compiler-facts", "COMPILER_FACTS_USAGE"),
    ("compiler-facts", "COMPILER_FACTS_RUN_USAGE"),
    ("compiler-facts", "COMPILER_FACTS_IMPORT_USAGE"),
    ("compiler-facts", "COMPILER_FACTS_STATUS_USAGE"),
    ("export", "EXPORT_USAGE"),
    ("audit", "AUDIT_USAGE"),
    ("hook", "HOOK_USAGE"),
    ("noop", "NOOP_USAGE"),
    ("parse", "PARSE_USAGE"),
    ("spans", "SPANS_USAGE"),
    ("extract-dump", "EXTRACT_DUMP_USAGE"),
    ("help", "HELP_USAGE"),
];

/// Fence markers inside a body a page embeds verbatim: one would close the
/// block early and leave the rest of the page outside its own fence.
pub fn fence_markers(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~"))
        .map(|line| line.trim().to_string())
        .collect()
}

/// Every environment row missing a name, an effect or a default: the page has
/// to state all three for each variable it documents.
pub fn incomplete_environment_rows() -> Vec<String> {
    let mut problems = Vec::new();
    for row in ENVIRONMENT {
        if row.name.trim().is_empty() || row.effect.trim().is_empty() {
            problems.push(format!("{} has no effect", row.name));
        }
        let default_value = default_of(&row.default_value);
        if default_value.trim().is_empty() || default_value.trim() == "``" {
            problems.push(format!("{} has no default", row.name));
        }
    }
    problems
}
