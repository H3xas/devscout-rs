use super::*;

fn fragment(source: &str, grammar: crate::parse::TsGrammar) -> TsFragment {
    let units = crate::parse::utf16_units(source);
    let tree = crate::parse::parse_ts_js(&units, grammar).unwrap();
    extract_ts_fragment(tree.root_node(), &crate::parse::utf16_bytes(&units))
}

#[test]
fn file_scope_defs_ac_1_fragment_marks_only_non_exported_declarations() {
    let source = "export function publicName() {}\nfunction localName() {}\nconst bound = require('m'), kept = 1;\n";
    for grammar in [
        crate::parse::TsGrammar::Javascript,
        crate::parse::TsGrammar::Typescript,
    ] {
        let f = fragment(source, grammar);
        assert_eq!(
            f.defs
                .iter()
                .map(|d| (d.name.as_str(), d.local))
                .collect::<Vec<_>>(),
            vec![("publicName", false), ("localName", true), ("kept", true)]
        );
        let json = serde_json::to_value(&f.defs).unwrap();
        assert!(json[0].get("local").is_none());
        assert_eq!(json[1]["local"], true);
        assert_eq!(json[2]["local"], true);
    }
}

#[test]
fn file_scope_defs_ac_2_nested_wrappers_are_collected_in_source_order() {
    let source = "function first() {}\n(function() { function inner() {} (() => { function deep() {} })(); })();\n";
    for grammar in [
        crate::parse::TsGrammar::Javascript,
        crate::parse::TsGrammar::Typescript,
    ] {
        let f = fragment(source, grammar);
        assert_eq!(
            f.defs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
            vec!["first", "inner", "deep"]
        );
    }
}

#[test]
fn file_scope_defs_ac_5_exported_require_bindings_remain_defs() {
    for (source, name) in [
        (
            "const whole = require('./m');\nmodule.exports = whole;",
            "whole",
        ),
        ("const prop = require('./m');\nexports.prop = prop;", "prop"),
        ("const esm = require('./m');\nexport { esm };", "esm"),
    ] {
        for grammar in [
            crate::parse::TsGrammar::Javascript,
            crate::parse::TsGrammar::Typescript,
        ] {
            let f = fragment(source, grammar);
            assert!(
                f.defs.iter().any(|d| d.name == name && !d.local),
                "{source}"
            );
        }
    }
    for grammar in [
        crate::parse::TsGrammar::Javascript,
        crate::parse::TsGrammar::Typescript,
    ] {
        let f = fragment(
            "const dflt = require('./m');\nexport default dflt;",
            grammar,
        );
        assert!(f.defs.iter().all(|d| d.name != "dflt"));
    }
}

fn def_rows(f: &TsFragment) -> Vec<(String, String, usize, usize, bool)> {
    f.defs
        .iter()
        .map(|d| (d.name.clone(), d.kind.clone(), d.line, d.end_line, d.local))
        .collect()
}

fn ref_rows(f: &TsFragment) -> Vec<(String, String, usize)> {
    f.refs
        .iter()
        .map(|r| (r.kind.clone(), r.name.clone(), r.line))
        .collect()
}

fn js(source: &str, grammar: crate::parse::TsGrammar) -> TsFragment {
    fragment(source, grammar)
}

const JS_AND_TS: [crate::parse::TsGrammar; 2] = [
    crate::parse::TsGrammar::Javascript,
    crate::parse::TsGrammar::Typescript,
];

#[test]
fn iife_require_shadow_ac_1_declaration_kinds_and_orders() {
    let cases: [(&str, &str); 6] = [
        ("function helper() {}", "function"),
        ("function* helper() {}", "function"),
        ("class helper {}", "class"),
        ("const helper = 1;", "const"),
        ("let helper = 1;", "const"),
        ("var helper = 1;", "const"),
    ];
    for grammar in JS_AND_TS {
        for (decl, kind) in cases {
            let source = format!(
                "(function () {{ const helper = require('./h'); helper(); }})();\n(function () {{ {decl} helper(); }})();\n"
            );
            let f = js(&source, grammar);
            assert_eq!(
                def_rows(&f),
                vec![("helper".to_string(), kind.to_string(), 2, 2, true)],
                "{decl}"
            );
        }
    }
}

