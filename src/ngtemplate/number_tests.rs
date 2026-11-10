use super::expr::{lex, Tok};
use super::*;

fn names(text: &str) -> Vec<String> {
    scan_template(text, 1)
        .reads
        .into_iter()
        .map(|r| r.name)
        .collect()
}

fn gaps(text: &str) -> Vec<(usize, GapReason)> {
    scan_template(text, 1)
        .gaps
        .into_iter()
        .map(|g| (g.line, g.reason))
        .collect()
}

fn one_gap(text: &str) {
    assert_eq!(gaps(text), [(1, GapReason::UnparsedExpression)], "{text}");
    assert_eq!(names(text), Vec::<String>::new(), "{text}");
}

const READ_FORMS: &[&str] = &["1.2.3", "1e5e3", "5.", ".5", "1_000", "1e-3", "1E+3"];

const REFUSED_FORMS: &[&str] = &["1__0", "1_", "1_.5", "1._5", "1e", "1e+", "1ex"];

const NUMBER_THEN_IDENT: &[&str] = &["123title", "0xFF", "10n", "1.foo"];

#[test]
fn angular_valueless_key_ac_2_numbers_leave_a_valueless_structural_key() {
    for form in NUMBER_THEN_IDENT {
        let structural = format!("<p *ngIf=\"{form}\"></p>");
        assert_eq!(names(&structural), Vec::<String>::new(), "{form}");
        assert_eq!(gaps(&structural), [], "{form}");
        one_gap(&format!("<a [title]=\"{form}\"></a>"));
        one_gap(&format!("<a (click)=\"count = {form}\"></a>"));
    }
    assert_eq!(names("<p *ngIf=\"1title cond\"></p>"), ["cond"]);
    assert_eq!(gaps("<p *ngIf=\"1title cond\"></p>"), []);
}

#[test]
fn angular_numeric_tokens_ac_1_each_form_reads_the_other_operand() {
    for form in READ_FORMS {
        let binding = format!("<a [title]=\"{form} + count\"></a>");
        assert_eq!(names(&binding), ["count"], "{form}");
        assert_eq!(gaps(&binding), [], "{form}");
        let action = format!("<a (click)=\"go({form} + count)\"></a>");
        assert_eq!(names(&action), ["go", "count"], "{form}");
        assert_eq!(gaps(&action), [], "{form}");
        let structural = format!("<p *ngIf=\"{form} + count\"></p>");
        assert_eq!(names(&structural), ["count"], "{form}");
        assert_eq!(gaps(&structural), [], "{form}");
    }
}

#[test]
fn angular_numeric_tokens_ac_1_a_repeated_separator_stays_one_token() {
    for form in READ_FORMS {
        let toks = lex(form, 1, super::entities::Context::AttributeExpression).expect(form);
        assert_eq!(toks.len(), 1, "{form}");
        assert_eq!(toks[0].tok, Tok::Number, "{form}");
    }
    assert_eq!(
        lex("1.2.3", 1, super::entities::Context::AttributeExpression).unwrap()[0].tok,
        Tok::Number
    );
    assert_eq!(
        lex("1e5e3", 1, super::entities::Context::AttributeExpression).unwrap()[0].tok,
        Tok::Number
    );
}

#[test]
fn angular_numeric_tokens_ac_2_each_bad_separator_and_exponent_refuses() {
    for form in REFUSED_FORMS {
        one_gap(&format!("<a [title]=\"count + {form}\"></a>"));
        one_gap(&format!("<a (click)=\"go(count + {form})\"></a>"));
        one_gap(&format!("<p *ngIf=\"count + {form}\"></p>"));
    }
}

#[test]
fn angular_numeric_tokens_ac_2_a_refused_expression_keeps_no_partial_read() {
    let text = "<a [title]=\"count + 1_\"></a>\n<a [title]=\"count\"></a>";
    assert_eq!(gaps(text), [(1, GapReason::UnparsedExpression)]);
    assert_eq!(
        scan_template(text, 1)
            .reads
            .into_iter()
            .map(|r| (r.name, r.line))
            .collect::<Vec<_>>(),
        [("count".to_string(), 2)]
    );
}

#[test]
fn angular_numeric_tokens_ac_3_a_number_before_an_identifier_refuses() {
    for form in NUMBER_THEN_IDENT {
        one_gap(&format!("<a [title]=\"{form}\"></a>"));
        one_gap(&format!("<a (click)=\"count = {form}\"></a>"));
    }
}

#[test]
fn angular_numeric_tokens_ac_4_a_directive_key_after_a_number_keeps_its_value() {
    assert_eq!(names("<p *ngIf=\"1title cond\"></p>"), ["cond"]);
    assert_eq!(gaps("<p *ngIf=\"1title cond\"></p>"), []);
}

#[test]
fn angular_numeric_tokens_ac_5_a_number_key_refuses_and_other_keys_read() {
    one_gap("{{ {1: count} }}");
    for key in ["'k'", "\"k\""] {
        let text = format!("{{{{ {{{key}: count}} }}}}");
        assert_eq!(names(&text), ["count"], "{text}");
        assert_eq!(gaps(&text), [], "{text}");
    }
    assert_eq!(names("{{ {k: count} }}"), ["count"]);
    assert_eq!(gaps("{{ {k: count} }}"), []);
}

#[test]
fn angular_numeric_tokens_ac_5_numbers_and_strings_stay_operands() {
    for text in [
        "{{ count + 1 }}",
        "{{ count + 'a' }}",
        "{{ [1, 'a', count] }}",
    ] {
        assert_eq!(names(text), ["count"], "{text}");
        assert_eq!(gaps(text), [], "{text}");
    }
    let toks =
        lex("1 'a'", 1, super::entities::Context::AttributeExpression).expect("number and string");
    assert_eq!(toks.len(), 2);
    assert_eq!(toks[0].tok, Tok::Number);
    assert_eq!(toks[1].tok, Tok::Str(Some("a".to_string())));
}
