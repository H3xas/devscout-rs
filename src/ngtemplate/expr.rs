// Expression occurrences retain receiver category and original coordinates so
// a nested null target cannot become a component root during projection.
// Unsupported grammar refuses its complete expression before any read escapes.

use super::entities;

/// One root identifier an expression reads, with the 1-based line it sits on.
/// `keyed_this` marks a `this['key']` read, which no template local hides.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Read {
    pub(super) name: String,
    pub(super) line: usize,
    pub(super) keyed_this: bool,
    pub(super) explicit_this: bool,
    pub(super) nested: bool,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) kind: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Tok {
    Ident(String),
    Number,
    /// A quoted literal: its own text when it holds no backslash, so the text
    /// is exactly what a member name is compared with.
    Str(Option<String>),
    Punct(&'static str),
}

#[derive(Debug, Clone)]
pub(super) struct Token {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) tok: Tok,
    pub(super) line: usize,
}

// Longest first, so `===` is never lexed as `==` followed by `=`.
const PUNCTS: &[&str] = &[
    "===", "!==", "**=", "&&=", "||=", "??=", "?.", "??", "==", "!=", "<=", ">=", "&&", "||", "**",
    "+=", "-=", "*=", "/=", "%=", "+", "-", "*", "/", "%", "<", ">", "!", "=", "?", ":", ".", ",",
    ";", "|", "(", ")", "[", "]", "{", "}",
];

const BINARY_OPS: &[&str] = &[
    "===", "!==", "??", "==", "!=", "<=", ">=", "&&", "||", "**", "+", "-", "*", "/", "%", "<", ">",
];

const ASSIGN_OPS: &[&str] = &[
    "=", "+=", "-=", "*=", "/=", "%=", "**=", "&&=", "||=", "??=",
];

// Names that are never a component member, whatever the component declares.
const NOT_READS: &[&str] = &["true", "false", "null", "undefined", "this", "$any"];

// A bound `this` step names a member only when its text is none of these.
// `$event` joins `NOT_READS` here because it is the event binding's own local,
// so `this.$event` and `this['$event']` bind nothing and refuse.
fn reserved_name(name: &str) -> bool {
    NOT_READS.contains(&name) || name == "$event"
}

// Every nesting level passes through `pipe` or `unary`, so this one counter
// bounds the recursion: a crafted template cannot exhaust the stack.
const MAX_DEPTH: usize = 64;

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c == b'$'
}

fn is_ident_part(c: u8) -> bool {
    is_ident_start(c) || c.is_ascii_digit()
}

// The index of the byte after the closing quote and whether the literal holds
// a backslash, or `None` when the string never closes. A newline inside the
// string moves no line: the source map already answered the line of every
// token.
fn skip_string(bytes: &[u8], open: usize) -> Option<(usize, bool)> {
    let quote = bytes[open];
    let mut escaped = false;
    let mut i = open + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                escaped = true;
                i += 1;
            }
            c if c == quote => return Some((i + 1, escaped)),
            _ => {}
        }
        i += 1;
    }
    None
}

// The index of the byte after the number that starts at `start`, or an error
// where Angular's own number scan reports one: a `_` with no digit on each
// side, or an exponent with no digit. The start is a digit, or a `.` that a
// digit follows. Every other byte ends the token, so a letter after a number
// starts a separate identifier and the parser decides whether the pair is
// accepted. A repeated `.` or exponent stays inside the one token, as Angular
// reads it.
fn scan_number(bytes: &[u8], start: usize) -> Result<usize, ()> {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'_' => {
                let after_digit = bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit());
                if !after_digit || !bytes[i - 1].is_ascii_digit() {
                    return Err(());
                }
            }
            b'e' | b'E' => {
                i += 1;
                if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
                if !bytes.get(i).is_some_and(|b| b.is_ascii_digit()) {
                    return Err(());
                }
            }
            c if c.is_ascii_digit() || c == b'.' => {}
            _ => break,
        }
        i += 1;
    }
    Ok(i)
}