#[test]
fn iife_require_shadow_ac_1_typescript_declaration_kinds() {
    let cases: [(&str, &str); 6] = [
        ("function helper(): void {}", "function"),
        ("class helper {}", "class"),
        ("abstract class helper {}", "class"),
        ("interface helper {}", "interface"),
        ("type helper = string;", "type"),
        ("enum helper {}", "enum"),
    ];
    for (decl, kind) in cases {
        let source = format!(
            "(function () {{ const helper = require('./h'); }})();\n(function () {{ {decl} }})();\n"
        );
        let f = js(&source, crate::parse::TsGrammar::Typescript);
        assert_eq!(
            def_rows(&f),
            vec![("helper".to_string(), kind.to_string(), 2, 2, true)],
            "{decl}"
        );
    }
}

#[test]
fn iife_require_shadow_ac_1_binding_patterns_and_orders() {
    let cases = [
        "const { helper } = require('./h');",
        "const { other: helper } = require('./h');",
        "const [helper] = require('./h');",
        "const { helper = 1 } = require('./h');",
    ];
    for grammar in JS_AND_TS {
        for binding in cases {
            let source = format!(
                "(function () {{ {binding} helper(); }})();\n(function () {{ function helper() {{}} helper(); }})();\n"
            );
            let f = js(&source, grammar);
            assert_eq!(
                def_rows(&f),
                vec![("helper".to_string(), "function".to_string(), 2, 2, true)],
                "{binding}"
            );
        }
    }

    let concrete_first =
        "(function () { function helper() {} helper(); })();\n(function () { const helper = require('./h'); helper(); })();\n";
    let require_first =
        "(function () { const helper = require('./h'); helper(); })();\n(function () { function helper() {} helper(); })();\n";
    for (source, line) in [(concrete_first, 1), (require_first, 2)] {
        let f = js(source, crate::parse::TsGrammar::Javascript);
        assert_eq!(
            def_rows(&f),
            vec![(
                "helper".to_string(),
                "function".to_string(),
                line,
                line,
                true
            )],
            "{source}"
        );
        assert_eq!(
            ref_rows(&f),
            vec![("call".to_string(), "helper".to_string(), line)],
            "{source}"
        );
    }
}

#[test]
fn iife_require_shadow_ac_1_mixed_declarator_lists_stay_per_declarator() {
    let source = "(function () { const lambda = 1, mu = require('./m'); lambda(); mu(); })();\n(function () { function mu() {} mu(); })();\n";
    let f = js(source, crate::parse::TsGrammar::Javascript);
    assert_eq!(
        def_rows(&f),
        vec![
            ("lambda".to_string(), "const".to_string(), 1, 1, true),
            ("mu".to_string(), "function".to_string(), 2, 2, true),
        ]
    );
    assert_eq!(
        ref_rows(&f),
        vec![
            ("call".to_string(), "lambda".to_string(), 1),
            ("call".to_string(), "mu".to_string(), 2),
        ]
    );
}

#[test]
fn iife_require_shadow_ac_1_require_only_names_contribute_no_definition() {
    let source = "(function () { const nu = require('./n'); nu(); })();\n(function () { const xi = require('./x'); })();\n";
    let f = js(source, crate::parse::TsGrammar::Javascript);
    assert!(f.defs.is_empty(), "{:?}", def_rows(&f));
    assert!(f.refs.is_empty(), "{:?}", ref_rows(&f));
    assert!(f.imports.is_empty(), "a nested require is not an import");
}

#[test]
fn iife_require_shadow_ac_2_only_the_concrete_body_call_references_the_definition() {
    let source = "(function () { const helper = require('./h'); helper(); })();\n(function () { function helper() {} helper(); })();\n";
    for grammar in JS_AND_TS {
        let f = js(source, grammar);
        assert_eq!(
            ref_rows(&f),
            vec![("call".to_string(), "helper".to_string(), 2)]
        );
    }
}

#[test]
fn iife_require_shadow_ac_2_same_line_siblings_are_told_apart_by_body() {
    let source = "(function () { const helper = require('./h'); helper(); })(); (function () { function helper() {} helper(); })();\n";
    let f = js(source, crate::parse::TsGrammar::Javascript);
    assert_eq!(def_rows(&f).len(), 1);
    assert_eq!(
        ref_rows(&f),
        vec![("call".to_string(), "helper".to_string(), 1)]
    );
}

