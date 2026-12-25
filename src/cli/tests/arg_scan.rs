use crate::cli::arg_scan::{scan, Answer};
use crate::usage;

fn scan_of(args: &[&str]) -> Answer {
    let mut full = vec!["devscout".to_string()];
    full.extend(args.iter().map(|arg| arg.to_string()));
    scan(&full)
}

fn help_text(answer: Answer) -> String {
    match answer {
        Answer::Help(text) => text,
        _ => panic!("the scan did not answer help"),
    }
}

fn refusal(answer: Answer) -> (String, i32, bool) {
    match answer {
        Answer::Refuse {
            text,
            code,
            on_stderr,
        } => (text, code, on_stderr),
        _ => panic!("the scan did not refuse"),
    }
}

#[test]
fn help_wins_in_the_first_middle_last_and_value_position() {
    for args in [
        &["init", "--help"][..],
        &["init", "src", "--help"][..],
        &["init", "src", "-h"][..],
        &["init", "--label", "--help"][..],
        &["init", "--label", "-h"][..],
    ] {
        assert_eq!(help_text(scan_of(args)), usage::INIT_USAGE);
    }
    assert_eq!(
        help_text(scan_of(&["clear", "--session", "abc", "--help"])),
        format!(
            "{}\n{}\n{}",
            usage::CLEAR_ALL_USAGE,
            usage::CLEAR_OLDER_THAN_USAGE,
            usage::CLEAR_SESSION_USAGE
        )
    );
}

#[test]
fn a_lone_dash_is_positional() {
    assert!(matches!(scan_of(&["init", "-"]), Answer::Run));
    assert!(matches!(scan_of(&["refs", "-"]), Answer::Run));
}

#[test]
fn the_value_of_a_value_taking_flag_is_never_classified() {
    // `--bogus` is `--label`'s value here, so the scan leaves it alone. The
    // verb's own parser then keeps its current rule for a flag-shaped value.
    assert!(matches!(
        scan_of(&["init", "--label", "--bogus"]),
        Answer::Run
    ));
    assert!(matches!(
        scan_of(&["refs", "Foo", "--pick", "--jsno"]),
        Answer::Run
    ));
}

#[test]
fn a_value_taking_flag_at_the_end_is_not_refused() {
    assert!(matches!(scan_of(&["init", "--label"]), Answer::Run));
    assert!(matches!(scan_of(&["clear", "--older-than"]), Answer::Run));
}

#[test]
fn a_declared_flag_is_not_refused() {
    assert!(matches!(
        scan_of(&["refs", "Foo", "--pick", "1", "--json"]),
        Answer::Run
    ));
    assert!(matches!(
        scan_of(&["map", "--refresh", "--no-semantic", "src"]),
        Answer::Run
    ));
}

#[test]
fn the_first_undeclared_flag_is_named_with_the_verbs_usage() {
    let (text, code, on_stderr) = refusal(scan_of(&["refs", "Foo", "--pick", "1", "--jsno"]));
    assert_eq!(
        text,
        format!(
            "error: unrecognized argument '--jsno'\n{}",
            usage::REFS_USAGE
        )
    );
    assert_eq!(code, 2);
    assert!(!on_stderr);
}

#[test]
fn the_plumbing_verbs_refuse_on_stderr_with_the_failure_status() {
    let (text, code, on_stderr) = refusal(scan_of(&["noop", "--bogus"]));
    assert_eq!(
        text,
        format!(
            "error: unrecognized argument '--bogus'\n{}",
            usage::NOOP_USAGE
        )
    );
    assert_eq!(code, 1);
    assert!(on_stderr);

    let (_, code, on_stderr) = refusal(scan_of(&["hook", "read", "--bogus"]));
    assert_eq!(code, 1);
    assert!(on_stderr);
}

#[test]
fn export_refuses_on_stderr_with_the_usage_status() {
    let (_, code, on_stderr) = refusal(scan_of(&["export", "--bogus"]));
    assert_eq!(code, 2);
    assert!(on_stderr);
}

#[test]
fn compiler_facts_selects_the_sub_verb_row() {
    assert_eq!(
        help_text(scan_of(&["compiler-facts", "run", "--help"])),
        usage::COMPILER_FACTS_RUN_USAGE
    );
    assert_eq!(
        help_text(scan_of(&["compiler-facts", "bogus", "-h"])),
        format!(
            "{}\n{}\n{}\n{}",
            usage::COMPILER_FACTS_USAGE,
            usage::COMPILER_FACTS_RUN_USAGE,
            usage::COMPILER_FACTS_IMPORT_USAGE,
            usage::COMPILER_FACTS_STATUS_USAGE
        )
    );
    let (text, _, _) = refusal(scan_of(&["compiler-facts", "run", "--bogus"]));
    assert_eq!(
        text,
        format!(
            "error: unrecognized argument '--bogus'\n{}",
            usage::COMPILER_FACTS_RUN_USAGE
        )
    );
}

#[test]
fn hook_shares_one_row_across_its_filters() {
    assert_eq!(
        help_text(scan_of(&["hook", "read", "--help"])),
        usage::HOOK_USAGE
    );
    assert_eq!(
        help_text(scan_of(&["hook", "bogus", "--help"])),
        usage::HOOK_USAGE
    );
}

#[test]
fn audit_answers_help_and_leaves_its_refusal_to_its_own_parser() {
    assert_eq!(help_text(scan_of(&["audit", "--help"])), usage::AUDIT_USAGE);
    assert!(matches!(scan_of(&["audit", "--bogus"]), Answer::Run));
}

#[test]
fn an_unknown_command_is_left_to_dispatch() {
    assert!(matches!(scan_of(&["frobnicate", "--bogus"]), Answer::Run));
}

#[test]
fn help_refuses_an_undeclared_flag_with_its_own_usage() {
    for (args, token) in [
        (&["help", "--bogus"][..], "--bogus"),
        (&["help", "foo", "--bogus", "-x"][..], "--bogus"),
        (&["help", "--version"][..], "--version"),
        (&["help", "--help=x"][..], "--help=x"),
    ] {
        let (text, code, on_stderr) = refusal(scan_of(args));
        assert_eq!(
            text,
            format!(
                "error: unrecognized argument '{token}'\n{}",
                usage::HELP_USAGE
            ),
            "{args:?}"
        );
        assert_eq!(code, 2, "{args:?}");
        assert!(!on_stderr, "{args:?}");
    }
}

#[test]
fn help_leaves_a_help_request_to_its_own_arm() {
    for args in [
        &["help"][..],
        &["help", "foo"][..],
        &["help", "-"][..],
        &["help", "--help"][..],
        &["help", "-h"][..],
        &["help", "--bogus", "--help"][..],
        &["help", "-h", "--bogus"][..],
    ] {
        assert!(matches!(scan_of(args), Answer::Run), "{args:?}");
    }
}
