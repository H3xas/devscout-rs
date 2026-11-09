use super::entities::{Context, Cursor, Policy};
use super::expr::{lex, Tok};
use super::lexer::read_string;
use super::{scan_template, GapReason};

fn literals(source: &str, context: Context) -> Vec<(Option<String>, usize)> {
    lex(source, 10, context)
        .unwrap()
        .into_iter()
        .filter_map(|t| match t.tok {
            Tok::Str(s) => Some((s, t.line)),
            _ => None,
        })
        .collect()
}

#[test]
fn angular_literal_entities_ac_2_quotes_escapes_and_single_pass() {
    for context in [Context::AttributeExpression, Context::Interpolation] {
        for (source, expected) in [
            ("&quot;a&amp;b&quot; + c", "a&b"),
            ("&apos;a&b' + c", "a&b"),
            ("'a&amp;b&apos; + c", "a&b"),
            ("\"a&amp;b&quot; + c", "a&b"),
            ("'&amp;lt;'", "&lt;"),
            ("'text &nbsp; text'", "text \u{a0} text"),
            ("'&amp'", "&amp"),
            ("'&page='", "&page="),
            ("'Tom&Jerry'", "Tom&Jerry"),
            ("'&NotEqualTilde;🐢&Afr;'", "≂̸🐢𝔄"),
        ] {
            assert_eq!(
                literals(source, context),
                [(Some(expected.to_string()), 10)],
                "{source}"
            );
        }
        for (source, expected) in [
            (r"it\'s&co' + c", r"it\'s&co"),
            (r"a&#92;&apos;b' + c", r"a\'b"),
            (r"a&#92;&#92;' + c", r"a\\"),
        ] {
            let mut cursor = Cursor::new(source, 10);
            assert_eq!(
                read_string(&mut cursor, '\'', context),
                Ok((expected.to_string(), true))
            );
            assert_eq!(cursor.next(Policy::Unquoted).unwrap().unwrap().value, ' ');
            assert_eq!(literals(&format!("'{source}"), context), [(None, 10)]);
        }
        for source in ["'abc", "'abc\\", "'abc&#92;'", "&quot;abc"] {
            assert!(lex(source, 10, context).is_err(), "{source}");
        }
        assert_eq!(
            literals("'a'&quot;b&quot;", context),
            [(Some("a".into()), 10), (Some("b".into()), 10)]
        );
    }
}

#[test]
fn angular_literal_entities_ac_2_context_spans_and_physical_lines() {
    use Context::{AttributeExpression as A, Interpolation as I};
    assert_eq!(literals("'a&&amp;b'", A), [(Some("a&&b".into()), 10)]);
    assert_eq!(literals("'a&&amp;b'", I), [(Some("a&&amp;b".into()), 10)]);
    assert_eq!(literals("'&ngsp;'", A), [(Some("\u{e500}".into()), 10)]);
    assert_eq!(literals("'&ngsp;'", I), [(Some(" ".into()), 10)]);
    assert_eq!(
        literals("'&unknown&amp;'", I),
        [(Some("&unknown&amp;".into()), 10)]
    );
    assert_eq!(
        literals("'&unknown&amp;'", A),
        [(Some("&unknown&".into()), 10)]
    );
    for context in [A, I] {
        let toks = lex("'ż&#10;🐢'\n +\n tail", 10, context).unwrap();
        assert_eq!(toks[0].line, 10);
        assert_eq!(toks[2].line, 12);
        assert_eq!(toks[0].tok, Tok::Str(Some("ż\n🐢".into())));
    }
    assert_eq!(
        literals("this['a&b'] + this?.['a&amp;b']", I),
        [(Some("a&b".into()), 10), (Some("a&amp;b".into()), 10)]
    );
    for source in ["&quot;a&b&quot; + c", "'a&b&apos; + c"] {
        assert!(lex(source, 10, I).is_err());
        assert_eq!(literals(source, A), [(Some("a&b".into()), 10)]);
    }
    let many = format!("'{}' + tail", "&".repeat(100_000));
    assert_eq!(literals(&many, I)[0].0.as_ref().unwrap().len(), 100_000);
    assert_eq!(
        literals("'&unknown\n&amp;'\n'next'", I),
        [
            (Some("&unknown\n&amp;".into()), 10),
            (Some("next".into()), 12)
        ]
    );
}

#[test]
fn angular_literal_entities_ac_3_refusal_isolation_and_raw_boundaries() {
    let scan = scan_template(
        "<p [x]=\"first + '&nosuchentity;'\"></p>\n{{ later + 'a&b' }}",
        4,
    );
    assert_eq!(
        scan.reads
            .iter()
            .map(|r| (r.name.as_str(), r.line))
            .collect::<Vec<_>>(),
        [("later", 5)]
    );
    assert_eq!(scan.gaps.len(), 1);
    assert_eq!(scan.gaps[0].reason, GapReason::UnparsedExpression);
    for template in [
        "<p [x]=\"&quot;a&b&quot; + c\"></p>",
        "<p [x]=\"'&lt;tag&gt;' + c\"></p>",
        "{{ '&#123;&#123;' + c }}",
    ] {
        let scan = scan_template(template, 1);
        assert!(scan.gaps.is_empty(), "{template}");
        assert_eq!(scan.reads[0].name, "c");
    }
}

#[test]
fn angular_literal_entities_ac_4_exact_keys_and_locals() {
    let scan = scan_template("<div *ngIf=\"shown as value\">{{ this['a&b'] }}{{ this?.[\n'a&amp;b'] + this['value'] + value }}</div>", 5);
    assert!(scan.gaps.is_empty());
    assert_eq!(
        scan.reads
            .iter()
            .map(|r| (r.name.as_str(), r.line))
            .collect::<Vec<_>>(),
        [("shown", 5), ("a&b", 5), ("a&b", 6), ("value", 6)]
    );
    for key in [
        "computed",
        "'a' + 'b'",
        "''",
        "'this'",
        r"'a\&b'",
        r"'a&#92;b'",
    ] {
        let scan = scan_template(&format!("{{{{ first + this[{key}] }}}}"), 1);
        assert!(scan.reads.is_empty(), "{key}");
        assert_eq!(scan.gaps.len(), 1, "{key}");
    }
}
