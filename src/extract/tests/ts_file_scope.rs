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
        vec![
            ("helper".to_string(), "function".to_string(), 1, 1, true),
            ("helper".to_string(), "function".to_string(), 2, 2, true)
        ]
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

fn source_point(source: &str, offset: usize) -> Point {
    let prefix = &source[..offset];
    Point(
        prefix.bytes().filter(|&b| b == b'\n').count(),
        prefix.rsplit('\n').next().unwrap().encode_utf16().count() * 2,
    )
}

fn assert_nested_binding(
    source: &str,
    grammar: crate::parse::TsGrammar,
    kind: &str,
    sites: &[usize],
    retained: usize,
) {
    let f = fragment(source, grammar);
    assert_eq!(
        f.defs.len(),
        source.matches("function Widget() {}").count(),
        "{source}: {:?}",
        f.defs
    );
    let d = &f.defs[0];
    assert_eq!(d.name, "Widget", "{source}");
    assert_eq!(d.kind, "function", "{source}");
    assert!(d.local, "{source}");
    assert_eq!(d.start_at, Some(source_point(source, retained)), "{source}");
    assert_eq!(
        d.end_at,
        Some(source_point(
            source,
            retained + "function Widget() {}".len()
        )),
        "{source}"
    );
    assert_eq!(
        f.refs
            .iter()
            .map(|r| (
                r.kind.as_str(),
                r.name.as_str(),
                r.line,
                r.at,
                r.member.as_deref()
            ))
            .collect::<Vec<_>>(),
        sites
            .iter()
            .map(|&offset| (
                kind,
                "Widget",
                source_point(source, offset).line(),
                Some(source_point(source, offset)),
                None
            ))
            .collect::<Vec<_>>(),
        "{source}"
    );
}

fn nested_binding_matrix(route: &str, kind: &str, grammar: crate::parse::TsGrammar) {
    for (bindings, admitted) in [
        (
            [
                "const Widget = require('./w');",
                "function Widget() {}",
                "const Widget = require('./w');",
            ],
            vec![1],
        ),
        (
            [
                "function Widget() {}",
                "const Widget = require('./w');",
                "function Widget() {}",
            ],
            vec![0, 2],
        ),
        (
            ["const Widget = require('./w');", "", "function Widget() {}"],
            vec![2],
        ),
        (
            ["function Widget() {}", "", "const Widget = require('./w');"],
            vec![0, 1],
        ),
    ] {
        let mut source = String::new();
        let mut sites = Vec::new();
        for binding in bindings {
            source.push_str("(function () {\n");
            source.push_str(binding);
            source.push('\n');
            sites.push(source.len() + route.find("Widget").unwrap());
            source.push_str(route);
            source.push('\n');
        }
        source.push_str("})();\n})();\n})();\n");
        let retained = source.find("function Widget() {}").unwrap();
        let sites: Vec<usize> = admitted.iter().map(|&level| sites[level]).collect();
        assert_nested_binding(&source, grammar, kind, &sites, retained);
    }
}

#[test]
fn nested_iife_binding_ac_1_nearest_declaring_body_and_retained_identity() {
    for grammar in JS_AND_TS {
        nested_binding_matrix("Widget();", "call", grammar);
    }
}

#[test]
fn nested_iife_binding_ac_2_calls_constructors_and_dispatch_share_binding() {
    for grammar in JS_AND_TS {
        for (route, kind) in [
            ("Widget();", "call"),
            ("new Widget();", "call"),
            ("dispatch(Widget);", "dispatch"),
            ("dispatch(Widget());", "dispatch"),
        ] {
            nested_binding_matrix(route, kind, grammar);
        }
    }
}

#[test]
fn nested_iife_binding_ac_2_jsx_opening_and_self_closing_share_binding() {
    for route in ["<Widget />;", "<Widget></Widget>;"] {
        nested_binding_matrix(route, "jsx-use", crate::parse::TsGrammar::Tsx);
    }
}

