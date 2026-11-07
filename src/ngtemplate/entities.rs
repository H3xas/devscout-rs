// HTML character references inside an Angular expression. The raw markup is
// segmented before this runs, so an encoded quote or angle bracket is already
// expression content here: decoding cannot move a tag, end an attribute or
// open an interpolation boundary. Decoding sits below that seam on purpose.
//
// One pass reads the original text, and every emitted byte carries the
// physical line it came from. A reference that decodes to a newline is
// content, not a line break in the source, so the lexer takes a token's line
// from this map rather than from the decoded text. Only the five named
// references and decimal or hexadecimal numerics are recognized, all
// semicolon-terminated; a declaration this scanner cannot read refuses the
// whole expression, so a malformed reference cannot leave a partial read set
// behind. The original text is inspected once, so a decoded ampersand never
// begins a second decoding pass.
//
// A raw `&&` is an operator before it is a pair of declaration starts, so the
// pair is copied together and its second ampersand claims nothing. A complete
// reference at that second ampersand is the one exception: it decodes on the
// ordinary pass, which keeps `a&&amp;b` the same expression as `a&&b`.

/// Decoded expression text, and for each of its bytes the 1-based line of the
/// original text that byte came from.
pub(super) struct Decoded {
    pub(super) text: String,
    pub(super) lines: Vec<usize>,
    pub(super) origins: Vec<usize>,
    pub(super) ends: Vec<usize>,
}

// Case-sensitive, and only these five: the full HTML vocabulary is out of
// scope, so a name outside this table is a refusal rather than a guess.
const NAMED: &[(&str, char)] = &[
    ("&amp;", '&'),
    ("&lt;", '<'),
    ("&gt;", '>'),
    ("&quot;", '"'),
    ("&apos;", '\''),
];

/// Decodes every character reference in `source`, whose first line is
/// `first_line`, or refuses the text when a declaration it starts cannot be
/// read.
pub(super) fn decode(source: &str, first_line: usize) -> Result<Decoded, ()> {
    let mut text = String::with_capacity(source.len());
    let mut lines = Vec::with_capacity(source.len());
    let mut origins = Vec::with_capacity(source.len());
    let mut ends = Vec::with_capacity(source.len());
    let mut line = first_line;
    let mut i = 0;
    while i < source.len() {
        let rest = &source[i..];
        let c = rest.chars().next().expect("the remainder is not empty");
        if c == '&' {
            if let Some((decoded, consumed)) = reference(rest) {
                push(
                    &mut text,
                    &mut lines,
                    &mut origins,
                    &mut ends,
                    decoded,
                    line,
                    (i, i + consumed),
                );
                i += consumed;
                continue;
            }
            if rest.as_bytes().get(1) == Some(&b'&') {
                if reference(&rest[1..]).is_some() {
                    // The second ampersand begins a complete reference, which
                    // the ordinary pass decodes; only this one stays raw.
                    push(
                        &mut text,
                        &mut lines,
                        &mut origins,
                        &mut ends,
                        '&',
                        line,
                        (i, i + 1),
                    );
                    i += 1;
                } else {
                    // A raw `&&` is one operator, so its second ampersand
                    // cannot begin a declaration.
                    push(
                        &mut text,
                        &mut lines,
                        &mut origins,
                        &mut ends,
                        '&',
                        line,
                        (i, i + 1),
                    );
                    push(
                        &mut text,
                        &mut lines,
                        &mut origins,
                        &mut ends,
                        '&',
                        line,
                        (i, i + 1),
                    );
                    i += 2;
                }
                continue;
            }
            if starts_declaration(rest.as_bytes()) {
                return Err(());
            }
        }
        push(
            &mut text,
            &mut lines,
            &mut origins,
            &mut ends,
            c,
            line,
            (i, i + c.len_utf8()),
        );
        if c == '\n' {
            line += 1;
        }
        i += c.len_utf8();
    }
    Ok(Decoded {
        text,
        lines,
        origins,
        ends,
    })
}

// Appends one scalar and the physical line of every byte it emits, so the
// lexer's byte offsets stay aligned with the source map.
fn push(
    text: &mut String,
    lines: &mut Vec<usize>,
    origins: &mut Vec<usize>,
    ends: &mut Vec<usize>,
    c: char,
    line: usize,
    span: (usize, usize),
) {
    let mut buf = [0u8; 4];
    let width = c.encode_utf8(&mut buf).len();
    lines.resize(lines.len() + width, line);
    origins.resize(origins.len() + width, span.0);
    ends.resize(ends.len() + width, span.1);
    text.push(c);
}

// An ampersand begins an attempted declaration only before a letter or `#`.
// Every other ampersand stays ordinary content for the expression grammar,
// which is what keeps a quoted `&` working. A raw `&&` never reaches this
// test at its second byte.
fn starts_declaration(bytes: &[u8]) -> bool {
    bytes
        .get(1)
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'#')
}

// One complete reference and the number of bytes it spans, its semicolon
// included. An attempted declaration this cannot read returns `None`, which
// the caller treats as a refusal inside an expression.
fn reference(rest: &str) -> Option<(char, usize)> {
    for (pattern, decoded) in NAMED {
        if rest.starts_with(pattern) {
            return Some((*decoded, pattern.len()));
        }
    }
    if !rest.starts_with("&#") {
        return None;
    }
    let (radix, open) = if rest.starts_with("&#x") || rest.starts_with("&#X") {
        (16, 3)
    } else {
        (10, 2)
    };
    let digits = &rest[open..];
    let end = digits.find(';')?;
    let digits = &digits[..end];
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    let value = u32::from_str_radix(digits, radix).ok()?;
    // Zero is a scalar value but not one a template author can mean; a
    // surrogate or an out-of-range value has no `char` at all.
    let decoded = char::from_u32(value).filter(|_| value != 0)?;
    Some((decoded, open + end + 1))
}
