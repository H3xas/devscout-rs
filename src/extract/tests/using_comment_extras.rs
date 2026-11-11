use super::*;

// A comment inside a using directive is an extra: the grammar lets it stand
// between any two tokens, so it must never be taken for the directive's
// target or counted as its alias name.

/// The using as one comparable tuple: `(alias, target, global, namespace)`,
/// with `alias` empty for a plain using.
fn records(e: &Extraction) -> Vec<(String, String, bool, String)> {
    e.usings
        .iter()
        .map(|u| match u {
            UsingRecord::Alias {
                alias,
                target,
                global,
                namespace,
            } => (alias.clone(), target.clone(), *global, namespace.clone()),
            UsingRecord::Plain {
                text,
                global,
                namespace,
            } => (String::new(), text.clone(), *global, namespace.clone()),
        })
        .collect()
}

fn imports(e: &Extraction) -> Vec<(String, usize, Option<String>)> {
    e.refs
        .iter()
        .filter(|r| r.kind == "imports")
        .map(|r| (r.name.clone(), r.line, r.namespace.clone()))
        .collect()
}

fn using_directives_parse_cleanly(src: &str) -> bool {
    fn walk(node: tree_sitter::Node, clean: &mut bool) {
        if node.kind() == "using_directive" && node.has_error() {
            *clean = false;
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            walk(child, clean);
        }
    }
    let tree = text::new_parser().parse(src, None).expect("parse");
    let mut clean = true;
    walk(tree.root_node(), &mut clean);
    clean
}

fn plain(target: &str, global: bool, namespace: &str) -> (String, String, bool, String) {
    (String::new(), target.into(), global, namespace.into())
}

fn alias(name: &str, target: &str, global: bool) -> (String, String, bool, String) {
    (name.into(), target.into(), global, String::new())
}

/// Each written form records `expected`, and so does its clean spelling.
fn assert_records(cases: &[(&str, &str)], expected: (String, String, bool, String)) {
    for (clean, written) in cases {
        assert!(
            using_directives_parse_cleanly(written),
            "{written:?} lies inside the supported envelope only when it parses cleanly"
        );
        let base = extract_src(clean);
        let commented = extract_src(written);
        assert_eq!(records(&base), vec![expected.clone()], "{clean:?}");
        assert_eq!(records(&commented), records(&base), "{written:?}");
        assert_eq!(imports(&commented), imports(&base), "{written:?}");
        assert_eq!(
            imports(&base),
            vec![(expected.1.clone(), 1, None)],
            "{clean:?}"
        );
    }
}

#[test]
fn using_comment_extras_ac_1_a_plain_using_skips_a_comment_around_its_target() {
    assert_records(
        &[
            ("using App.Widgets;", "using /*c*/ App.Widgets;"),
            ("using App.Widgets;", "using App.Widgets /*c*/;"),
            ("using App.Widgets;", "using // c\nApp.Widgets;"),
        ],
        plain("App.Widgets", false, ""),
    );
}

#[test]
fn using_comment_extras_ac_1_a_static_using_skips_a_comment_beside_its_keyword() {
    assert_records(
        &[
            ("using static App.Tools;", "using static /*c*/ App.Tools;"),
            ("using static App.Tools;", "using /*c*/ static App.Tools;"),
        ],
        plain("App.Tools", false, ""),
    );
}

#[test]
fn using_comment_extras_ac_1_a_global_using_keeps_its_flag_past_a_comment() {
    assert_records(
        &[(
            "global using App.Widgets;",
            "global /*c*/ using App.Widgets;",
        )],
        plain("App.Widgets", true, ""),
    );
}

#[test]
fn using_comment_extras_ac_1_a_global_qualified_target_skips_a_comment() {
    assert_records(
        &[(
            "using global::App.Widgets;",
            "using /*c*/ global::App.Widgets;",
        )],
        plain("global::App.Widgets", false, ""),
    );
}

