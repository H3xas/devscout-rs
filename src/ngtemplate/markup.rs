// The markup half of the template scan: one pass over the text that turns it
// into element, interpolation and gap events with 1-based lines. It reads the
// subset an Angular template needs -- tags, attributes, text, comments, and
// the raw-text and void elements -- and nothing that a template cannot hold.
// It never backtracks, so a crafted template costs one linear pass.

use super::syntax::{identifier, Block, Entity, Expression, Span};
use super::{blocks, GapReason};

/// One attribute as written: its name, and its value with the line the value
/// starts on. A bare attribute (`disabled`) has no value.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Attr {
    pub(super) name: String,
    pub(super) span: Span,
    pub(super) value_start: usize,
    pub(super) line: usize,
    pub(super) value: Option<(String, usize)>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Event {
    /// A start tag. `closes` is true for a self-closing or void element,
    /// which has no children and no end tag.
    Open {
        tag: String,
        attrs: Vec<Attr>,
        closes: bool,
        start: usize,
        end: usize,
    },
    Close {
        tag: String,
        end: usize,
    },
    /// A `{{ }}` in text, with the line its expression starts on.
    Interp {
        expr: String,
        line: usize,
        start: usize,
    },
    Refused(Expression),
    Block(Block),
    EndBlock,
    Boundary,
    Let {
        declaration: Entity,
        initializer: Expression,
    },
    Invalid {
        line: usize,
        reason: &'static str,
    },
    Gap {
        line: usize,
        reason: GapReason,
    },
}

const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

// Their content is not markup: a `{{` inside a script is JavaScript.
const RAW_TEXT_ELEMENTS: &[&str] = &["script", "style"];

fn is_name_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b':' | b'.')
}

fn newlines(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&c| c == b'\n').count()
}

// The index of `needle` at or after `from`, or the end of the text.
fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle))
        .map(|p| from + p)
}

struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    i: usize,
    line: usize,
    events: Vec<Event>,
}

/// The template's events in source order. An attribute value that never
/// closes ends the scan with one gap, because the rest of the text is inside
/// that value.
pub(super) fn events(text: &str, first_line: usize) -> Vec<Event> {
    let mut s = Scanner {
        text,
        bytes: text.as_bytes(),
        i: 0,
        line: first_line,
        events: Vec::new(),
    };
    s.run();
    s.events
}

