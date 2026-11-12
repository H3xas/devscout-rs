// Raw markup boundaries are settled before decoding. The lexer alone owns
// quote/escape state and chooses the policy for each pulled character.
// Quoted Angular 18.2.14 attributes and interpolations have different named
// reference rules; unquoted expressions retain the restricted vocabulary.
// Emitted references are never re-read, and only raw newlines move a line.

use super::entity_names;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Context {
    AttributeExpression,
    Interpolation,
}

#[derive(Clone, Copy)]
pub(super) enum Policy {
    Unquoted,
    Quoted(Context),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct LocatedChar {
    pub(super) start: usize,
    pub(super) value: char,
    pub(super) line: usize,
}

#[derive(Clone)]
pub(super) struct Cursor<'a> {
    source: &'a str,
    pos: usize,
    line: usize,
    semicolons: Rc<Vec<usize>>,
    semi: usize,
    pending: &'static str,
    pending_line: usize,
    pending_start: usize,
    opaque_end: usize,
}

impl<'a> Cursor<'a> {
    pub(super) fn new(source: &'a str, first_line: usize) -> Self {
        Self {
            source,
            pos: 0,
            line: first_line,
            semicolons: Rc::new(source.match_indices(';').map(|(i, _)| i).collect()),
            semi: 0,
            pending: "",
            pending_line: first_line,
            pending_start: 0,
            opaque_end: 0,
        }
    }

    pub(super) fn at(&self, pos: usize, line: usize) -> Self {
        let mut cursor = self.clone();
        cursor.pos = pos;
        cursor.line = line;
        cursor.semi = self.semicolons.partition_point(|offset| *offset < pos);
        cursor.pending = "";
        cursor.opaque_end = 0;
        cursor
    }

    pub(super) fn position(&self) -> usize {
        self.pos
    }

    fn advance(&mut self, bytes: usize) {
        self.line += self.source[self.pos..self.pos + bytes]
            .bytes()
            .filter(|b| *b == b'\n')
            .count();
        self.pos += bytes;
        while self
            .semicolons
            .get(self.semi)
            .is_some_and(|i| *i < self.pos)
        {
            self.semi += 1;
        }
    }

    fn raw(&mut self) -> Option<LocatedChar> {
        let value = self.source[self.pos..].chars().next()?;
        let line = self.line;
        let start = self.pos;
        self.advance(value.len_utf8());
        Some(LocatedChar { value, line, start })
    }

    fn emit(&mut self, text: &'static str, bytes: usize) -> LocatedChar {
        self.pending = text;
        self.pending_line = self.line;
        self.pending_start = self.pos;
        self.advance(bytes);
        self.pop_pending().unwrap()
    }

    fn pop_pending(&mut self) -> Option<LocatedChar> {
        let value = self.pending.chars().next()?;
        self.pending = &self.pending[value.len_utf8()..];
        Some(LocatedChar {
            value,
            line: self.pending_line,
            start: self.pending_start,
        })
    }

    pub(super) fn next(&mut self, policy: Policy) -> Result<Option<LocatedChar>, ()> {
        if let Some(c) = self.pop_pending() {
            return Ok(Some(c));
        }
        if self.pos < self.opaque_end || !self.source[self.pos..].starts_with('&') {
            return Ok(self.raw());
        }
        match policy {
            Policy::Unquoted => self.unquoted(),
            Policy::Quoted(Context::AttributeExpression) => self.attribute(),
            Policy::Quoted(Context::Interpolation) => self.interpolation(),
        }
    }

    fn numeric(&mut self, end: usize) -> Result<LocatedChar, ()> {
        let body = &self.source[self.pos + 2..end];
        let (radix, digits) = body
            .strip_prefix('x')
            .or_else(|| body.strip_prefix('X'))
            .map_or((10, body), |digits| (16, digits));
        if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
            return Err(());
        }
        let value = u32::from_str_radix(digits, radix).map_err(|_| ())?;
        let value = char::from_u32(value).filter(|_| value != 0).ok_or(())?;
        let line = self.line;
        let start = self.pos;
        self.advance(end + 1 - self.pos);
        Ok(LocatedChar { value, line, start })
    }

    fn legacy_reference(&mut self) -> Result<Option<LocatedChar>, ()> {
        for (name, value) in [
            ("&amp;", "&"),
            ("&lt;", "<"),
            ("&gt;", ">"),
            ("&quot;", "\""),
            ("&apos;", "'"),
        ] {
            if self.source[self.pos..].starts_with(name) {
                return Ok(Some(self.emit(value, name.len())));
            }
        }
        if self.source[self.pos..].starts_with("&#") {
            let end = *self.semicolons.get(self.semi).ok_or(())?;
            return self.numeric(end).map(Some);
        }
        Ok(None)
    }

    fn unquoted(&mut self) -> Result<Option<LocatedChar>, ()> {
        if let Some(c) = self.legacy_reference()? {
            return Ok(Some(c));
        }
        let rest = &self.source[self.pos..];
        if rest.starts_with("&&") {
            let first = self.raw();
            let mut look = self.clone();
            if !matches!(look.legacy_reference(), Ok(Some(_))) {
                self.opaque_end = self.pos + 1;
            }
            return Ok(first);
        }
        if rest
            .as_bytes()
            .get(1)
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'#')
        {
            return Err(());
        }
        Ok(self.raw())
    }

    fn attribute(&mut self) -> Result<Option<LocatedChar>, ()> {
        let rest = &self.source[self.pos..];
        if rest.starts_with("&#") {
            let end = *self.semicolons.get(self.semi).ok_or(())?;
            return self.numeric(end).map(Some);
        }
        let length = rest[1..]
            .bytes()
            .take_while(u8::is_ascii_alphabetic)
            .count();
        if length > 0 && rest.as_bytes().get(length + 1) == Some(&b';') {
            let value = entity_names::lookup(&rest[1..length + 1]).ok_or(())?;
            return Ok(Some(self.emit(value, length + 2)));
        }
        Ok(self.raw())
    }

    fn interpolation(&mut self) -> Result<Option<LocatedChar>, ()> {
        let Some(&end) = self.semicolons.get(self.semi) else {
            return Ok(self.raw());
        };
        if end == self.pos + 1 {
            return Ok(self.raw());
        }
        let name = &self.source[self.pos + 1..end];
        if name.starts_with('#') {
            return self.numeric(end).map(Some);
        }
        if let Some(value) = entity_names::lookup(name) {
            let value = if name == "ngsp" { " " } else { value };
            return Ok(Some(self.emit(value, end + 1 - self.pos)));
        }
        // Replacement spans are opaque even when they hold another ampersand.
        self.opaque_end = end + 1;
        Ok(self.raw())
    }
}
