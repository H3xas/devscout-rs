// Repository text as it appears in text output.
//
// A path, a name, a purpose or a source line comes from the repository, so it
// can hold a line break, a terminal control code or a direction mark. Text
// output shows each of them as an escape, and a reader sees one row per row.
// A backslash is not escaped, so ordinary text keeps its bytes; `--json` holds
// the exact value.

use std::borrow::Cow;
use std::fmt::Write;

// The characters that change how the text around them is shown: control codes,
// the two Unicode line separators and the direction marks.
fn is_unprintable(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch,
            '\u{061c}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
        )
}

fn push_escape(out: &mut String, ch: char) {
    match ch {
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        '\0'..='\u{7f}' => write!(out, "\\x{:02x}", u32::from(ch)).expect("String write"),
        _ => write!(out, "\\u{{{:x}}}", u32::from(ch)).expect("String write"),
    }
}

// `keep` sees the text after the character, because a carriage return is part
// of a line break only when a line feed follows it.
fn escape(text: &str, keep: impl Fn(char, &str) -> bool) -> Cow<'_, str> {
    let escaped =
        |at: usize, ch: char| is_unprintable(ch) && !keep(ch, &text[at + ch.len_utf8()..]);
    let Some((first, _)) = text.char_indices().find(|&(at, ch)| escaped(at, ch)) else {
        return Cow::Borrowed(text);
    };
    let mut out = String::with_capacity(text.len() + 8);
    out.push_str(&text[..first]);
    for (at, ch) in text[first..].char_indices() {
        if escaped(first + at, ch) {
            push_escape(&mut out, ch);
        } else {
            out.push(ch);
        }
    }
    Cow::Owned(out)
}

/// Whether [`inline`] would change `text`.
pub(crate) fn needs_escape(text: &str) -> bool {
    text.chars().any(is_unprintable)
}

/// A path, a name or a message inside one line of output.
pub(crate) fn inline(text: &str) -> Cow<'_, str> {
    escape(text, |_, _| false)
}

/// A file system path inside one line of output.
pub(crate) fn path(path: &std::path::Path) -> String {
    inline(&path.to_string_lossy()).into_owned()
}

/// One line of source or prose, which keeps its tabs.
pub(crate) fn source_line(text: &str) -> Cow<'_, str> {
    escape(text, |ch, _| ch == '\t')
}

/// Text of several lines, which keeps its tabs and its line breaks. A carriage
/// return stays only as part of a line break or at the end of the text.
pub(crate) fn block(text: &str) -> Cow<'_, str> {
    escape(text, |ch, rest| match ch {
        '\n' | '\t' => true,
        '\r' => rest.is_empty() || rest.starts_with('\n'),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printable_output_ac_1_each_class_has_one_escape() {
        for (text, expected) in [
            ("a\nb", "a\\nb"),
            ("a\r\nb", "a\\r\\nb"),
            ("a\tb", "a\\tb"),
            ("a\u{1b}[2Jb", "a\\x1b[2Jb"),
            ("a\u{0}b", "a\\x00b"),
            ("a\u{7f}b", "a\\x7fb"),
            ("a\u{85}b", "a\\u{85}b"),
            ("a\u{9b}b", "a\\u{9b}b"),
            ("a\u{2028}b", "a\\u{2028}b"),
            ("a\u{202e}b", "a\\u{202e}b"),
            ("a\u{2066}b", "a\\u{2066}b"),
            ("a\u{200f}b", "a\\u{200f}b"),
        ] {
            assert!(needs_escape(text), "{text:?}");
            assert_eq!(inline(text), expected);
            assert!(!needs_escape(&inline(text)), "the escape is stable");
        }
    }

    #[test]
    fn printable_output_ac_2_ordinary_text_is_borrowed() {
        for text in [
            "",
            "src/Größe \\n [x].cs",
            "日本語",
            "👩\u{200d}💻",
            "\u{fffd}",
        ] {
            assert!(!needs_escape(text));
            assert!(matches!(inline(text), Cow::Borrowed(same) if same == text));
        }
    }

    #[test]
    fn printable_output_ac_2_source_keeps_tabs_and_blocks_keep_line_breaks() {
        assert_eq!(source_line("\tint x;\u{1b}"), "\tint x;\\x1b");
        assert_eq!(source_line("a\nb"), "a\\nb");
        assert_eq!(block("{\r\n\tx\r\n}\r"), "{\r\n\tx\r\n}\r");
        assert_eq!(block("a\rnext: b\r\n"), "a\\rnext: b\r\n");
    }
}