#[test]
fn using_comment_extras_ac_1_a_namespace_block_using_keeps_its_namespace() {
    let clean = "namespace App\n{\n    using Widgets;\n}\n";
    let written = "namespace App\n{\n    using /*c*/ Widgets;\n}\n";
    assert!(using_directives_parse_cleanly(written));
    let base = extract_src(clean);
    let commented = extract_src(written);
    assert_eq!(records(&base), vec![plain("Widgets", false, "App")]);
    assert_eq!(records(&commented), records(&base));
    assert_eq!(imports(&commented), imports(&base));
    assert_eq!(imports(&base), vec![("Widgets".to_string(), 3, None)]);
}

#[test]
fn using_comment_extras_ac_2_an_alias_keeps_its_name_past_a_comment() {
    let clean = "using W = App.Widgets.Widget;";
    assert_records(
        &[
            (clean, "using W = /*c*/ App.Widgets.Widget;"),
            (clean, "using W /*c*/ = App.Widgets.Widget;"),
            (clean, "using /*c*/ W = App.Widgets.Widget;"),
            (clean, "using W = App.Widgets.Widget /*c*/;"),
            (clean, "using W = // c\nApp.Widgets.Widget;"),
        ],
        alias("W", "App.Widgets.Widget", false),
    );
}

#[test]
fn using_comment_extras_ac_2_a_namespace_block_alias_keeps_its_namespace() {
    let clean = "namespace App\n{\n    using W = Widgets.Widget;\n}\n";
    let written = "namespace App\n{\n    using W = /*c*/ Widgets.Widget;\n}\n";
    assert!(using_directives_parse_cleanly(written));
    let base = extract_src(clean);
    let commented = extract_src(written);
    assert_eq!(
        records(&base),
        vec![("W".into(), "Widgets.Widget".into(), false, "App".into())]
    );
    assert_eq!(records(&commented), records(&base));
    assert_eq!(imports(&commented), imports(&base));
}

#[test]
fn using_comment_extras_ac_2_a_global_alias_keeps_its_flag_past_a_comment() {
    assert_records(
        &[(
            "global using W = App.Widgets.Widget;",
            "global using W = /*c*/ App.Widgets.Widget;",
        )],
        alias("W", "App.Widgets.Widget", true),
    );
}

#[test]
fn using_comment_extras_ac_2_an_unsafe_alias_keeps_its_name_past_a_comment() {
    assert_records(
        &[("using unsafe P = int*;", "using unsafe /*c*/ P = int*;")],
        alias("P", "int*", false),
    );
}

#[test]
fn using_comment_extras_ac_4_a_directive_with_a_parse_error_keeps_its_record() {
    for (written, expected) in [
        ("using W = ;", alias("W", "=", false)),
        ("using App..Widgets;", plain("App..Widgets", false, "")),
        (
            "using W = /*c*/ App..Widgets;",
            plain("App..Widgets", false, ""),
        ),
    ] {
        assert!(
            !using_directives_parse_cleanly(written),
            "{written:?} must parse with an error to stand for the malformed case"
        );
        assert_eq!(
            records(&extract_src(written)),
            vec![expected],
            "{written:?}"
        );
    }
}

#[test]
fn using_comment_extras_ac_2_an_alias_keeps_its_name_past_several_comments() {
    assert_records(
        &[(
            "using W = App.Widgets.Widget;",
            "using /*a*/ W /*b*/ = /*c*/ App./*d*/Widgets.Widget /*e*/;",
        )],
        alias("W", "App.Widgets.Widget", false),
    );
}

#[test]
fn using_comment_extras_ac_2_an_alias_of_any_target_type_keeps_its_name_past_a_comment() {
    for (clean, written, target) in [
        (
            "using P = (int, int);",
            "using P = /*c*/ (int, int);",
            "(int,int)",
        ),
        (
            "using L = System.Collections.Generic.List<int>;",
            "using L = /*c*/ System.Collections.Generic.List<int> /*d*/;",
            "System.Collections.Generic.List<int>",
        ),
        (
            "using W = global::App.Widgets.Widget;",
            "using W = global::App.Widgets.Widget /*c*/;",
            "global::App.Widgets.Widget",
        ),
    ] {
        assert_records(
            &[(clean, written)],
            alias(clean_alias(clean), target, false),
        );
    }
}

fn clean_alias(clean: &str) -> &str {
    clean
        .trim_start_matches("using ")
        .split(' ')
        .next()
        .expect("an alias name")
}
