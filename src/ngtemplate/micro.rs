// Structural directive microsyntax (`*ngFor="let item of items; index as i"`).
// The value is a list of items split by `;` or `,`:
//
//   let x          a local bound to the context's implicit value
//   let x = key    a local bound to a named context value (not a read)
//   expr as v      the first item only: an expression, optionally exported
//   key as v       a context value exported as a local (not a read)
//   key: expr      a directive input; the colon is optional
//   key / key:     a valueless input at end or before `let` / `as`
//
// The parser answers the locals the directive declares and the reads of its
// expressions; the caller decides what those locals hide.

use super::entities::Context;
use super::expr::{lex, Parser, Read, Tok, Token};
use super::syntax::Span;

#[derive(Debug, PartialEq)]
pub(super) struct Local {
    pub(super) name: String,
    pub(super) span: Span,
    pub(super) from_directive: bool,
}

/// What one structural directive's value declares and reads.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Micro {
    pub(super) locals: Vec<Local>,
    pub(super) reads: Vec<Read>,
}

/// Parses a structural directive's value, or refuses it whole.
pub(super) fn parse_micro(text: &str, first_line: usize, context: Context) -> Result<Micro, ()> {
    let toks = lex(text, first_line, context)?;
    let mut p = Parser::new(&toks, false);
    let mut locals = Vec::new();
    let mut first = true;
    loop {
        while p.eat_punct(";") || p.eat_punct(",") {}
        if p.at_end() {
            break;
        }
        let start = toks[p.position()].start;
        let before = locals.len();
        if p.peek_ident("let") {
            p.eat_ident();
            local(&mut p, &mut locals, start, false)?;
            if p.eat_punct("=") {
                p.eat_ident().ok_or(())?;
            }
        } else if first {
            p.pipe()?;
            export_as(&mut p, &mut locals, start, true)?;
        } else {
            p.eat_ident().ok_or(())?;
            p.eat_punct(":");
            if !p.at_end() && !p.peek_ident("let") && !p.peek_ident("as") {
                p.pipe()?;
            }
            export_as(&mut p, &mut locals, start, false)?;
        }
        for local in &mut locals[before..] {
            local.span.end = declaration_end(&toks[p.position()..], text.len());
        }
        first = false;
    }
    Ok(Micro {
        locals,
        reads: p.reads,
    })
}

// An optional `as v` after an item, whose local is recorded. Answers whether
// one was there.
fn export_as(
    p: &mut Parser,
    locals: &mut Vec<Local>,
    start: usize,
    from_directive: bool,
) -> Result<bool, ()> {
    if !p.peek_ident("as") {
        return Ok(false);
    }
    p.eat_ident();
    local(p, locals, start, from_directive)?;
    Ok(true)
}

fn local(
    p: &mut Parser,
    locals: &mut Vec<Local>,
    start: usize,
    from_directive: bool,
) -> Result<(), ()> {
    locals.push(Local {
        name: p.eat_ident().ok_or(())?,
        span: Span { start, end: start },
        from_directive,
    });
    Ok(())
}

