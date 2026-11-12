//! Framing of a Git index file: the header, the entries and the extensions.
//!
//! The comparison needs the stat fields apart from everything else, so this
//! reader finds that boundary and the width of each entry. It does not decode
//! what an entry means. Every rule Git applies before it uses an index is
//! checked here, so a file that passes frames as Git frames it, and a file
//! that fails is refused rather than guessed at.

use sha1::{Digest, Sha1};

/// The signature every index file starts with.
pub(super) const SIGNATURE: [u8; 4] = *b"DIRC";

/// The trailing object id's width.
pub(super) const TRAILER_LEN: usize = 20;

pub(super) const HEADER_LEN: usize = 12;

/// The fixed part of an entry: ctime, mtime, dev, ino, mode, uid, gid, size,
/// object id and flags.
const ENTRY_LEN: usize = 62;

/// The flag that adds two bytes of extended flags.
const EXTENDED_FLAG: u16 = 0x4000;

/// The name-length field of the flags, and the value that marks a name too
/// long to hold.
const NAME_LENGTH_MASK: u16 = 0x0FFF;

/// A name of this length or more is written as [`NAME_LENGTH_MASK`].
const LONG_NAME: usize = 4095;

/// The widest path prefix a version 4 entry can hold.
const MAX_PATH: usize = 0xFFFF;

/// One index entry, as its bytes lie in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    /// The fixed part: the seven stat fields in file order, then the mode,
    /// the object id and the flags.
    pub(super) head: [u8; ENTRY_LEN],
    /// The two extended-flag bytes, when the flags ask for them.
    pub(super) extended: Option<[u8; 2]>,
    /// The entry's path, after a version 4 prefix is expanded.
    pub(super) path: Vec<u8>,
    /// The merge stage, from the flags.
    pub(super) stage: u8,
    /// The entry's first byte in the file.
    #[cfg(test)]
    pub(super) offset: usize,
    /// The path's first byte, after any version 4 strip count.
    #[cfg(test)]
    pub(super) path_at: usize,
}

impl Entry {
    /// The entry's path and stage, the pair Git sorts by.
    pub(super) fn key(&self) -> (&[u8], u8) {
        (&self.path, self.stage)
    }

    /// The fixed part with every stat field replaced by zero.
    ///
    /// The positions are Git's index format: ctime and mtime in the first 16
    /// bytes, dev and ino in the next 8, uid, gid and size after the mode at
    /// 24. The mode, the object id and the flags stay as they are.
    pub(super) fn masked_head(&self) -> [u8; ENTRY_LEN] {
        let mut out = [0u8; ENTRY_LEN];
        out[24..28].copy_from_slice(&self.head[24..28]);
        out[40..].copy_from_slice(&self.head[40..]);
        out
    }
}

/// One extension block, kept as raw bytes.
#[derive(Debug, Clone)]
pub(super) struct Extension {
    /// The four-byte signature.
    pub(super) signature: [u8; 4],
    /// The payload, whose width the block's own header states.
    pub(super) payload: Vec<u8>,
    /// The block's first byte, counted from the end of the header.
    #[cfg(test)]
    pub(super) offset: usize,
}

/// Two blocks are the same block when their bytes are, whatever position each
/// one holds in its file.
impl PartialEq for Extension {
    fn eq(&self, other: &Self) -> bool {
        self.signature == other.signature && self.payload == other.payload
    }
}

impl Eq for Extension {}

impl Extension {
    /// The name the permitted list and the split resolution look for.
    pub(super) fn name(&self) -> &[u8; 4] {
        &self.signature
    }
}

/// A framed index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Frame {
    pub(super) version: u32,
    pub(super) entries: Vec<Entry>,
    pub(super) extensions: Vec<Extension>,
    /// The twenty trailer bytes, which a shared index compares with the object
    /// id its reader names.
    pub(super) trailer: [u8; TRAILER_LEN],
}

/// A file that this reader cannot frame, or that Git would not accept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stop;

/// Frames `bytes`, or refuses.
pub(super) fn parse(bytes: &[u8]) -> Result<Frame, Stop> {
    if bytes.len() < HEADER_LEN + TRAILER_LEN {
        return Err(Stop);
    }
    if bytes[..4] != SIGNATURE {
        return Err(Stop);
    }
    let version = u32::from_be_bytes(bytes[4..8].try_into().map_err(|_| Stop)?);
    if !(2..=4).contains(&version) {
        return Err(Stop);
    }
    let count = u32::from_be_bytes(bytes[8..12].try_into().map_err(|_| Stop)?) as usize;
    let (body, trailer) = bytes.split_at(bytes.len() - TRAILER_LEN);
    check_trailer(body, trailer)?;
    let entries_body = &body[HEADER_LEN..];
    let mut entries = Vec::new();
    let mut at = 0usize;
    let mut previous: Vec<u8> = Vec::new();
    for _ in 0..count {
        let (entry, next) = parse_entry(entries_body, at, version, &previous)?;
        previous.clone_from(&entry.path);
        entries.push(entry);
        at = next;
    }
    let extensions = parse_extensions(entries_body, at)?;
    Ok(Frame {
        version,
        entries,
        extensions,
        trailer: trailer.try_into().map_err(|_| Stop)?,
    })
}

/// Accepts the object id Git would write, or the all-zero trailer that
/// `index.skipHash` writes and Git accepts.
fn check_trailer(body: &[u8], trailer: &[u8]) -> Result<(), Stop> {
    if trailer.iter().all(|byte| *byte == 0) {
        return Ok(());
    }
    let digest = Sha1::digest(body);
    (digest.as_slice() == trailer).then_some(()).ok_or(Stop)
}

