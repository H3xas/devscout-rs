use super::scope::{analyze, Analysis};
use super::syntax::Span;

pub(super) struct Inline {
    pub(super) text: String,
    offsets: Vec<usize>,
    start: usize,
    lines: Vec<usize>,
}

impl Inline {
    pub(super) fn new(raw: &str, start: usize, first_line: usize) -> Option<Self> {
        let mut text = String::new();
        let mut offsets = Vec::new();
        let mut chars = raw.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let (value, from) = if c == '\\' {
                let (_, escaped) = chars.next()?;
                let value = match escaped {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    '\\' | '\'' | '"' | '`' | '$' | '/' => escaped,
                    _ => return None,
                };
                (value, at)
            } else if c == '\r' {
                if chars.peek().is_some_and(|(_, next)| *next == '\n') {
                    chars.next();
                }
                ('\n', at)
            } else {
                (c, at)
            };
            for byte in 0..value.len_utf8() {
                offsets.push(from + byte);
            }
            text.push(value);
        }
        offsets.push(raw.len());
        let mut lines = vec![first_line];
        let mut previous = 0;
        let mut physical = first_line;
        for (at, _) in text.match_indices('\n') {
            let end = offsets[at + 1];
            physical += raw[previous..end].bytes().filter(|b| *b == b'\n').count();
            lines.push(physical);
            previous = end;
        }
        Some(Self {
            text,
            offsets,
            start,
            lines,
        })
    }

    pub(super) fn offset(&self, cooked: usize) -> usize {
        self.start + self.offsets[cooked]
    }

    pub(super) fn span(&self, span: &mut Span) {
        span.start = self.offset(span.start);
        span.end = self.offset(span.end);
    }

    pub(super) fn line(&self, line: usize) -> usize {
        self.lines[line.saturating_sub(1).min(self.lines.len() - 1)]
    }

    pub(super) fn analyze(&self) -> Analysis {
        let mut analysis = analyze(&self.text, 1);
        analysis.remap(self);
        analysis
    }
}