#[test]
fn iife_require_shadow_ac_2_constructor_dispatch_and_jsx_routes_are_withheld() {
    let source = "(function () { const Widget = require('./w'); new Widget(); dispatch(Widget); dispatch(Widget()); })();\n(function () { function Widget() {} new Widget(); dispatch(Widget); dispatch(Widget()); })();\n";
    let f = js(source, crate::parse::TsGrammar::Javascript);
    assert_eq!(
        ref_rows(&f),
        vec![
            ("call".to_string(), "Widget".to_string(), 2),
            ("dispatch".to_string(), "Widget".to_string(), 2),
            ("dispatch".to_string(), "Widget".to_string(), 2),
        ]
    );

    let source = "(function () { const Badge = require('./b'); <Badge />; })();\n(function () { function Badge() {} <Badge />; })();\n";
    let f = js(source, crate::parse::TsGrammar::Tsx);
    assert_eq!(
        def_rows(&f),
        vec![("Badge".to_string(), "function".to_string(), 2, 2, true)]
    );
    assert_eq!(
        ref_rows(&f),
        vec![("jsx-use".to_string(), "Badge".to_string(), 2)]
    );
}

#[test]
fn iife_require_shadow_ac_2_nested_wrappers_and_unrelated_names_keep_their_refs() {
    let nested = "(function () { const helper = require('./h'); (function () { helper(); })(); })();\n(function () { function helper() {} helper(); })();\n";
    let f = js(nested, crate::parse::TsGrammar::Javascript);
    assert_eq!(
        ref_rows(&f),
        vec![("call".to_string(), "helper".to_string(), 2)]
    );

    let unrelated = "(function () { const helper = require('./h'); helper(); shared(); })();\n(function () { function helper() {} function shared() {} helper(); shared(); })();\n";
    let f = js(unrelated, crate::parse::TsGrammar::Javascript);
    assert_eq!(
        ref_rows(&f),
        vec![
            ("call".to_string(), "shared".to_string(), 1),
            ("call".to_string(), "helper".to_string(), 2),
            ("call".to_string(), "shared".to_string(), 2),
        ]
    );
}

#[test]
fn iife_require_shadow_ac_2_supported_wrapper_forms_keep_the_same_isolation() {
    let wrappers = [
        "(() => { const helper = require('./h'); helper(); })();",
        "(async () => { const helper = require('./h'); helper(); })();",
        "(async function () { const helper = require('./h'); helper(); })();",
        "window.run = (function () { const helper = require('./h'); helper(); })();",
        "const run = (function () { const helper = require('./h'); helper(); })();",
    ];
    for wrapper in wrappers {
        let source =
            format!("{wrapper}\n(function () {{ function helper() {{}} helper(); }})();\n");
        let f = js(&source, crate::parse::TsGrammar::Javascript);
        assert!(
            def_rows(&f).contains(&("helper".to_string(), "function".to_string(), 2, 2, true)),
            "{wrapper}: {:?}",
            def_rows(&f)
        );
        assert_eq!(
            ref_rows(&f),
            vec![("call".to_string(), "helper".to_string(), 2)],
            "{wrapper}"
        );
    }
}

#[test]
fn iife_require_shadow_ac_2_non_ascii_source_before_a_wrapper_keeps_body_identity() {
    let source = "const pi = \"π\";\n(function () { const helper = require('./h'); helper(); })();\n(function () { function helper() {} helper(); })();\n";
    let f = js(source, crate::parse::TsGrammar::Javascript);
    assert_eq!(
        ref_rows(&f),
        vec![("call".to_string(), "helper".to_string(), 3)]
    );
    assert!(def_rows(&f).contains(&("helper".to_string(), "function".to_string(), 3, 3, true)));
}

#[test]
fn iife_require_shadow_ac_3_program_precedence_and_first_concrete_win() {
    let program_wins =
        "function helper() {}\n(function () { const helper = require('./h'); helper(); })();\n";
    let f = js(program_wins, crate::parse::TsGrammar::Javascript);
    assert_eq!(
        def_rows(&f),
        vec![("helper".to_string(), "function".to_string(), 1, 1, true)]
    );
    assert!(f.refs.is_empty(), "{:?}", ref_rows(&f));

    let duplicates = "(function () { function helper() {} helper(); })();\n(function () { function helper() {} helper(); })();\n";
    let f = js(duplicates, crate::parse::TsGrammar::Javascript);
    assert_eq!(
        def_rows(&f),
        vec![("helper".to_string(), "function".to_string(), 1, 1, true)]
    );

    let non_colliding = "(function () { const helper = require('./h'); helper(); })();\n(function () { function helper() {} helper(); function other() {} other(); })();\n";
    let f = js(non_colliding, crate::parse::TsGrammar::Javascript);
    assert_eq!(
        def_rows(&f),
        vec![
            ("helper".to_string(), "function".to_string(), 2, 2, true),
            ("other".to_string(), "function".to_string(), 2, 2, true),
        ]
    );
}