/// Splits `text` into tokens, decoding its HTML character references first so
/// an encoded operator or literal delimiter reads as the character it names. A
/// character outside the subset (a backtick, a bare `&`, a non-ASCII
/// identifier), a reference the decoder refuses, or an unterminated string
/// refuses the whole text.
pub(super) fn lex(text: &str, first_line: usize) -> Result<Vec<Token>, ()> {
    let decoded = entities::decode(text, first_line)?;
    let text = decoded.text.as_str();
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        let at = decoded.lines[i];
        let token_start = decoded.origins[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if is_ident_start(c) {
            let start = i;
            while i < bytes.len() && is_ident_part(bytes[i]) {
                i += 1;
            }
            out.push(Token {
                tok: Tok::Ident(text[start..i].to_string()),
                line: at,
                start: token_start,
                end: decoded.ends[i - 1],
            });
        } else if c.is_ascii_digit()
            || (c == b'.' && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit()))
        {
            i = scan_number(bytes, i)?;
            out.push(Token {
                tok: Tok::Number,
                line: at,
                start: token_start,
                end: decoded.ends[i - 1],
            });
        } else if c == b'\'' || c == b'"' {
            let (end, escaped) = skip_string(bytes, i).ok_or(())?;
            let text = (!escaped).then(|| text[i + 1..end - 1].to_string());
            i = end;
            out.push(Token {
                tok: Tok::Str(text),
                line: at,
                start: token_start,
                end: decoded.ends[i - 1],
            });
        } else {
            let p = PUNCTS
                .iter()
                .find(|p| bytes[i..].starts_with(p.as_bytes()))
                .ok_or(())?;
            if matches!(*p, "**" | "**=") {
                return Err(());
            }
            i += p.len();
            out.push(Token {
                tok: Tok::Punct(p),
                line: at,
                start: token_start,
                end: decoded.ends[i - 1],
            });
        }
    }
    Ok(out)
}

/// The parser over one token list. `micro.rs` drives it item by item; the
/// two entry points below drive it over a whole binding.
pub(super) struct Parser<'t> {
    toks: &'t [Token],
    pos: usize,
    depth: usize,
    allow_assign: bool,
    pub(super) reads: Vec<Read>,
}

type Step = Result<(), ()>;

impl<'t> Parser<'t> {
    pub(super) fn new(toks: &'t [Token], allow_assign: bool) -> Self {
        Parser {
            toks,
            pos: 0,
            depth: 0,
            allow_assign,
            reads: Vec::new(),
        }
    }

