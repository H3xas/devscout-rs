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

/// Decoded expression text, and for each of its bytes the 1-based line of the
/// original text that byte came from.
pub(super) struct Decoded {
    pub(super) text: String,
    pub(super) lines: Vec<usize>,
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
    let mut line = first_line;
    let mut i = 0;
    while i < source.len() {
        let rest = &source[i..];
        let c = rest.chars().next().expect("the remainder is not empty");
        if c == '&' && starts_declaration(rest.as_bytes()) {
            let (decoded, consumed) = reference(rest)?;
            let mut buf = [0u8; 4];
            let width = decoded.encode_utf8(&mut buf).len();
            lines.resize(lines.len() + width, line);
            text.push(decoded);
            i += consumed;
            continue;
        }
        lines.resize(lines.len() + c.len_utf8(), line);
        text.push(c);
        if c == '\n' {
            line += 1;
        }
        i += c.len_utf8();
    }
    Ok(Decoded { text, lines })
}

// An ampersand begins an attempted declaration only before a letter or `#`.
// Every other ampersand stays ordinary content for the expression grammar,
// which is what keeps a literal `&&` and a quoted `&` working.
fn starts_declaration(bytes: &[u8]) -> bool {
    bytes
        .get(1)
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'#')
}

// One reference and the number of bytes it spans, its semicolon included.
fn reference(rest: &str) -> Result<(char, usize), ()> {
    for (pattern, decoded) in NAMED {
        if rest.starts_with(pattern) {
            return Ok((*decoded, pattern.len()));
        }
    }
    if !rest.starts_with("&#") {
        return Err(());
    }
    let (radix, open) = if rest.starts_with("&#x") || rest.starts_with("&#X") {
        (16, 3)
    } else {
        (10, 2)
    };
    let digits = &rest[open..];
    let end = digits.find(';').ok_or(())?;
    let digits = &digits[..end];
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return Err(());
    }
    let value = u32::from_str_radix(digits, radix).map_err(|_| ())?;
    // Zero is a scalar value but not one a template author can mean; a
    // surrogate or an out-of-range value has no `char` at all.
    let decoded = char::from_u32(value).filter(|_| value != 0).ok_or(())?;
    Ok((decoded, open + end + 1))
}
