//! One atomic cache entry binds an input record to the refreshed index bytes.

use sha2::{Digest, Sha256};

const MAGIC: &[u8] = b"scout-status-pair 1\n";

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() & 1 != 0 || !text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    text.as_bytes()
        .chunks_exact(2)
        .map(|b| u8::from_str_radix(std::str::from_utf8(b).ok()?, 16).ok())
        .collect()
}

pub(super) fn encode(record: &[u8], index: &[u8]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(
        format!("record {} {}\n", record.len(), hex(&Sha256::digest(record))).as_bytes(),
    );
    out.extend_from_slice(record);
    out.extend_from_slice(format!("index {}\n", index.len()).as_bytes());
    out.extend_from_slice(index);
    out
}

fn line<'a>(bytes: &mut &'a [u8]) -> Option<&'a str> {
    let at = bytes.iter().position(|b| *b == b'\n')?;
    let text = std::str::from_utf8(&bytes[..at]).ok()?;
    *bytes = &bytes[at + 1..];
    Some(text)
}

pub(super) fn decode(mut bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    bytes = bytes.strip_prefix(MAGIC)?;
    let header = line(&mut bytes)?.strip_prefix("record ")?;
    let (len, digest) = header.split_once(' ')?;
    let len: usize = decimal(len)?;
    let record = bytes.get(..len)?;
    if digest != hex(&Sha256::digest(record)) {
        return None;
    }
    bytes = bytes.get(len..)?;
    let len: usize = decimal(line(&mut bytes)?.strip_prefix("index ")?)?;
    (len == bytes.len()).then_some((record, bytes))
}

pub(super) fn decimal<T: std::str::FromStr>(text: &str) -> Option<T> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok())?
}
