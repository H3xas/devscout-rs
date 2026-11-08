use crate::extract::ts_string_value::string_value;
use crate::parse::{parse_ts_js, utf16_bytes, utf16_units, TsGrammar};

// The first `string` or `template_string` node of a parsed source.
fn first_literal<'a>(node: tree_sitter::Node<'a>) -> Option<tree_sitter::Node<'a>> {
    if matches!(node.kind(), "string" | "template_string") {
        return Some(node);
    }
    let mut cursor = node.walk();
    let children: Vec<tree_sitter::Node<'a>> = node.named_children(&mut cursor).collect();
    children.into_iter().find_map(first_literal)
}

fn source_value(source: &str) -> Option<String> {
    let units = utf16_units(source);
    let tree = parse_ts_js(&units, TsGrammar::Typescript).expect("source parses");
    let src = utf16_bytes(&units);
    let node = first_literal(tree.root_node()).expect("a literal node");
    string_value(node, &src)
}

fn literal_value(literal: &str) -> Option<String> {
    source_value(&format!("const x = {literal};"))
}

#[test]
fn escaped_string_values_ac_1_named_escapes_decode_in_a_string() {
    for (literal, expected) in [
        (r#""a\nb""#, "a\nb"),
        (r#""a\tb""#, "a\tb"),
        (r#""a\rb""#, "a\rb"),
        (r#""a\bb""#, "a\u{8}b"),
        (r#""a\fb""#, "a\u{c}b"),
        (r#""a\vb""#, "a\u{b}b"),
        ("'a\\'b'", "a'b"),
        (r#""a\"b""#, "a\"b"),
        (r#""a\\b""#, "a\\b"),
    ] {
        assert_eq!(
            literal_value(literal).as_deref(),
            Some(expected),
            "{literal}"
        );
    }
}

#[test]
fn escaped_string_values_ac_1_hex_and_unicode_escapes_decode() {
    for (literal, expected) in [
        (r#""\x2f""#, "/"),
        (r#"".""#, "."),
        (r#""\u{2f}""#, "/"),
        (r#""\u{00002f}""#, "/"),
        (r#""\u{1F600}""#, "\u{1F600}"),
        (r#""😀""#, "\u{1F600}"),
    ] {
        assert_eq!(
            literal_value(literal).as_deref(),
            Some(expected),
            "{literal}"
        );
    }
}

#[test]
fn escaped_string_values_ac_1_line_continuations_contribute_nothing() {
    for (source, expected) in [
        ("\"a\\\nb\"", "ab"),
        ("\"a\\\rb\"", "ab"),
        ("\"a\\\r\nb\"", "ab"),
        ("\"a\\\u{2028}b\"", "ab"),
        ("\"a\\\u{2029}b\"", "ab"),
    ] {
        assert_eq!(
            source_value(source).as_deref(),
            Some(expected),
            "{source:?}"
        );
    }
}

#[test]
fn escaped_string_values_ac_1_identity_nul_and_octal_escapes_decode() {
    for (literal, expected) in [
        (r#""\q""#, "q"),
        (r#""\0""#, "\u{0}"),
        (r#""\101""#, "A"),
        (r#""\377""#, "\u{ff}"),
        (r#""\12""#, "\n"),
        (r#""\1""#, "\u{1}"),
        (r#""\4""#, "\u{4}"),
        (r#""\41""#, "!"),
        (r#""\8""#, "8"),
        (r#""\9""#, "9"),
        (r#""\08""#, "\u{0}8"),
        (r#""\09""#, "\u{0}9"),
    ] {
        assert_eq!(
            literal_value(literal).as_deref(),
            Some(expected),
            "{literal}"
        );
    }
}

#[test]
fn escaped_string_values_ac_1_a_string_without_escape_keeps_its_value() {
    for (literal, expected) in [(r#""plain""#, "plain"), (r#""a-b""#, "a-b"), (r#""""#, "")] {
        assert_eq!(
            literal_value(literal).as_deref(),
            Some(expected),
            "{literal}"
        );
    }
}

#[test]
fn escaped_string_values_ac_1_a_template_decodes_by_the_same_rule() {
    for (literal, expected) in [
        ("`./a\\101`", "./aA"),
        ("`./b\\8`", "./b8"),
        ("`./c\\0`", "./c\u{0}"),
        ("`./m\\\\n`", "./m\\n"),
        ("`a\\\nb`", "ab"),
    ] {
        assert_eq!(
            literal_value(literal).as_deref(),
            Some(expected),
            "{literal:?}"
        );
    }
}

#[test]
fn escaped_string_values_ac_1_a_template_turns_a_raw_carriage_return_into_lf() {
    for (source, expected) in [
        ("const x = `a\r\nb`;", "a\nb"),
        ("const x = `a\rb`;", "a\nb"),
        ("const x = `a\nb`;", "a\nb"),
    ] {
        assert_eq!(
            source_value(source).as_deref(),
            Some(expected),
            "{source:?}"
        );
    }
}

#[test]
fn escaped_string_values_ac_2_refused_escape_classes_have_no_value() {
    for literal in [
        r#""\x4""#,
        r#""\x4z""#,
        r#""\u12""#,
        r#""\u{110000}""#,
        r#""\uD800""#,
        r#""\u{DFFF}""#,
    ] {
        assert_eq!(literal_value(literal), None, "{literal}");
    }
}

#[test]
fn escaped_string_values_ac_2_a_damaged_string_node_has_no_value() {
    assert_eq!(source_value("const x = \"a\nb\";"), None);
}