fn parse_entry(
    body: &[u8],
    at: usize,
    version: u32,
    previous: &[u8],
) -> Result<(Entry, usize), Stop> {
    let head: [u8; ENTRY_LEN] = body
        .get(at..at + ENTRY_LEN)
        .ok_or(Stop)?
        .try_into()
        .map_err(|_| Stop)?;
    let flags = u16::from_be_bytes([head[60], head[61]]);
    let extended = if flags & EXTENDED_FLAG == 0 {
        None
    } else {
        if version == 2 {
            return Err(Stop);
        }
        let two = body.get(at + ENTRY_LEN..at + ENTRY_LEN + 2).ok_or(Stop)?;
        Some([two[0], two[1]])
    };
    let start = at + ENTRY_LEN + if extended.is_some() { 2 } else { 0 };
    let (path, path_at, next) = if version == 4 {
        let (strip, used) = decode_varint(body.get(start..).ok_or(Stop)?)?;
        let (path, next) = expand_path(body, start + used, previous, strip)?;
        (path, start + used, next)
    } else {
        let (path, next) = padded_path(body, start, at)?;
        (path, start, next)
    };
    #[cfg(not(test))]
    let _ = path_at;
    check_name_length(flags, path.len())?;
    let stage = ((flags >> 12) & 0x3) as u8;
    Ok((
        Entry {
            head,
            extended,
            path,
            stage,
            #[cfg(test)]
            offset: at,
            #[cfg(test)]
            path_at,
        },
        next,
    ))
}

/// A version 2 or 3 path: NUL-terminated, with the entry padded to a multiple
/// of eight bytes counted from the entry's first byte.
fn padded_path(body: &[u8], start: usize, entry_start: usize) -> Result<(Vec<u8>, usize), Stop> {
    let end = start
        + body
            .get(start..)
            .ok_or(Stop)?
            .iter()
            .position(|b| *b == 0)
            .ok_or(Stop)?;
    let path = body[start..end].to_vec();
    let total = end + 1 - entry_start;
    let padded = (total + 7) & !7;
    let next = entry_start.checked_add(padded).ok_or(Stop)?;
    let padding = body.get(end + 1..next).ok_or(Stop)?;
    if padding.iter().any(|byte| *byte != 0) {
        return Err(Stop);
    }
    Ok((path, next))
}

/// A version 4 path: the suffix that follows a strip count and replaces the
/// stripped tail of the previous path, NUL-terminated and unpadded.
fn expand_path(
    body: &[u8],
    suffix_start: usize,
    previous: &[u8],
    strip: usize,
) -> Result<(Vec<u8>, usize), Stop> {
    let keep = previous.len().checked_sub(strip).ok_or(Stop)?;
    if keep > MAX_PATH {
        return Err(Stop);
    }
    let end = suffix_start
        + body
            .get(suffix_start..)
            .ok_or(Stop)?
            .iter()
            .position(|b| *b == 0)
            .ok_or(Stop)?;
    let mut path = previous[..keep].to_vec();
    path.extend_from_slice(&body[suffix_start..end]);
    Ok((path, end + 1))
}

/// Git's offset varint: seven payload bits per byte, with the high bit as the
/// continuation flag and every continuation raising the accumulated value by
/// one.
fn decode_varint(bytes: &[u8]) -> Result<(usize, usize), Stop> {
    let mut iter = bytes.iter().enumerate();
    let (_, first) = iter.next().ok_or(Stop)?;
    let mut value = u64::from(first & 0x7F);
    let mut last = *first;
    let mut used = 1usize;
    while last & 0x80 != 0 {
        value = value.checked_add(1).ok_or(Stop)?;
        if value >> 7 != 0 {
            return Err(Stop);
        }
        let (_, next) = iter.next().ok_or(Stop)?;
        last = *next;
        value = (value << 7) + u64::from(last & 0x7F);
        used += 1;
    }
    usize::try_from(value).map(|v| (v, used)).map_err(|_| Stop)
}

fn check_name_length(flags: u16, path_len: usize) -> Result<(), Stop> {
    let wanted = usize::from(flags & NAME_LENGTH_MASK);
    if wanted == LONG_NAME {
        return (path_len >= LONG_NAME).then_some(()).ok_or(Stop);
    }
    (wanted == path_len).then_some(()).ok_or(Stop)
}

/// The extension blocks between the entries and the trailer.
fn parse_extensions(body: &[u8], start: usize) -> Result<Vec<Extension>, Stop> {
    let mut out = Vec::new();
    let mut at = start;
    while at < body.len() {
        let header = body.get(at..at + 8).ok_or(Stop)?;
        let signature: [u8; 4] = header[..4].try_into().map_err(|_| Stop)?;
        let size = u32::from_be_bytes(header[4..8].try_into().map_err(|_| Stop)?) as usize;
        let start = at + 8;
        let end = start.checked_add(size).ok_or(Stop)?;
        let payload = body.get(start..end).ok_or(Stop)?;
        if !signature[0].is_ascii_uppercase() && !is_known_required(&signature) {
            return Err(Stop);
        }
        out.push(Extension {
            signature,
            payload: payload.to_vec(),
            #[cfg(test)]
            offset: at,
        });
        at = end;
    }
    Ok(out)
}

/// The required extensions this reader understands: the split-index link and
/// the sparse-directory marker.
fn is_known_required(signature: &[u8; 4]) -> bool {
    matches!(signature, b"link" | b"sdir")
}
