// Structural directive microsyntax (`*ngFor="let item of items; index as i"`).
// The value is a list of items split by `;` or `,`:
//
//   let x          a local bound to the context's implicit value
//   let x = key    a local bound to a named context value (not a read)
//   expr as v      the first item only: an expression, optionally exported
//   key as v       a context value exported as a local (not a read)
//   key: expr      a directive input; the colon is optional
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
            if !export_as(&mut p, &mut locals, start, false)? {
                p.eat_punct(":");
                p.pipe()?;
                export_as(&mut p, &mut locals, start, false)?;
            }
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
