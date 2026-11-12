//! The value of a TypeScript string literal.
//!
//! The extractor reads specifiers, paths and names out of string and template
//! literals. Every reader goes through this module, so one rule gives the
//! value that TypeScript gives: the escapes decode, a raw CR in a template
//! becomes LF, and the value is a sequence of UTF-16 code units.
//!
//! The decoder reads the source text between the delimiters rather than the
//! grammar's children, so its answer does not depend on how the grammar splits
//! a string into fragments and escape nodes.
//!
//! Three escape classes have no value, because TypeScript reports a syntax
//! error for them and a value would be a guess: a short hex escape, a code
//! point above U+10FFFF, and a lone surrogate. A string node that the grammar
//! marks with a parse error has no value either. A reader that receives no
//! value then takes the path it already takes for a value that is not a
//! literal.

use tree_sitter::Node;

use super::text::text;

/// The value of a `string` node, or of a `template_string` node with no
/// `${}` substitution. `None` for any other node, for a damaged node, and for
/// one of the three refused escape classes.
pub(crate) fn string_value(node: Node, src: &[u8]) -> Option<String> {
    let template = match node.kind() {
        "string" => false,
        "template_string" if is_plain_template(node) => true,
        _ => return None,
    };
    if node.has_error() {
        return None;
    }
    let units = node_units(node, src);
    if units.len() < 2 {
        return None;
    }
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    decode(&units[1..units.len() - 1], template, &mut out)?;
    String::from_utf16(&out).ok()
}

/// A property identifier's value for syntax classification. Displayed names
/// can keep their source spelling while escaped constructors keep their kind.
pub(crate) fn identifier_value(node: Node, src: &[u8]) -> Option<String> {
    if node.kind() != "property_identifier" || node.has_error() || node.is_missing() {
        return None;
    }
    let mut out = Vec::new();
    decode(&node_units(node, src), false, &mut out)?;
    String::from_utf16(&out).ok()
}

/// The name a string-form part of an import, a re-export or a key spells. A
/// `string` node takes [`string_value`]; any other node keeps its own text,
/// which is an identifier's and carries no escape.
pub(super) fn name_value(node: Node, src: &[u8]) -> Option<String> {
    if node.kind() == "string" {
        string_value(node, src)
    } else {
        Some(text(node, src))
    }
}

fn is_plain_template(node: Node) -> bool {
    let mut cursor = node.walk();
    let plain = node
        .named_children(&mut cursor)
        .all(|child| child.kind() != "template_substitution");
    plain
}

// The node's byte range holds UTF-16 code units in little-endian order: the
// grammar parsed a UTF-16 buffer, so a byte offset is a unit index times two.
fn node_units(node: Node, src: &[u8]) -> Vec<u16> {
    let range = node.byte_range();
    if range.start > range.end || range.end > src.len() {
        return Vec::new();
    }
    src[range]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

fn decode(units: &[u16], template: bool, out: &mut Vec<u16>) -> Option<()> {
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        if unit != 0x5C {
            // A template keeps its written lines, except that CR and CR LF
            // become LF, as in TypeScript.
            if template && unit == 0x0D {
                out.push(0x0A);
                i += 1;
                if units.get(i) == Some(&0x0A) {
                    i += 1;
                }
                continue;
            }
            out.push(unit);
            i += 1;
            continue;
        }
        i += 1;
        let code = *units.get(i)?;
        i += 1;
        i = escape_sequence(code, units, i, out)?;
    }
    Some(())
}

// Consumes one escape, whose backslash the caller has already passed, and
// returns the index of the next unit.
fn escape_sequence(code: u16, units: &[u16], mut i: usize, out: &mut Vec<u16>) -> Option<usize> {
    match code {
        // A line continuation contributes nothing.
        0x0A => {}
        0x0D => {
            if units.get(i) == Some(&0x0A) {
                i += 1;
            }
        }
        0x2028 | 0x2029 => {}
        // The named single-character escapes.
        0x62 => out.push(0x08),
        0x66 => out.push(0x0C),
        0x6E => out.push(0x0A),
        0x72 => out.push(0x0D),
        0x74 => out.push(0x09),
        0x76 => out.push(0x0B),
        // `\xHH` needs exactly two hexadecimal digits.
        0x78 => {
            let high = hex(*units.get(i)?)?;
            let low = hex(*units.get(i + 1)?)?;
            out.push((u16::from(high) << 4) | u16::from(low));
            i += 2;
        }
        // `\uHHHH` and `\u{…}`.
        0x75 => i = unicode_escape(units, i, out)?,
        // A legacy octal escape: a leading 0 to 3 takes up to two more octal
        // digits, and a leading 4 to 7 takes up to one more.
        0x30..=0x37 => {
            let more = if code <= 0x33 { 2 } else { 1 };
            let mut value = u32::from(code - 0x30);
            let mut taken = 0;
            while taken < more {
                let Some(&next) = units.get(i) else { break };
                if !(0x30..=0x37).contains(&next) {
                    break;
                }
                value = value * 8 + u32::from(next - 0x30);
                i += 1;
                taken += 1;
            }
            out.push(value as u16);
        }
        // `\8` and `\9` are their own digit, and every other escape is the
        // character after the backslash.
        _ => out.push(code),
    }
    Some(i)
}

fn unicode_escape(units: &[u16], mut i: usize, out: &mut Vec<u16>) -> Option<usize> {
    if units.get(i) == Some(&0x7B) {
        i += 1;
        let mut value: u32 = 0;
        let mut digits = 0;
        loop {
            let unit = *units.get(i)?;
            if unit == 0x7D {
                break;
            }
            value = value.checked_mul(16)?.checked_add(u32::from(hex(unit)?))?;
            digits += 1;
            i += 1;
        }
        if digits == 0 || value > 0x10FFFF {
            return None;
        }
        i += 1;
        push_code_point(value, out);
        return Some(i);
    }
    let mut value: u32 = 0;
    for _ in 0..4 {
        value = value * 16 + u32::from(hex(*units.get(i)?)?);
        i += 1;
    }
    out.push(value as u16);
    Some(i)
}

// A code point at or below U+FFFF stays one unit, so a lone surrogate written
// as `\u{D800}` is still refused by the final `String::from_utf16`.
fn push_code_point(value: u32, out: &mut Vec<u16>) {
    if value <= 0xFFFF {
        out.push(value as u16);
        return;
    }
    let offset = value - 0x10000;
    out.push(0xD800 + (offset >> 10) as u16);
    out.push(0xDC00 + (offset & 0x3FF) as u16);
}

fn hex(unit: u16) -> Option<u8> {
    match unit {
        0x30..=0x39 => Some((unit - 0x30) as u8),
        0x41..=0x46 => Some((unit - 0x41 + 10) as u8),
        0x61..=0x66 => Some((unit - 0x61 + 10) as u8),
        _ => None,
    }
}