impl Scanner<'_> {
    fn run(&mut self) {
        while self.i < self.bytes.len() {
            if self.encoded_brace() {
                self.invalid("encoded-text-brace");
                return;
            } else if self.bytes[self.i..].starts_with(b"{{") {
                if !self.interpolation() {
                    return;
                }
            } else if self.bytes[self.i] == b'<' && self.starts_markup() {
                if !self.markup() {
                    return;
                }
            } else if self.bytes[self.i] == b'@'
                && (self.i == 0 || !is_name_char(self.bytes[self.i - 1]))
            {
                if !self.block() {
                    return;
                }
            } else if self.bytes[self.i] == b'}' {
                self.events.push(Event::EndBlock);
                self.i += 1;
            } else if self.bytes[self.i] == b'{' {
                self.invalid("unmodeled-text-boundary");
                return;
            } else {
                if !self.bytes[self.i].is_ascii_whitespace() {
                    self.events.push(Event::Boundary);
                }
                self.advance_to(self.i + 1);
            }
        }
    }

    fn invalid(&mut self, reason: &'static str) {
        self.events.push(Event::Invalid {
            line: self.line,
            reason,
        });
    }

    fn encoded_brace(&self) -> bool {
        let rest = &self.bytes[self.i..];
        if rest.first() != Some(&b'&') {
            return false;
        }
        let length = rest.iter().take(40).position(|b| *b == b';');
        let Some(length) = length else {
            return false;
        };
        let text = &self.text[self.i..self.i + length + 1];
        matches!(text, "&lbrace;" | "&lcub;" | "&rbrace;" | "&rcub;")
            || super::entities::Cursor::new(text, self.line)
                .next(super::entities::Policy::Unquoted)
                .is_ok_and(|decoded| decoded.is_some_and(|c| matches!(c.value, '{' | '}')))
    }

    fn interpolation(&mut self) -> bool {
        let Some(claim) = super::interpolation::claim(self.text, self.i, self.line, None) else {
            self.invalid("unclosed-or-ambiguous-interpolation");
            return false;
        };
        if claim.refused {
            self.events.push(Event::Refused(claim.expression));
        } else {
            let expr = claim.expression;
            if expr.text.starts_with('{')
                || expr.text.as_bytes().windows(2).any(|w| {
                    w[0] == b'<' && (w[1].is_ascii_alphabetic() || matches!(w[1], b'/' | b'!'))
                })
            {
                self.invalid("unclosed-or-ambiguous-interpolation");
                return false;
            }
            self.events.push(Event::Interp {
                expr: expr.text,
                line: expr.line,
                start: expr.start,
            });
        }
        self.advance_to(claim.end);
        true
    }

    fn block(&mut self) -> bool {
        let start = self.i;
        self.i += 1;
        let word_start = self.i;
        while self.peek(0).is_ascii_alphabetic() {
            self.i += 1;
        }
        let mut kind = self.text[word_start..self.i].to_string();
        if ![
            "if",
            "else",
            "for",
            "empty",
            "switch",
            "case",
            "default",
            "defer",
            "placeholder",
            "loading",
            "error",
            "let",
        ]
        .contains(&kind.as_str())
        {
            self.skip_space();
            if matches!(self.peek(0), b'(' | b'{') {
                self.invalid("unmodeled-block");
                return false;
            }
            return true;
        }
        self.skip_space();
        if kind == "let" {
            return self.let_declaration(start);
        }
        if kind == "else" && self.bytes[self.i..].starts_with(b"if") {
            self.i += 2;
            kind = "else if".to_string();
            self.skip_space();
        }
        let mut header = Expression::at("", self.i, self.line);
        if self.peek(0) == b'(' {
            let from = self.i + 1;
            let Some(end) = blocks::delimiter(self.text, from, b')') else {
                self.invalid("invalid-block-header");
                return false;
            };
            header = Expression::at(&self.text[from..end], from, self.line);
            self.advance_to(end + 1);
            self.skip_space();
        }
        if self.peek(0) != b'{' {
            self.invalid("invalid-block-header");
            return false;
        }
        self.i += 1;
        match blocks::parse(&kind, header, self.i) {
            Ok(block) => self.events.push(Event::Block(block)),
            Err(()) => {
                self.invalid("invalid-block-header");
                return false;
            }
        }
        true
    }

    fn let_declaration(&mut self, start: usize) -> bool {
        let name_start = self.i;
        while self.peek(0).is_ascii_alphanumeric() || matches!(self.peek(0), b'_' | b'$') {
            self.i += 1;
        }
        let name = self.text[name_start..self.i].to_string();
        self.skip_space();
        if !identifier(&name) || self.peek(0) != b'=' {
            self.invalid("invalid-let-declaration");
            return false;
        }
        self.i += 1;
        let from = self.i;
        let line = self.line;
        let Some(end) = blocks::delimiter(self.text, from, b';') else {
            self.invalid("invalid-let-declaration");
            return false;
        };
        let text = &self.text[from..end];
        if text.trim().is_empty() {
            self.invalid("invalid-let-declaration");
            return false;
        }
        self.events.push(Event::Let {
            declaration: Entity {
                kind: "LetDeclaration",
                name,
                span: Span {
                    start,
                    end: from + text.trim_end().len(),
                },
            },
            initializer: Expression::at(text, from, line),
        });
        self.advance_to(end + 1);
        true
    }

    fn peek(&self, ahead: usize) -> u8 {
        self.bytes.get(self.i + ahead).copied().unwrap_or(0)
    }

    // A `<` that opens a tag, an end tag, a comment or a declaration. Any
    // other `<` is text.
    fn starts_markup(&self) -> bool {
        let next = self.peek(1);
        next.is_ascii_alphabetic()
            || matches!(next, b'!' | b'?')
            || (next == b'/' && self.peek(2).is_ascii_alphabetic())
    }

    // Moves the cursor to `to`, counting the newlines it passes.
    fn advance_to(&mut self, to: usize) {
        let to = to.min(self.bytes.len());
        self.line += newlines(&self.bytes[self.i..to]);
        self.i = to;
    }

    // One markup construct at the cursor. Answers false when the scan has to
    // stop.
    fn markup(&mut self) -> bool {
        if self.bytes[self.i..].starts_with(b"<!--") {
            let Some(end) = find(self.bytes, self.i + 4, b"-->") else {
                self.invalid("unterminated-comment");
                return false;
            };
            self.advance_to(end + 3);
            return true;
        }
        if matches!(self.peek(1), b'!' | b'?') {
            let Some(end) = find(self.bytes, self.i, b">") else {
                self.invalid("unterminated-markup-declaration");
                return false;
            };
            self.advance_to(end + 1);
            return true;
        }
        if self.peek(1) == b'/' {
            self.i += 2;
            let tag = self.name();
            let Some(end) = find(self.bytes, self.i, b">") else {
                self.invalid("unterminated-end-tag");
                return false;
            };
            if !self.text[self.i..end].trim().is_empty() {
                self.invalid("invalid-end-tag");
                return false;
            }
            self.advance_to(end + 1);
            self.events.push(Event::Close { tag, end: self.i });
            return true;
        }
        self.start_tag()
    }

    fn name(&mut self) -> String {
        let start = self.i;
        while self.i < self.bytes.len() && is_name_char(self.bytes[self.i]) {
            self.i += 1;
        }
        self.text[start..self.i].to_string()
    }

    fn skip_space(&mut self) {
        while self.i < self.bytes.len() && self.bytes[self.i].is_ascii_whitespace() {
            if self.bytes[self.i] == b'\n' {
                self.line += 1;
            }
            self.i += 1;
        }
    }

    fn start_tag(&mut self) -> bool {
        let start = self.i;
        self.i += 1;
        let tag = self.name();
        let lower = tag.to_ascii_lowercase();
        let mut attrs = Vec::new();
        let mut closes = VOID_ELEMENTS.contains(&lower.as_str());
        loop {
            self.skip_space();
            match (self.peek(0), self.peek(1)) {
                (0, _) => {
                    self.invalid("unterminated-start-tag");
                    return false;
                }
                (b'>', _) => {
                    self.i += 1;
                    break;
                }
                (b'/', b'>') => {
                    self.i += 2;
                    closes = true;
                    break;
                }
                (b'/', _) => {
                    self.invalid("invalid-tag-close");
                    return false;
                }
                _ => match self.attr() {
                    Some(a) => attrs.push(a),
                    None => return false,
                },
            }
        }
        self.events.push(Event::Open {
            tag,
            attrs,
            closes,
            start,
            end: self.i,
        });
        if !closes && RAW_TEXT_ELEMENTS.contains(&lower.as_str()) {
            let close = format!("</{lower}");
            let end = find(self.bytes, self.i, close.as_bytes()).unwrap_or(self.bytes.len());
            self.advance_to(end);
        }
        true
    }

    // One attribute at the cursor, or `None` after recording the gap for a
    // quoted value that never closes.
    fn attr(&mut self) -> Option<Attr> {
        let line = self.line;
        let start = self.i;
        while self.i < self.bytes.len() {
            let c = self.bytes[self.i];
            if c.is_ascii_whitespace()
                || c == b'='
                || c == b'>'
                || (c == b'/' && self.peek(1) == b'>')
            {
                break;
            }
            self.i += 1;
        }
        if self.i == start {
            self.invalid("invalid-attribute-name");
            return None;
        }
        let name = self.text[start..self.i].to_string();
        let name_end = self.i;
        self.skip_space();
        if self.peek(0) != b'=' {
            return Some(Attr {
                name,
                span: Span {
                    start,
                    end: name_end,
                },
                value_start: self.i,
                line,
                value: None,
            });
        }
        self.i += 1;
        self.skip_space();
        let value_line = self.line;
        let quote = self.peek(0);
        let value_start = self.i + usize::from(matches!(quote, b'"' | b'\''));
        let value = if quote == b'"' || quote == b'\'' {
            let Some(end) = find(self.bytes, self.i + 1, &[quote]) else {
                self.events.push(Event::Gap {
                    line: value_line,
                    reason: GapReason::UnparsedExpression,
                });
                return None;
            };
            let value = self.text[self.i + 1..end].to_string();
            self.advance_to(end + 1);
            value
        } else {
            let start = self.i;
            while self.i < self.bytes.len()
                && !self.bytes[self.i].is_ascii_whitespace()
                && self.bytes[self.i] != b'>'
                && !(self.bytes[self.i] == b'/' && self.peek(1) == b'>')
            {
                self.i += 1;
            }
            self.text[start..self.i].to_string()
        };
        Some(Attr {
            name,
            span: Span { start, end: self.i },
            value_start,
            line,
            value: Some((value, value_line)),
        })
    }
}

pub(super) fn interpolations(text: &str, first_line: usize) -> Vec<Result<Expression, Expression>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let cursor = super::entities::Cursor::new(text, first_line);
    let mut i = 0;
    let mut line = first_line;
    while let Some(open) = find(bytes, i, b"{{") {
        line += newlines(&bytes[i..open]);
        let Some(claim) = super::interpolation::claim(text, open, line, Some(&cursor)) else {
            out.push(Err(Expression::at(&text[open..], open, line)));
            break;
        };
        if !claim.refused && bytes.get(open + 2) == Some(&b'{') {
            out.push(Err(Expression::at(&text[open..], open, line)));
            break;
        }
        line += newlines(&bytes[open..claim.end]);
        i = claim.end;
        out.push(if claim.refused {
            Err(claim.expression)
        } else {
            Ok(claim.expression)
        });
    }
    out
}
