//! Bounded property expansion and the supported condition grammar.

use super::{parent, Evaluator, Inputs, Result};

impl<I: Inputs> Evaluator<'_, I> {
    pub(super) fn expand(&mut self, text: &str, file: &str, depth: usize) -> Result<String> {
        if depth > 64 || text.len() > 65536 || text.contains("@(") || text.contains('%') {
            return Err(());
        }
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find("$(") {
            out.push_str(&rest[..at]);
            let end = expansion_end(&rest[at + 2..])? + at + 2;
            let expression = &rest[at + 2..end];
            let value = if expression.starts_with('[') {
                self.function(expression, file, depth + 1)?
            } else if expression.eq_ignore_ascii_case("MSBuildThisFileDirectory") {
                format!(
                    "{}/",
                    self.inputs
                        .root()
                        .join(parent(file))
                        .to_string_lossy()
                        .trim_end_matches(std::path::is_separator)
                )
            } else if expression.eq_ignore_ascii_case("MSBuildThisFileFullPath") {
                self.inputs.root().join(file).to_string_lossy().into_owned()
            } else {
                if !expression.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    return Err(());
                }
                self.properties.get(expression).ok_or(())?
            };
            out.push_str(&value);
            if out.len() > 65536 {
                return Err(());
            }
            rest = &rest[end + 1..];
        }
        out.push_str(rest);
        if out.len() > 65536 || out.contains("$(") || out.contains("@(") {
            return Err(());
        }
        Ok(out)
    }

    pub(super) fn guards(&mut self, conditions: &[String], file: &str) -> Option<bool> {
        let mut result = Some(true);
        for condition in conditions {
            let value = self.condition(condition, file).ok();
            result = match (result, value) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            };
        }
        result
    }

    fn condition(&mut self, text: &str, file: &str) -> Result<bool> {
        let expanded = self.expand(text, file, 0)?;
        let tokens = tokenize(&expanded)?;
        let mut parser = Parser {
            tokens: &tokens,
            at: 0,
            depth: 0,
            exists: |value: &str| self.exists(value),
        };
        let value = parser.or()?;
        if parser.at != tokens.len() {
            return Err(());
        }
        Ok(value)
    }
}

fn expansion_end(text: &str) -> Result<usize> {
    let mut depth = 0;
    let mut quoted = false;
    for (at, c) in text.char_indices() {
        if c == '\'' {
            quoted = !quoted;
            continue;
        }
        if quoted {
            continue;
        }
        match c {
            '(' => {
                depth += 1;
                if depth > 64 {
                    return Err(());
                }
            }
            ')' if depth == 0 => return Ok(at),
            ')' => depth -= 1,
            _ => {}
        }
    }
    Err(())
}

#[derive(Debug, PartialEq)]
enum Token {
    Value(String),
    Left,
    Right,
    Not,
    Equal,
    Unequal,
    And,
    Or,
    Exists,
}

fn tokenize(mut text: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    while !text.trim_start().is_empty() {
        text = text.trim_start();
        let (token, length) = token(text)?;
        tokens.push(token);
        text = &text[length..];
    }
    Ok(tokens)
}

fn token(text: &str) -> Result<(Token, usize)> {
    for (prefix, token) in [
        ("!=", Token::Unequal),
        ("==", Token::Equal),
        ("!", Token::Not),
        ("(", Token::Left),
        (")", Token::Right),
    ] {
        if text.starts_with(prefix) {
            return Ok((token, prefix.len()));
        }
    }
    let first = text.chars().next().ok_or(())?;
    if first == '\'' {
        let end = text[1..].find(first).ok_or(())? + 1;
        return Ok((Token::Value(text[1..end].into()), end + 1));
    }
    let end = text
        .find(|c: char| !c.is_alphanumeric() && c != '_')
        .unwrap_or(text.len());
    if end == 0 {
        return Err(());
    }
    let value = &text[..end];
    let token = match value.to_ascii_lowercase().as_str() {
        "and" => Token::And,
        "or" => Token::Or,
        "exists" => Token::Exists,
        _ => Token::Value(value.into()),
    };
    Ok((token, end))
}

struct Parser<'a, F> {
    tokens: &'a [Token],
    at: usize,
    depth: usize,
    exists: F,
}

impl<F: FnMut(&str) -> Result<bool>> Parser<'_, F> {
    fn take(&mut self, token: &Token) -> bool {
        if self.tokens.get(self.at) == Some(token) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn or(&mut self) -> Result<bool> {
        let mut value = self.and()?;
        while self.take(&Token::Or) {
            let right = self.and()?;
            value |= right;
        }
        Ok(value)
    }
    fn and(&mut self) -> Result<bool> {
        let mut value = self.atom()?;
        while self.take(&Token::And) {
            let right = self.atom()?;
            value &= right;
        }
        Ok(value)
    }
    fn atom(&mut self) -> Result<bool> {
        self.depth += 1;
        if self.depth > 64 {
            return Err(());
        }
        let value = self.inner();
        self.depth -= 1;
        value
    }
    fn inner(&mut self) -> Result<bool> {
        if self.take(&Token::Not) {
            return Ok(!self.atom()?);
        }
        if self.take(&Token::Left) {
            let value = self.or()?;
            if !self.take(&Token::Right) {
                return Err(());
            }
            return Ok(value);
        }
        if self.take(&Token::Exists) {
            if !self.take(&Token::Left) {
                return Err(());
            }
            let value = self.value()?;
            if !self.take(&Token::Right) {
                return Err(());
            }
            return (self.exists)(&value);
        }
        let left = self.value()?;
        if self.take(&Token::Equal) {
            return Ok(equal(&left, &self.value()?));
        }
        if self.take(&Token::Unequal) {
            return Ok(!equal(&left, &self.value()?));
        }
        match left.to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(()),
        }
    }
    fn value(&mut self) -> Result<String> {
        let Some(Token::Value(value)) = self.tokens.get(self.at) else {
            return Err(());
        };
        self.at += 1;
        Ok(value.clone())
    }
}

pub(super) fn equal(left: &str, right: &str) -> bool {
    let mut left = left.chars();
    let mut right = right.chars();
    loop {
        match (left.next(), right.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if a == b => {}
            (Some(a), Some(b)) => {
                if a.is_ascii() != b.is_ascii() {
                    return false;
                }
                let mut a = a.to_uppercase();
                let mut b = b.to_uppercase();
                if a.next() != b.next() || a.next().is_some() || b.next().is_some() {
                    return false;
                }
            }
            _ => return false,
        }
    }
}
