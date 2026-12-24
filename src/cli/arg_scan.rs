// The one argument scan every verb runs before its own parser.
//
// A verb that keeps its own hand-written parser must not read an argument it
// does not declare as a scope directory, a query word or a file path. The scan
// answers help or a refusal before any verb arm runs, so no such token reaches
// a parser. It never rewrites the argument list: each verb's own parser stays
// the one source of a declared flag's behavior.

use crate::exit::{EXIT_FAILURE, EXIT_USAGE};
use crate::usage;

/// One flag a verb declares.
pub struct DeclaredFlag {
    /// The exact token the parser reads, dashes included.
    pub name: &'static str,
    /// Whether the next token is this flag's value rather than an argument.
    pub takes_value: bool,
}

const fn flag(name: &'static str) -> DeclaredFlag {
    DeclaredFlag {
        name,
        takes_value: false,
    }
}

const fn value(name: &'static str) -> DeclaredFlag {
    DeclaredFlag {
        name,
        takes_value: true,
    }
}

/// Where a refusal prints and which status it returns.
#[derive(Clone, Copy)]
pub enum Refusal {
    /// The scan prints the message and returns this status.
    Scan {
        /// The process status the refusal returns.
        code: i32,
        /// Whether the message goes to stderr rather than stdout.
        on_stderr: bool,
    },
    /// The verb's own parser refuses, because it owns a rule the scan cannot
    /// state, as `audit`'s stream choice under `--json` is.
    VerbOwn,
}

/// Who answers a help request for one row.
#[derive(Clone, Copy)]
pub enum HelpAnswer {
    /// The scan prints the row's usage text.
    Usage,
    /// The verb's own dispatch arm answers. `help` prints the top-level help
    /// text from its arm byte for byte, so its row leaves the request there
    /// rather than printing a usage line.
    VerbOwn,
}

/// One verb's row in the scan table.
pub struct VerbScan {
    /// The verb name the row matches.
    pub verb: &'static str,
    /// The sub-verb this row applies to, or `None` for a verb and verb groups.
    pub sub: Option<&'static str>,
    /// The usage text the help answer prints, one entry per line, in order.
    pub usage: &'static [&'static str],
    /// The flags the verb's own parser reads.
    pub flags: &'static [DeclaredFlag],
    /// Where a refusal prints and which status it returns.
    pub refusal: Refusal,
    /// Who answers a help request.
    pub help: HelpAnswer,
}

/// The plumbing verbs report a refusal with the failure status on stderr.
const PLUMBING: Refusal = Refusal::Scan {
    code: EXIT_FAILURE,
    on_stderr: true,
};

/// The query and index verbs report a refusal with the usage status, returned
/// to the caller that prints it.
const QUERY: Refusal = Refusal::Scan {
    code: EXIT_USAGE,
    on_stderr: false,
};

/// `export` writes its own output, so its refusal goes straight to stderr.
const STDERR_USAGE: Refusal = Refusal::Scan {
    code: EXIT_USAGE,
    on_stderr: true,
};

/// `audit` keeps its refusal in its own parser.
const OWN: Refusal = Refusal::VerbOwn;

/// The scan answers a help request with the row's usage text.
const SCAN_HELP: HelpAnswer = HelpAnswer::Usage;

/// The verb's own dispatch arm answers a help request.
const OWN_HELP: HelpAnswer = HelpAnswer::VerbOwn;

/// The flags `refs`, `read`, `impact` and `tests` share.
const QUERY_FLAGS: &[DeclaredFlag] = &[
    flag("--no-guess"),
    flag("--no-dispatch"),
    flag("--no-bus"),
    value("--pick"),
    flag("--json"),
    flag("--compact"),
];

const REFS_FLAGS: &[DeclaredFlag] = &[
    flag("--out"),
    flag("--all"),
    flag("--no-guess"),
    flag("--no-dispatch"),
    flag("--no-bus"),
    value("--pick"),
    flag("--json"),
    flag("--compact"),
];