    pub(super) fn at_end(&self) -> bool {
        self.pos >= self.toks.len()
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos).map(|t| &t.tok)
    }

    fn peek_punct(&self, p: &str) -> bool {
        matches!(self.peek(), Some(Tok::Punct(q)) if *q == p)
    }

    pub(super) fn eat_punct(&mut self, p: &str) -> bool {
        let hit = self.peek_punct(p);
        if hit {
            self.pos += 1;
        }
        hit
    }

    fn expect_punct(&mut self, p: &str) -> Step {
        if self.eat_punct(p) {
            Ok(())
        } else {
            Err(())
        }
    }

    /// The identifier at the cursor, consumed, or `None` (nothing consumed).
    pub(super) fn eat_ident(&mut self) -> Option<String> {
        match self.peek() {
            Some(Tok::Ident(name)) => {
                let name = name.clone();
                self.pos += 1;
                Some(name)
            }
            _ => None,
        }
    }

    pub(super) fn peek_ident(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(name)) if name == word)
    }

    fn line(&self) -> usize {
        self.toks.get(self.pos).map_or(0, |t| t.line)
    }

    fn enter(&mut self) -> Step {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            Err(())
        } else {
            Ok(())
        }
    }

    fn read(&mut self, name: String, line: usize, keyed_this: bool, at: usize) {
        if !NOT_READS.contains(&name.as_str()) {
            self.reads.push(Read {
                name,
                line,
                keyed_this,
                explicit_this: false,
                nested: false,
                start: self.toks[at].start,
                end: self.toks[at].end,
                kind: "PropertyRead",
            });
        }
    }

    /// One expression with its pipes: `value | name:arg:arg`. A pipe name is
    /// not a read; each argument is.
    pub(super) fn pipe(&mut self) -> Step {
        self.enter()?;
        self.assign()?;
        while self.eat_punct("|") {
            self.eat_ident().ok_or(())?;
            while self.eat_punct(":") {
                self.assign()?;
            }
        }
        self.depth -= 1;
        Ok(())
    }

    // A loop rather than right recursion, so `a = b = c ...` costs no depth.
    fn assign(&mut self) -> Step {
        loop {
            let first_read = self.reads.len();
            self.conditional()?;
            let assigns = matches!(self.peek(), Some(Tok::Punct(p)) if ASSIGN_OPS.contains(p));
            if !(self.allow_assign && assigns) {
                return Ok(());
            }
            if self.reads.len() > first_read {
                if let Some(read) = self.reads.last_mut() {
                    read.kind = "PropertyWrite";
                }
            }
            self.pos += 1;
        }
    }

    fn conditional(&mut self) -> Step {
        self.binary()?;
        if self.eat_punct("?") {
            self.pipe()?;
            self.expect_punct(":")?;
            self.pipe()?;
        }
        Ok(())
    }

    fn binary(&mut self) -> Step {
        self.unary()?;
        while matches!(self.peek(), Some(Tok::Punct(p)) if BINARY_OPS.contains(p)) {
            self.pos += 1;
            self.unary()?;
        }
        Ok(())
    }

    fn unary(&mut self) -> Step {
        self.enter()?;
        let prefix = matches!(self.peek(), Some(Tok::Punct("!" | "-" | "+")))
            || self.peek_ident("typeof")
            || self.peek_ident("void");
        if prefix {
            self.pos += 1;
            self.unary()?;
        } else {
            self.postfix()?;
        }
        self.depth -= 1;
        Ok(())
    }

    fn postfix(&mut self) -> Step {
        self.primary()?;
        loop {
            if self.eat_punct(".") {
                self.nested_read(false)?;
            } else if self.eat_punct("?.") {
                if matches!(self.peek(), Some(Tok::Ident(_))) {
                    self.nested_read(true)?;
                } else if !self.peek_punct("[") && !self.peek_punct("(") {
                    return Err(());
                }
            } else if self.eat_punct("[") {
                self.pipe()?;
                self.expect_punct("]")?;
            } else if self.eat_punct("(") {
                self.list(")")?;
            } else if !self.eat_punct("!") {
                return Ok(());
            }
        }
    }

    fn nested_read(&mut self, safe: bool) -> Step {
        let at = self.pos;
        let name = self.eat_ident().ok_or(())?;
        self.reads.push(Read {
            name,
            line: self.line_at(at),
            keyed_this: false,
            explicit_this: false,
            nested: true,
            start: self.toks[at].start,
            end: self.toks[at].end,
            kind: if safe {
                "SafePropertyRead"
            } else {
                "PropertyRead"
            },
        });
        Ok(())
    }

    // Comma-separated call arguments up to `close`, which is consumed. A call
    // argument list takes no trailing comma, so an expression after every
    // comma is required.
    fn list(&mut self, close: &str) -> Step {
        if self.eat_punct(close) {
            return Ok(());
        }
        loop {
            self.pipe()?;
            if self.eat_punct(",") {
                continue;
            }
            return self.expect_punct(close);
        }
    }

    fn primary(&mut self) -> Step {
        // `this` is the root of one bound step or it refuses the whole
        // expression. A `(` is only a root when its parentheses wrap `this`.
        if self.ident_at(self.pos, "this") || self.punct_at(self.pos, "(") {
            if let Some(end) = self.root_end() {
                self.pos = end;
                return self.this_step();
            }
        }
        let line = self.line();
        match self.peek().cloned() {
            Some(Tok::Ident(name)) => {
                self.pos += 1;
                self.read(name, line, false, self.pos - 1);
                Ok(())
            }
            Some(Tok::Number | Tok::Str(_)) => {
                self.pos += 1;
                Ok(())
            }
            Some(Tok::Punct("(")) => {
                self.pos += 1;
                self.pipe()?;
                self.expect_punct(")")
            }
            Some(Tok::Punct("[")) => {
                self.pos += 1;
                self.array()
            }
            Some(Tok::Punct("{")) => {
                self.pos += 1;
                self.object()
            }
            _ => Err(()),
        }
    }

    fn tok_at(&self, at: usize) -> Option<&Tok> {
        self.toks.get(at).map(|t| &t.tok)
    }

    fn punct_at(&self, at: usize, p: &str) -> bool {
        matches!(self.tok_at(at), Some(Tok::Punct(q)) if *q == p)
    }

    fn ident_at(&self, at: usize, word: &str) -> bool {
        matches!(self.tok_at(at), Some(Tok::Ident(name)) if name == word)
    }

    fn line_at(&self, at: usize) -> usize {
        self.toks.get(at).map_or(0, |t| t.line)
    }

    // The cursor just after a root, or `None` when these tokens are not one. A
    // root is `this` with any `!` and any parentheses around it, so `this`,
    // `this!`, `(this)`, `(this)!` and `((this!))` all lead to the same step.
    // The scan is linear and indexes no recursion, so the depth counter still
    // bounds the parser.
    fn root_end(&self) -> Option<usize> {
        let mut at = self.pos;
        let mut opens = 0;
        while self.punct_at(at, "(") {
            opens += 1;
            at += 1;
        }
        if !self.ident_at(at, "this") {
            return None;
        }
        at = self.past_bangs(at + 1);
        for _ in 0..opens {
            if !self.punct_at(at, ")") {
                return None;
            }
            at = self.past_bangs(at + 1);
        }
        Some(at)
    }

    fn past_bangs(&self, mut at: usize) -> usize {
        while self.punct_at(at, "!") {
            at += 1;
        }
        at
    }

    // The one step that binds `this`: `.name`, `?.name`, `[key]` or `?.[key]`.
    // A root with no step refuses the whole expression.
    fn this_step(&mut self) -> Step {
        if self.eat_punct("?.") {
            if self.eat_punct("[") {
                return self.keyed_step();
            }
            self.dotted_step()?;
            self.reads.last_mut().ok_or(())?.kind = "SafePropertyRead";
            return Ok(());
        }
        if self.eat_punct(".") {
            return self.dotted_step();
        }
        if self.eat_punct("[") {
            return self.keyed_step();
        }
        Err(())
    }

    fn dotted_step(&mut self) -> Step {
        let at = self.pos;
        let name = self.eat_ident().ok_or(())?;
        if reserved_name(&name) {
            return Err(());
        }
        self.read(name, self.line_at(at), false, at);
        self.reads.last_mut().ok_or(())?.explicit_this = true;
        Ok(())
    }

    // One raw string key that names a member exactly. Every other key refuses,
    // because a computed or escaped key has no text the extractor can compare.
    fn keyed_step(&mut self) -> Step {
        let at = self.pos;
        let Some(Tok::Str(Some(key))) = self.tok_at(at).cloned() else {
            return Err(());
        };
        self.pos += 1;
        self.expect_punct("]")?;
        if key.is_empty() || key.starts_with('#') || reserved_name(&key) {
            return Err(());
        }
        self.read(key, self.line_at(at), true, at);
        self.reads.last_mut().ok_or(())?.explicit_this = true;
        Ok(())
    }

    // `[a, b,]`: an array literal accepts one comma directly before `]`. A
    // comma directly after `[` or after another comma still fails, so an
    // empty slot refuses the whole expression.
    fn array(&mut self) -> Step {
        if self.eat_punct("]") {
            return Ok(());
        }
        loop {
            self.pipe()?;
            if self.eat_punct(",") {
                if self.eat_punct("]") {
                    return Ok(());
                }
                continue;
            }
            return self.expect_punct("]");
        }
    }

    // `{key: value, shorthand}`: a key is not a read, a shorthand key is. A
    // string key needs a colon, as in the Angular grammar; a number is never a
    // key, so an object written with one refuses the whole expression.
    fn object(&mut self) -> Step {
        if self.eat_punct("}") {
            return Ok(());
        }
        loop {
            let line = self.line();
            match self.peek().cloned() {
                Some(Tok::Ident(key)) => {
                    self.pos += 1;
                    if self.eat_punct(":") {
                        self.pipe()?;
                    } else {
                        // The shorthand `{this}` uses `this` as a value, so it
                        // takes the same refusal as every other value use.
                        if key == "this" {
                            return Err(());
                        }
                        self.read(key, line, false, self.pos - 1);
                    }
                }
                Some(Tok::Str(_)) => {
                    self.pos += 1;
                    self.expect_punct(":")?;
                    self.pipe()?;
                }
                Some(Tok::Number) => return Err(()),
                _ => return Err(()),
            }
            if self.eat_punct(",") {
                if self.eat_punct("}") {
                    return Ok(());
                }
                continue;
            }
            return self.expect_punct("}");
        }
    }
}

/// The reads of a property binding or an interpolation: one expression that
/// must use every token.
pub(super) fn parse_binding(text: &str, first_line: usize) -> Result<Vec<Read>, ()> {
    let toks = lex(text, first_line)?;
    let mut p = Parser::new(&toks, false);
    if !p.at_end() {
        p.pipe()?;
    }
    if p.at_end() {
        Ok(p.reads)
    } else {
        Err(())
    }
}

/// The reads of an event binding: statements split by `;`, where an
/// assignment is allowed and its target is a read too.
pub(super) fn parse_action(text: &str, first_line: usize) -> Result<Vec<Read>, ()> {
    let toks = lex(text, first_line)?;
    let mut p = Parser::new(&toks, true);
    while !p.at_end() {
        if p.eat_punct(";") {
            continue;
        }
        p.pipe()?;
        if !p.at_end() && !p.eat_punct(";") {
            return Err(());
        }
    }
    Ok(p.reads)
}
