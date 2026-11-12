use std::collections::HashSet;
use std::sync::OnceLock;

use super::catalogue;

fn words() -> &'static HashSet<&'static str> {
    static WORDS: OnceLock<HashSet<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| catalogue::prefilter_words().into_iter().collect())
}

pub(super) fn admits(source: &str) -> bool {
    let words = words();
    let bytes = source.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if !identifier_byte(bytes[cursor]) {
            cursor += 1;
            continue;
        }
        let start = cursor;
        let mut doubtful = start > 0 && bytes[start - 1] == b'\\';
        while cursor < bytes.len() && identifier_byte(bytes[cursor]) {
            doubtful |= !bytes[cursor].is_ascii();
            cursor += 1;
        }
        // Only ASCII separators end a run, so both boundaries are UTF-8 boundaries.
        let run = &source[start..cursor];
        if words.contains(run) || (doubtful && words.iter().any(|word| run.contains(word))) {
            return true;
        }
    }
    false
}

fn identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

#[cfg(test)]
#[path = "prefilter_tests.rs"]
mod tests;