const IMPACT_FLAGS: &[DeclaredFlag] = &[
    value("--hops"),
    flag("--no-iface"),
    flag("--no-guess"),
    flag("--no-dispatch"),
    flag("--no-bus"),
    flag("--no-imports"),
    value("--iface-max-fanin"),
    value("--hub-max-indegree"),
    value("--pick"),
    flag("--json"),
    flag("--compact"),
];

const COMPILER_FACTS_RUN_FLAGS: &[DeclaredFlag] = &[
    value("--solution"),
    value("--target"),
    value("--configuration"),
    value("--platform"),
    value("--capabilities"),
    value("--timeout-ms"),
    value("--output-cap-bytes"),
];

const COMPILER_FACTS_IMPORT_FLAGS: &[DeclaredFlag] = &[
    value("--target"),
    value("--configuration"),
    value("--platform"),
];

const AUDIT_FLAGS: &[DeclaredFlag] = &[
    value("--semantic"),
    value("--units"),
    value("--defs"),
    flag("--json"),
    value("--assert"),
    value("--fp-sites"),
];

/// Every verb row, in the order the top-level help text lists the verbs.
pub static VERBS: &[VerbScan] = &[
    VerbScan {
        verb: "noop",
        sub: None,
        usage: &[usage::NOOP_USAGE],
        flags: &[],
        refusal: PLUMBING,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "parse",
        sub: None,
        usage: &[usage::PARSE_USAGE],
        flags: &[],
        refusal: PLUMBING,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "spans",
        sub: None,
        usage: &[usage::SPANS_USAGE],
        flags: &[],
        refusal: PLUMBING,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "extract-dump",
        sub: None,
        usage: &[usage::EXTRACT_DUMP_USAGE],
        flags: &[],
        refusal: PLUMBING,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "hook",
        sub: None,
        usage: &[usage::HOOK_USAGE],
        flags: &[],
        refusal: PLUMBING,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "refs",
        sub: None,
        usage: &[usage::REFS_USAGE],
        flags: REFS_FLAGS,
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "read",
        sub: None,
        usage: &[usage::READ_USAGE],
        flags: QUERY_FLAGS,
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "impact",
        sub: None,
        usage: &[usage::IMPACT_USAGE],
        flags: IMPACT_FLAGS,
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "tests",
        sub: None,
        usage: &[usage::TESTS_USAGE],
        flags: QUERY_FLAGS,
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "find",
        sub: None,
        usage: &[usage::FIND_USAGE],
        flags: &[flag("--resources")],
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "at",
        sub: None,
        usage: &[usage::AT_USAGE],
        flags: &[flag("--json")],
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "batch",
        sub: None,
        usage: &[usage::BATCH_USAGE],
        flags: &[],
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "import-edges",
        sub: None,
        usage: &[usage::IMPORT_EDGES_USAGE],
        flags: &[value("--repo")],
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "compiler-facts",
        sub: None,
        usage: &[usage::COMPILER_FACTS_USAGE],
        flags: &[],
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "compiler-facts",
        sub: Some("run"),
        usage: &[usage::COMPILER_FACTS_RUN_USAGE],
        flags: COMPILER_FACTS_RUN_FLAGS,
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "compiler-facts",
        sub: Some("import"),
        usage: &[usage::COMPILER_FACTS_IMPORT_USAGE],
        flags: COMPILER_FACTS_IMPORT_FLAGS,
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "compiler-facts",
        sub: Some("status"),
        usage: &[usage::COMPILER_FACTS_STATUS_USAGE],
        flags: &[],
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "export",
        sub: None,
        usage: &[usage::EXPORT_USAGE],
        flags: &[value("--out")],
        refusal: STDERR_USAGE,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "map",
        sub: None,
        usage: &[usage::MAP_USAGE],
        flags: &[flag("--refresh"), flag("--no-semantic")],
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "stats",
        sub: None,
        usage: &[usage::STATS_USAGE],
        flags: &[],
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "clear",
        sub: None,
        usage: &[
            usage::CLEAR_ALL_USAGE,
            usage::CLEAR_OLDER_THAN_USAGE,
            usage::CLEAR_SESSION_USAGE,
        ],
        flags: &[flag("--all"), value("--older-than"), value("--session")],
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "init",
        sub: None,
        usage: &[usage::INIT_USAGE],
        flags: &[value("--label"), flag("--no-hooks"), flag("--no-map")],
        refusal: QUERY,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "audit",
        sub: None,
        usage: &[usage::AUDIT_USAGE],
        flags: AUDIT_FLAGS,
        refusal: OWN,
        help: SCAN_HELP,
    },
    VerbScan {
        verb: "help",
        sub: None,
        usage: &[usage::HELP_USAGE],
        flags: &[],
        refusal: QUERY,
        help: OWN_HELP,
    },
];