// Angular includes the separator and following whitespace in a variable's
// declaration span, so the next item fixes its end even when names repeat.
fn declaration_end(tokens: &[Token], end: usize) -> usize {
    tokens
        .iter()
        .find(|token| !matches!(token.tok, Tok::Punct(";" | ",")))
        .map_or(end, |token| token.start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ngtemplate::{scan_template, GapReason};

    #[test]
    fn angular_valueless_key_ac_1_boundaries_preserve_values_and_exports() {
        for (text, reads, locals) in [
            ("cond; extra", vec!["cond"], vec![]),
            ("cond; extra:", vec!["cond"], vec![]),
            ("cond; extra as value", vec!["cond"], vec!["value"]),
            ("cond; extra: as value", vec!["cond"], vec!["value"]),
            ("extra", vec!["extra"], vec![]),
            ("cond; extra: source", vec!["cond", "source"], vec![]),
            (
                "cond; extra source as value",
                vec!["cond", "source"],
                vec!["value"],
            ),
            ("cond as value", vec!["cond"], vec!["value"]),
            ("cond, extra: \n", vec!["cond"], vec![]),
        ] {
            let micro = parse_micro(text, 7, Context::AttributeExpression).expect(text);
            assert_eq!(
                micro
                    .locals
                    .iter()
                    .map(|local| local.name.as_str())
                    .collect::<Vec<_>>(),
                locals,
                "{text}"
            );
            assert_eq!(
                micro
                    .reads
                    .iter()
                    .map(|r| r.name.as_str())
                    .collect::<Vec<_>>(),
                reads,
                "{text}"
            );
            assert!(
                micro.reads.iter().all(|r| r.line == 7 && !r.keyed_this),
                "{text}"
            );
        }
        let micro = parse_micro("cond; extra:\n source", 7, Context::AttributeExpression).unwrap();
        assert_eq!(
            micro
                .reads
                .iter()
                .map(|r| (r.name.as_str(), r.line))
                .collect::<Vec<_>>(),
            [("cond", 7), ("source", 8)]
        );
    }

    #[test]
    fn angular_valueless_key_ac_3_a_following_let_declares_locals_without_reads() {
        for key in ["trackBy", "trackBy:"] {
            let value = format!("let a of xs; {key} let i = index");
            let micro = parse_micro(&value, 1, Context::AttributeExpression).unwrap();
            assert_eq!(
                micro
                    .locals
                    .iter()
                    .map(|local| local.name.as_str())
                    .collect::<Vec<_>>(),
                ["a", "i"]
            );
            assert_eq!(
                micro
                    .reads
                    .iter()
                    .map(|r| r.name.as_str())
                    .collect::<Vec<_>>(),
                ["xs"]
            );
            let text =
                format!("<p *ngFor=\"{value}\">{{{{a}}}}{{{{i}}}}</p>\n<p>{{{{a}}}}{{{{i}}}}</p>");
            let scan = scan_template(&text, 9);
            assert_eq!(scan.gaps, []);
            assert_eq!(
                scan.reads
                    .iter()
                    .map(|r| (r.name.as_str(), r.line))
                    .collect::<Vec<_>>(),
                [("xs", 9), ("a", 10), ("i", 10)]
            );
        }
        for key in ["extra", "extra:"] {
            let text =
                format!("<p *ngIf=\"cond; {key} as value\">{{{{value}}}}</p>\n{{{{value}}}}");
            let scan = scan_template(&text, 9);
            assert_eq!(scan.gaps, []);
            assert_eq!(
                scan.reads
                    .iter()
                    .map(|r| (r.name.as_str(), r.line))
                    .collect::<Vec<_>>(),
                [("cond", 9), ("value", 10)]
            );
        }
    }

    #[test]
    fn angular_valueless_key_ac_4_malformed_items_discard_preceding_reads() {
        for value in [
            "cond; extra as",
            "cond; extra: as",
            "cond; extra let",
            "cond; extra: let",
            "cond; extra let i =",
            "cond; extra: source +",
            "cond; extra;",
            "cond; extra,",
            "cond; extra:;",
            "cond; extra:,",
        ] {
            assert_eq!(
                parse_micro(value, 5, Context::AttributeExpression),
                Err(()),
                "{value}"
            );
            let text = format!("<p *ngIf=\"{value}\"></p>\n{{{{source}}}}");
            let scan = scan_template(&text, 5);
            assert_eq!(
                scan.gaps
                    .iter()
                    .map(|g| (g.line, g.reason))
                    .collect::<Vec<_>>(),
                [(5, GapReason::UnparsedExpression)],
                "{value}"
            );
            assert_eq!(
                scan.reads
                    .iter()
                    .map(|r| (r.name.as_str(), r.line))
                    .collect::<Vec<_>>(),
                [("source", 6)],
                "{value}"
            );
        }
    }
}
