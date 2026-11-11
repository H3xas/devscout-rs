use super::super::*;

mod call_surrogates;
mod children;
mod coordinates;
mod insertion;
mod languages;
mod snapshot;
use snapshot::C;

#[test]
fn extractor_comment_extras_ac_3_parenthesized_argument() {
    let source = "class C { void M() { this.Use((/* , */ 1)); } }";
    let facts = extract(source);
    let call = facts
        .refs
        .iter()
        .find(|r| r.member.as_deref() == Some("Use"))
        .unwrap();
    assert_eq!(call.arg_count, Some(1));
    assert_eq!(
        call.arg_types.as_ref().unwrap()[0].as_ref().unwrap().c(),
        serde_json::json!({"Known":"int"})
    );
}

#[test]
fn extractor_comment_extras_ac_10_typescript_heritage() {
    for grammar in [
        crate::parse::TsGrammar::Typescript,
        crate::parse::TsGrammar::Tsx,
    ] {
        for (source, expected) in [
            ("export class C extends A, B<T> {}", "class C : A, B<T>"),
            ("export class C extends A<T> {}", "class C : A<T>"),
            (
                "export class C extends Map<string,number> implements I<A,B> {}",
                "class C : Map<string, number>, I<A, B>",
            ),
            (
                "export interface K extends Base<string,number> {}",
                "interface K : Base<string, number>",
            ),
            (
                "export class C extends Base<Map<string,number>> {}",
                "class C : Base<Map<string, number>>",
            ),
        ] {
            assert_eq!(
                extract_ts_purpose(source, grammar).as_deref(),
                Some(expected),
                "{source}"
            );
            let local = format!(
                "{}; exports.C = {};",
                source.trim_start_matches("export "),
                if source.contains("interface K") {
                    "K"
                } else {
                    "C"
                }
            );
            if !source.contains("interface K") {
                assert_eq!(
                    extract_ts_purpose(&local, grammar).as_deref(),
                    Some(expected),
                    "{local}"
                );
            }
            let suffix = if grammar == crate::parse::TsGrammar::Tsx {
                "tsx"
            } else {
                "ts"
            };
            let mut coverage = std::collections::BTreeMap::new();
            insertion::compare(source, suffix, "heritage exact values", &mut coverage);
            if !source.contains("interface K") {
                insertion::compare(&local, suffix, "local heritage exact values", &mut coverage);
            }
        }
    }
}

#[test]
fn extractor_comment_extras_ac_10_csharp_spacing() {
    for source in [
        "class C:IA,IB {}",
        "class C : IA, IB {}",
        "class C : IA,/* , */IB {}",
        "class C : IA,\nIB {}",
        "class C : IA,// c\nIB {}",
    ] {
        assert_eq!(
            extract(source).purpose.as_deref(),
            Some("class C : IA, IB"),
            "{source}"
        );
    }
}

#[test]
fn extractor_comment_extras_ac_10_nested_text_and_protected_tokens() {
    for (suffix, source, kind, prefix, expected) in [
        (
            "cs",
            "class C { void M() { f(g() as T); } }",
            "invocation_expression",
            "f",
            "f(g() as T)",
        ),
        (
            "cs",
            "class C { void M() { f(g() is T); } }",
            "invocation_expression",
            "f",
            "f(g() is T)",
        ),
        (
            "rs",
            "fn main() { f(g() as T); }",
            "call_expression",
            "f",
            "f(g() as T)",
        ),
        ("ts", "f(g() as T);", "call_expression", "f", "f(g() as T)"),
        (
            "cs",
            "class C { void M() { f(g() is (A or B) and C); } }",
            "invocation_expression",
            "f",
            "f(g() is (A or B) and C)",
        ),
        (
            "cs",
            "class C { void M() { f(a?.b); } }",
            "invocation_expression",
            "f",
            "f(a?.b)",
        ),
        ("ts", "f(a?b:c);", "call_expression", "f", "f(a ? b : c)"),
        ("ts", "f(a===b);", "call_expression", "f", "f(a === b)"),
        ("ts", "f(a**b);", "call_expression", "f", "f(a ** b)"),
        (
            "cs",
            "class C { void M() { f(-a); } }",
            "invocation_expression",
            "f",
            "f(-a)",
        ),
        (
            "rs",
            "fn main() { f(a<<b); }",
            "call_expression",
            "f",
            "f(a << b)",
        ),
        (
            "cs",
            "class C { void M() { f(a*=b); } }",
            "invocation_expression",
            "f",
            "f(a *= b)",
        ),
        (
            "cs",
            "class C : Outer<Inner<A,B>,C> {}",
            "generic_name",
            "Outer",
            "Outer<Inner<A, B>, C>",
        ),
        (
            "ts",
            "type T = Outer<Inner<A,B>,C>;",
            "generic_type",
            "Outer",
            "Outer<Inner<A, B>, C>",
        ),
        (
            "rs",
            "type T = Outer<Inner<A,B>,C>;",
            "generic_type",
            "Outer",
            "Outer<Inner<A, B>, C>",
        ),
        (
            "cs",
            r#"class C { void M() { f("a  b /* , */"); } }"#,
            "invocation_expression",
            "f",
            r#"f("a  b /* , */")"#,
        ),
        (
            "ts",
            "f(`a  b ${x}`);",
            "call_expression",
            "f",
            "f(`a  b ${x}`)",
        ),
        (
            "rs",
            r##"fn main() { f(r#"a  b /* , */"#); }"##,
            "call_expression",
            "f",
            r##"f(r#"a  b /* , */"#)"##,
        ),
    ] {
        let tree = insertion::parsed(source, suffix);
        assert!(!tree.root_node().has_error(), "{source}");
        let bytes = crate::parse::utf16_bytes(&crate::parse::utf16_units(source));
        let mut pending = vec![tree.root_node()];
        let mut found = false;
        while let Some(node) = pending.pop() {
            if node.kind() == kind && crate::parse::node_text(node, &bytes).starts_with(prefix) {
                assert_eq!(semantic_text::canonical_display(node, &bytes), expected);
                found = true;
                break;
            }
            let mut cursor = node.walk();
            pending.extend(node.children(&mut cursor));
        }
        assert!(found, "{suffix}: {source}");
    }
}
