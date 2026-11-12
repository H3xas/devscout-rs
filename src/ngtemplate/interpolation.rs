use super::entities::{Context::Interpolation, Cursor, Policy};
use super::syntax::Expression;

pub(super) struct Claim {
    pub(super) expression: Expression,
    pub(super) end: usize,
    pub(super) refused: bool,
}

pub(super) fn claim(
    text: &str,
    open: usize,
    line: usize,
    attribute: Option<&Cursor<'_>>,
) -> Option<Claim> {
    let start = open + 2;
    if let Some(close) = delimiter(text, start, attribute) {
        if text.as_bytes().get(close + 1) == Some(&b'}') {
            return Some(Claim {
                expression: Expression::at(&text[start..close], start, line),
                end: close + 2,
                refused: false,
            });
        }
        return None;
    }
    // Only the named damaged-string shape proves a resynchronization boundary.
    // A later region must parse independently before it can escape the refusal.
    let tail = &text[start..];
    let close = start + tail.find("}}")? + 2;
    let next = close + text[close..].find("{{")?;
    // A block inside Angular's damaged text run has no independent boundary.
    if attribute.is_none() && text[close..next].contains(['@', '{', '}']) {
        return None;
    }
    let prefix = &text[start..close - 2];
    if !unterminated_quote(prefix) || (attribute.is_none() && prefix.contains(['<', '@', '{', '}']))
    {
        return None;
    }
    let end = delimiter(text, next + 2, attribute)?;
    if text.as_bytes().get(end + 1) != Some(&b'}')
        || super::expr::parse_binding(&text[next + 2..end], line, Interpolation).is_err()
    {
        return None;
    }
    Some(Claim {
        // Intervening markup may declare locals or hide the later interpolation.
        // Leave it to the normal scanner before resolving the later expression.
        expression: Expression::at(&text[open..close], open, line),
        end: close,
        refused: true,
    })
}

fn unterminated_quote(text: &str) -> bool {
    let mut quote = None;
    let mut escaped = false;
    for c in text.chars() {
        if escaped {
            escaped = false;
        } else if quote.is_some() && c == '\\' {
            escaped = true;
        } else if quote == Some(c) {
            quote = None;
        } else if quote.is_none() && matches!(c, '\'' | '"') {
            quote = Some(c);
        } else if quote.is_none() && matches!(c, '(' | ')' | '[' | ']' | '{' | '}') {
            return false;
        }
    }
    quote.is_some()
}

fn delimiter(text: &str, start: usize, attribute: Option<&Cursor<'_>>) -> Option<usize> {
    let Some(attribute) = attribute else {
        return super::blocks::delimiter(text, start, b'}');
    };
    let mut cursor = attribute.at(start, 1);
    let mut stack = Vec::new();
    let mut transformed = false;
    loop {
        let c = match cursor.next(Policy::Unquoted) {
            Ok(Some(c)) => c,
            Ok(None) => break,
            Err(()) => {
                return (!transformed)
                    .then(|| super::blocks::delimiter(text, start, b'}'))
                    .flatten()
            }
        };
        match c.value {
            '\'' | '"' => {
                let string = super::lexer::read_string(&mut cursor, c.value, Interpolation);
                transformed |= encoded_control(&text[c.start..cursor.position()]);
                if string.is_err() {
                    return (!transformed)
                        .then(|| super::blocks::delimiter(text, start, b'}'))
                        .flatten();
                }
            }
            '}' if stack.is_empty() && text[c.start..].starts_with("}}") => return Some(c.start),
            '(' | '[' | '{' => {
                transformed |= text.as_bytes()[c.start] == b'&';
                stack.push(c.value);
                if stack.len() > 128 {
                    return None;
                }
            }
            ')' | ']' | '}' => {
                let expected = match c.value {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                if stack.pop() != Some(expected) {
                    return None;
                }
            }
            _ => {}
        }
    }
    None
}

fn encoded_control(text: &str) -> bool {
    text.match_indices('&').any(|(start, _)| {
        let rest = &text[start..];
        let Some(end) = rest.bytes().take(40).position(|b| b == b';') else {
            return false;
        };
        Cursor::new(&rest[..end + 1], 1)
            .next(Policy::Unquoted)
            .is_ok_and(|c| {
                c.is_some_and(|c| {
                    matches!(
                        c.value,
                        '\'' | '"' | '\\' | '(' | ')' | '[' | ']' | '{' | '}'
                    )
                })
            })
    })
}
