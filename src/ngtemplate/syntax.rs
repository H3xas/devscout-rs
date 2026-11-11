use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct Span {
    pub(super) start: usize,
    pub(super) end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Entity {
    pub(super) kind: &'static str,
    pub(super) name: String,
    pub(super) span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Expression {
    pub(super) text: String,
    pub(super) start: usize,
    pub(super) line: usize,
}

impl Expression {
    pub(super) fn at(text: &str, start: usize, first_line: usize) -> Self {
        Self {
            text: text.to_string(),
            start,
            line: first_line,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Block {
    pub(super) kind: String,
    pub(super) declarations: Vec<Entity>,
    pub(super) outer: Vec<Expression>,
    pub(super) inner: Vec<Expression>,
}

pub(super) fn identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    let start = |b: u8| b.is_ascii_alphabetic() || matches!(b, b'_' | b'$');
    bytes.next().is_some_and(start) && bytes.all(|b| start(b) || b.is_ascii_digit())
}
