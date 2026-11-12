use super::syntax::{identifier, Block, Entity, Expression, Span};

const CONTEXT: &[&str] = &["$index", "$first", "$last", "$even", "$odd", "$count"];

fn keyword<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    text.strip_prefix(word)
        .filter(|tail| tail.starts_with(char::is_whitespace))
        .map(str::trim_start)
}

pub(super) fn delimiter(text: &str, start: usize, close: u8) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut stack = Vec::new();
    let mut quote = 0;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == b'\\' {
                i += 1;
            } else if b == quote {
                quote = 0;
            }
        } else if matches!(b, b'\'' | b'"') {
            quote = b;
        } else if b == close && stack.is_empty() {
            return Some(i);
        } else if matches!(b, b'(' | b'[' | b'{') {
            stack.push(b);
        } else if matches!(b, b')' | b']' | b'}') {
            let expected = match b {
                b')' => b'(',
                b']' => b'[',
                _ => b'{',
            };
            if stack.pop() != Some(expected) {
                return None;
            }
        }
        i += 1;
    }
    None
}

pub(super) fn pieces(text: &str, separator: u8) -> Result<Vec<(usize, &str)>, ()> {
    let bytes = text.as_bytes();
    let mut stack = Vec::new();
    let mut quote = 0;
    let mut i = 0;
    let mut start = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == b'\\' {
                i += 1;
            } else if b == quote {
                quote = 0;
            }
        } else if matches!(b, b'\'' | b'"') {
            quote = b;
        } else if matches!(b, b'(' | b'[' | b'{') {
            stack.push(b);
            if stack.len() > 128 {
                return Err(());
            }
        } else if matches!(b, b')' | b']' | b'}') {
            let expected = match b {
                b')' => b'(',
                b']' => b'[',
                _ => b'{',
            };
            if stack.pop() != Some(expected) {
                return Err(());
            }
        } else if b == separator && stack.is_empty() {
            out.push((start, &text[start..i]));
            start = i + 1;
        }
        i += 1;
    }
    if quote != 0 || !stack.is_empty() {
        return Err(());
    }
    out.push((start, &text[start..]));
    Ok(out)
}

fn expression(text: &str, offset: usize, header: &Expression) -> Expression {
    Expression::at(
        text,
        header.start + offset,
        header.line
            + header.text[..offset]
                .bytes()
                .filter(|b| *b == b'\n')
                .count(),
    )
}

fn variable(name: &str, start: usize, end: usize) -> Entity {
    Entity {
        kind: "Variable",
        name: name.to_string(),
        span: Span { start, end },
    }
}

pub(super) fn parse(kind: &str, header: Expression, body: usize) -> Result<Block, ()> {
    let mut block = Block {
        kind: kind.to_string(),
        declarations: Vec::new(),
        outer: Vec::new(),
        inner: Vec::new(),
    };
    let parts = pieces(&header.text, b';')?;
    match kind {
        "for" => loop_header(&mut block, &header, &parts, body)?,
        "if" | "else if" => {
            if parts[0].1.trim().is_empty() || parts.len() > 2 {
                return Err(());
            }
            block.outer.push(expression(parts[0].1, 0, &header));
            if parts.len() == 2 {
                if kind != "if" {
                    return Err(());
                }
                let (offset, text) = parts[1];
                let trimmed = text.trim_start();
                let tail = keyword(trimmed, "as").ok_or(())?;
                let name = tail.trim();
                if !identifier(name) {
                    return Err(());
                }
                let at = offset + text.len() - tail.len();
                block.declarations.push(variable(
                    name,
                    header.start + at,
                    header.start + at + name.len(),
                ));
            }
        }
        "switch" | "case" => {
            if parts.len() != 1 || header.text.trim().is_empty() {
                return Err(());
            }
            block.outer.push(header);
        }
        "defer" => {
            if !header.text.trim().is_empty() {
                let raw = header.text.trim_start();
                let value = keyword(raw, "when").ok_or(())?;
                if parts.len() != 1 || value.trim().is_empty() {
                    return Err(());
                }
                let offset = header.text.len() - value.len();
                block.outer.push(expression(value, offset, &header));
            }
        }
        "else" | "empty" | "default" | "placeholder" | "loading" | "error" => {
            if !header.text.trim().is_empty() {
                return Err(());
            }
        }
        _ => return Err(()),
    }
    Ok(block)
}

fn loop_header(
    block: &mut Block,
    header: &Expression,
    parts: &[(usize, &str)],
    body: usize,
) -> Result<(), ()> {
    let first = parts[0].1;
    let raw = first.trim_start();
    let name_end = raw.find(char::is_whitespace).ok_or(())?;
    let name = &raw[..name_end];
    if !identifier(name) || CONTEXT.contains(&name) {
        return Err(());
    }
    let after = raw[name_end..].trim_start();
    let iterable = after
        .strip_prefix("of")
        .filter(|s| s.starts_with(char::is_whitespace))
        .ok_or(())?;
    if iterable.trim().is_empty() {
        return Err(());
    }
    let at = first.len() - raw.len();
    block.declarations.push(variable(
        name,
        header.start + at,
        header.start + at + name.len(),
    ));
    for name in CONTEXT {
        block.declarations.push(variable(name, body, body));
    }
    block
        .outer
        .push(expression(iterable, first.len() - iterable.len(), header));
    let mut track = false;
    for &(offset, part) in &parts[1..] {
        let trimmed = part.trim_start();
        if let Some(value) = keyword(trimmed, "track") {
            if track || value.trim().is_empty() {
                return Err(());
            }
            track = true;
            block
                .inner
                .push(expression(value, offset + part.len() - value.len(), header));
        } else if let Some(aliases) = keyword(trimmed, "let") {
            let base = offset + part.len() - aliases.len();
            for (at, alias) in pieces(aliases, b',')? {
                let (left, right) = alias.split_once('=').ok_or(())?;
                let name = left.trim();
                if !identifier(name)
                    || !CONTEXT.contains(&right.trim())
                    || block.declarations.iter().any(|d| d.name == name)
                {
                    return Err(());
                }
                let start = header.start + base + at + left.len() - left.trim_start().len();
                let end = header.start + base + at + alias.trim_end().len();
                block.declarations.push(variable(name, start, end));
            }
        } else {
            return Err(());
        }
    }
    if !track {
        return Err(());
    }
    Ok(())
}
