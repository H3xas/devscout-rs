// Quote state lives here so reference policy changes at decoded delimiters.

use super::entities::{Context, Cursor, Policy};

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

fn peek(cursor: &Cursor<'_>) -> Result<Option<char>, ()> {
    Ok(cursor.clone().next(Policy::Unquoted)?.map(|c| c.value))
}

fn ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == '$'
}

fn ident_part(c: char) -> bool {
    ident_start(c) || c.is_ascii_digit()
}

pub(super) fn read_string(
    cursor: &mut Cursor<'_>,
    quote: char,
    context: Context,
) -> Result<(String, bool), ()> {
    let mut text = String::new();
    let mut had_escape = false;
    let mut escaping = false;
    while let Some(c) = cursor.next(Policy::Quoted(context))? {
        if escaping {
            text.push(c.value);
            escaping = false;
        } else if c.value == '\\' {
            had_escape = true;
            escaping = true;
            text.push(c.value);
        } else if c.value == quote {
            return Ok((text, had_escape));
        } else {
            text.push(c.value);
        }
    }
    Err(())
}

fn number(cursor: &mut Cursor<'_>, first: char) -> Result<(), ()> {
    let mut previous = first;
    while let Some(c) = peek(cursor)? {
        match c {
            '_' => {
                cursor.next(Policy::Unquoted)?;
                if !previous.is_ascii_digit() || !peek(cursor)?.is_some_and(|c| c.is_ascii_digit())
                {
                    return Err(());
                }
            }
            'e' | 'E' => {
                cursor.next(Policy::Unquoted)?;
                if matches!(peek(cursor)?, Some('+' | '-')) {
                    cursor.next(Policy::Unquoted)?;
                }
                if !peek(cursor)?.is_some_and(|c| c.is_ascii_digit()) {
                    return Err(());
                }
            }
            c if c.is_ascii_digit() || c == '.' => {
                cursor.next(Policy::Unquoted)?;
            }
            _ => break,
        }
        previous = c;
    }
    Ok(())
}

fn punct(cursor: &mut Cursor<'_>, first: char) -> Result<&'static str, ()> {
    for &p in PUNCTS {
        if !p.starts_with(first) {
            continue;
        }
        let mut look = cursor.clone();
        let mut matches = true;
        for c in p.chars().skip(1) {
            if look
                .next(Policy::Unquoted)?
                .is_none_or(|next| next.value != c)
            {
                matches = false;
                break;
            }
        }
        if matches {
            *cursor = look;
            return Ok(p);
        }
    }
    Err(())
}

/// Pulls decoded units without looking past a string's opening delimiter.
/// Unquoted operators retain their restricted reference vocabulary; quoted
/// literals select the caller's Angular context before consuming their body.
pub(super) fn lex(text: &str, first_line: usize, context: Context) -> Result<Vec<Token>, ()> {
    let mut cursor = Cursor::new(text, first_line);
    let mut out = Vec::new();
    while let Some(c) = cursor.next(Policy::Unquoted)? {
        let value = c.value;
        let tok = if value.is_ascii_whitespace() {
            continue;
        } else if ident_start(value) {
            let mut name = value.to_string();
            while peek(&cursor)?.is_some_and(ident_part) {
                name.push(cursor.next(Policy::Unquoted)?.unwrap().value);
            }
            Tok::Ident(name)
        } else if value.is_ascii_digit()
            || (value == '.' && peek(&cursor)?.is_some_and(|c| c.is_ascii_digit()))
        {
            number(&mut cursor, value)?;
            Tok::Number
        } else if value == '\'' || value == '"' {
            let (text, escaped) = read_string(&mut cursor, value, context)?;
            Tok::Str((!escaped).then_some(text))
        } else {
            Tok::Punct(punct(&mut cursor, value)?)
        };
        out.push(Token {
            tok,
            line: c.line,
            start: c.start,
            end: cursor.position(),
        });
    }
    Ok(out)
}