/// The row for a verb and its arguments: a sub-verb row when the first
/// argument names one, else the verb's own row.
pub fn row_for(verb: &str, args: &[String]) -> Option<&'static VerbScan> {
    let mut group = None;
    for row in VERBS.iter().filter(|row| row.verb == verb) {
        match row.sub {
            None => group = Some(row),
            Some(sub) if args.first().map(String::as_str) == Some(sub) => return Some(row),
            Some(_) => {}
        }
    }
    group
}

/// What the scan answers for one argument list.
pub enum Answer {
    /// No help request that the scan answers, and no undeclared flag: the
    /// verb runs unchanged.
    Run,
    /// The usage text to print on stdout, exit 0.
    Help(String),
    /// The message to print, its status and its stream.
    Refuse {
        /// The two-line message: the refusal line, then the verb's usage.
        text: String,
        /// The process status the refusal returns.
        code: i32,
        /// Whether the message goes to stderr rather than stdout.
        on_stderr: bool,
    },
}

/// A token that reads as a flag to every parser here: one leading dash and at
/// least one more character. A lone `-` stays a positional argument.
fn is_flag_shaped(token: &str) -> bool {
    token.starts_with('-') && token != "-"
}

/// The usage text a row prints: its own constants in order. A verb group's
/// row also carries its sub-verb rows' constants, so one help answer lists
/// the whole group.
pub fn usage_text(row: &VerbScan) -> String {
    if row.sub.is_none() && row.verb == "compiler-facts" {
        return VERBS
            .iter()
            .filter(|candidate| candidate.verb == row.verb)
            .flat_map(|candidate| candidate.usage.iter())
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
    }
    row.usage.join("\n")
}

/// Scans a full argument vector, program name included.
///
/// The help request wins in any position, including the value position of a
/// value-taking flag. A row whose help answer is the verb's own leaves that
/// request to the verb arm. Then a walk in order skips each value-taking
/// flag's own value and refuses the first flag-shaped token the row does not
/// declare.
pub fn scan(args: &[String]) -> Answer {
    let Some(verb) = args.get(1).map(String::as_str) else {
        return Answer::Run;
    };
    let rest = &args[2..];
    let Some(row) = row_for(verb, rest) else {
        return Answer::Run;
    };
    if rest.iter().any(|token| token == "--help" || token == "-h") {
        return match row.help {
            HelpAnswer::Usage => Answer::Help(usage_text(row)),
            HelpAnswer::VerbOwn => Answer::Run,
        };
    }
    let Refusal::Scan { code, on_stderr } = row.refusal else {
        return Answer::Run;
    };
    let mut skip_value = false;
    for token in rest {
        if skip_value {
            skip_value = false;
            continue;
        }
        if let Some(declared) = row.flags.iter().find(|declared| declared.name == token) {
            skip_value = declared.takes_value;
            continue;
        }
        if is_flag_shaped(token) {
            return Answer::Refuse {
                text: format!(
                    "error: unrecognized argument '{}'\n{}",
                    crate::printable::inline(token),
                    usage_text(row)
                ),
                code,
                on_stderr,
            };
        }
    }
    Answer::Run
}
