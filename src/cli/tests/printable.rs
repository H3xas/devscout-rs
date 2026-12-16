// Repository text in the text output of every verb. The verbs come from
// `QUERY_VERBS`, so a new verb fails here until it has a case.

use std::path::Path;

use crate::cli::call::{query_call, QUERY_VERBS};
use crate::cli::{at, batch};
use crate::enclosing;

// A path, a member and a purpose that each hold a line break.
const CALLER: &str = "src/a\nsecond line\u{1b}[2J\u{202e}.cs";
const WIDGET: &str = "src/Widget.cs";
const PURPOSE: &str = "widget\nsecond line\u{1b}[2J";

const WIDGET_CS: &str =
    "namespace Gadgets;\npublic class Widget\n{\n    public int Run() { return 0; }\n}\n";
const CALLER_CS: &str = "namespace Gadgets;\npublic class Caller\n{\n    private Widget w = new Widget();\n    [Fact] public int Go() { return w.Run(); } /* \u{1b}[2J\rsecond line */\n}\n";

// The graph and manifest of a mapped folder, with the caller's file present
// only where the platform can hold its name.
fn mapped_root(prefix: &str) -> crate::test_process::TestPath {
    let root = crate::test_process::fresh_dir(&format!("scout-cli-{prefix}"));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join(WIDGET), WIDGET_CS).unwrap();
    #[cfg(unix)]
    std::fs::write(root.join(CALLER), CALLER_CS).unwrap();
    std::fs::create_dir_all(root.join(".scout").join("graph")).unwrap();
    let manifest = serde_json::json!({
        "path_encoding": "unix-hex-v1",
        "entries": { CALLER: { "purpose": PURPOSE, "source": "comment" } },
    });
    std::fs::write(
        root.join(".scout").join("manifest.json"),
        manifest.to_string(),
    )
    .unwrap();
    let fragments = [(WIDGET, WIDGET_CS), (CALLER, CALLER_CS)]
        .iter()
        .map(|(path, source)| {
            (
                (*path).to_string(),
                crate::graph::fragment_from_extraction(&crate::extract::extract(source)),
            )
        })
        .collect::<Vec<_>>();
    let graph = crate::resolve::resolve_graph(&root, &fragments);
    std::fs::write(
        root.join(".scout").join("graph").join("graph.json"),
        serde_json::to_string(&graph).unwrap(),
    )
    .unwrap();
    root
}

fn calls_of(verb: &str) -> Vec<Vec<&'static str>> {
    match verb {
        "find" => vec![vec!["find", "Go"], vec!["find", "widget"]],
        "refs" => vec![
            vec!["refs", "Widget"],
            vec!["refs", "Widget.Run"],
            vec!["refs", "Widget", "--compact"],
            vec!["refs", "Caller", "--out"],
            vec!["refs", "Caler"],
        ],
        "read" => vec![vec!["read", "Widget"], vec!["read", "Caller"]],
        "impact" => vec![
            vec!["impact", "Widget"],
            vec!["impact", "Widget", "--compact"],
        ],
        "tests" => vec![vec!["tests", "Caller"], vec!["tests", "Widget"]],
        _ => panic!("`{verb}` needs a case here"),
    }
}

fn assert_printable(text: &str, what: &str) {
    assert!(
        !text.lines().any(|line| line.starts_with("second line")),
        "{what}: repository text started a line: {text:?}"
    );
    assert!(
        !text
            .chars()
            .any(|ch| { (ch.is_control() && !matches!(ch, '\n' | '\t')) || ch == '\u{202e}' }),
        "{what}: a control code got through: {text:?}"
    );
}

fn argv(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_string()).collect()
}

fn batch_answer(root: &Path, args: &[&str]) -> (String, String) {
    let input = format!("{}\n", serde_json::to_string(args).unwrap());
    let mut output = Vec::new();
    batch::run(root, &mut input.as_bytes(), &mut output).expect("the batch reads its line");
    let record: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let field = |key: &str| record[key].as_str().unwrap().to_string();
    (field("stdout"), field("stderr"))
}

#[test]
fn printable_output_ac_1_every_text_verb() {
    crate::test_process::run_test(None, || {
        let root = mapped_root("printable-verbs");
        for verb in QUERY_VERBS {
            let mut shown = false;
            for args in calls_of(verb) {
                let call = query_call(&root, &argv(&args));
                assert_printable(&call.stdout, &format!("{args:?} stdout"));
                assert_printable(&call.stderr, &format!("{args:?} stderr"));
                shown |= call
                    .stdout
                    .contains("src/a\\nsecond line\\x1b[2J\\u{202e}.cs");
                let (stdout, stderr) = batch_answer(&root, &args);
                assert_eq!(stdout, call.stdout, "batch {args:?}");
                assert_printable(&stderr, &format!("batch {args:?} stderr"));
            }
            assert!(shown, "`{verb}` shows the escaped path");
        }
    })
}

#[test]
fn printable_output_ac_1_a_next_command_with_a_control_character_is_left_out() {
    let argv = |arg: &str| vec!["read".to_string(), arg.to_string()];
    assert_eq!(crate::render::next_line(&[argv("a\nb")]), None);
    assert_eq!(
        crate::render::next_line(&[argv("a\u{1b}b"), argv("Widget")]).as_deref(),
        Some("next: devscout read Widget")
    );
}

#[test]
fn printable_output_ac_1_at_names() {
    let answer = enclosing::Answer {
        rows: vec![enclosing::Row {
            kind: "method",
            name: "K.name\nsecond line\u{1b}[2J".to_string(),
            start_line: 1,
            end_line: 2,
            depth: 0,
        }],
        parse_errors: true,
    };
    let (out, note) = at::text_answer(CALLER, 1, &answer);
    assert_eq!(
        out.lines().count(),
        1,
        "one declaration is one line: {out:?}"
    );
    assert_printable(&out, "at row");
    assert_printable(&note.unwrap(), "at note");

    let none = enclosing::Answer {
        rows: Vec::new(),
        parse_errors: false,
    };
    assert_printable(&at::text_answer(CALLER, 1, &none).0, "at without a row");
    let (_, refusal, _) = at::refuse(format!("{CALLER}: no such file"));
    assert_printable(&refusal, "at refusal");
}