fn nested_collision_matrix(route: &str, kind: &str, grammar: crate::parse::TsGrammar) {
    let sibling = format!("(function () {{ function Widget() {{}} {route} }})();");
    let nest = format!("(function () {{ const Widget = require('./w'); (function () {{ (function () {{ function Widget() {{}} {route} }})(); }})(); }})();");
    for separator in ["\n", " "] {
        for nest_first in [false, true] {
            let source = if nest_first {
                format!("{nest}{separator}{sibling}")
            } else {
                format!("{sibling}{separator}{nest}")
            };
            let retained = source.find("function Widget() {}").unwrap();
            let site = retained + "function Widget() {} ".len() + route.find("Widget").unwrap();
            let sites: Vec<usize> = source
                .match_indices(route)
                .map(|(at, _)| at + route.find("Widget").unwrap())
                .collect();
            assert!(sites.contains(&site));
            assert_nested_binding(&source, grammar, kind, &sites, retained);
        }
        for program_first in [false, true] {
            let program = format!("function Widget() {{}} {route}");
            let source = if program_first {
                format!("{program}{separator}{nest}")
            } else {
                format!("{nest}{separator}{program}")
            };
            let retained = if program_first {
                0
            } else {
                nest.len() + separator.len()
            };
            let site = retained + "function Widget() {} ".len() + route.find("Widget").unwrap();
            let sites: Vec<usize> = source
                .match_indices(route)
                .map(|(at, _)| at + route.find("Widget").unwrap())
                .collect();
            assert!(sites.contains(&site));
            assert_nested_binding(&source, grammar, kind, &sites, retained);
        }
    }
}

#[test]
fn nested_iife_binding_ac_3_sibling_order_and_program_precedence_all_routes() {
    for grammar in JS_AND_TS {
        for (route, kind) in [
            ("Widget();", "call"),
            ("new Widget();", "call"),
            ("dispatch(Widget);", "dispatch"),
            ("dispatch(Widget());", "dispatch"),
        ] {
            nested_collision_matrix(route, kind, grammar);
        }
    }
    for route in ["<Widget />;", "<Widget></Widget>;"] {
        nested_collision_matrix(route, "jsx-use", crate::parse::TsGrammar::Tsx);
    }
}

#[test]
fn nested_iife_binding_ac_1_concrete_declaration_forms_restore_their_own_refs() {
    let declarations = [
        ("function Widget() {}", "function"),
        ("function* Widget() {}", "function"),
        ("class Widget {}", "class"),
        ("const Widget = 1;", "const"),
        ("let Widget = 1;", "const"),
        ("var Widget = 1;", "const"),
        ("const { Widget } = {};", "const"),
        ("const [Widget] = [];", "const"),
    ];
    let typescript_declarations = [
        ("function Widget(): void {}", "function"),
        ("abstract class Widget {}", "class"),
        ("interface Widget {}", "interface"),
        ("type Widget = string;", "type"),
        ("enum Widget {}", "enum"),
    ];
    for grammar in JS_AND_TS {
        let extra = if matches!(grammar, crate::parse::TsGrammar::Typescript) {
            typescript_declarations.as_slice()
        } else {
            &[]
        };
        for &(declaration, kind) in declarations.iter().chain(extra) {
            let source = format!("const unicode = '🦀'; (function () {{ const Widget = require('./w'); (() => {{ {declaration} Widget(); }})(); }})();");
            let f = fragment(&source, grammar);
            let d = f.defs.iter().find(|d| d.name == "Widget").unwrap();
            assert_eq!(d.kind, kind, "{source}");
            let start = source.find(declaration).unwrap();
            let start = if kind == "const" {
                start + declaration.find(' ').unwrap() + 1
            } else {
                start
            };
            assert_eq!(d.start_at, Some(source_point(&source, start)), "{source}");
            if matches!(kind, "interface" | "type") {
                assert!(f.refs.is_empty(), "{source}");
                continue;
            }
            assert_eq!(
                ref_rows(&f),
                vec![("call".into(), "Widget".into(), 1)],
                "{source}"
            );
            assert_eq!(
                f.refs[0].at,
                Some(source_point(&source, source.rfind("Widget();").unwrap())),
                "{source}"
            );
        }
    }
}

#[test]
fn nested_iife_binding_ac_1_repeated_var_does_not_erase_literal_require() {
    for grammar in JS_AND_TS {
        let source = "(function () { var Widget = 1; var Widget = require('./w'); Widget(); })();";
        let f = fragment(source, grammar);
        assert_eq!(f.defs.len(), 1);
        assert!(f.refs.is_empty(), "{:?}", f.refs);
    }
}

#[test]
fn nested_iife_binding_ac_3_import_and_export_precedence_stays_intact() {
    for grammar in JS_AND_TS {
        for program in [
            "import { Widget } from './w';",
            "const Widget = require('./w');",
            "export function Widget() {}",
        ] {
            let source = format!("{program}\nWidget();\n(function () {{ const Widget = require('./w'); (() => {{ function Widget() {{}} Widget(); }})(); }})();");
            let f = fragment(&source, grammar);
            assert_eq!(
                ref_rows(&f),
                vec![
                    ("call".into(), "Widget".into(), 2),
                    ("call".into(), "Widget".into(), 3)
                ],
                "{source}"
            );
            assert!(
                f.defs.iter().any(|d| d.local && d.name == "Widget"),
                "{source}"
            );
        }
    }
}
