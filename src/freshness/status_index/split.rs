//! The split-index link: the shared index a split original names, and the
//! merge that rebuilds the entry list Git would write unsplit.
//!
//! Git runs on the snapshot with split index off, so the snapshot is a whole
//! index. A source that is still split is rebuilt here, entry for entry, so
//! the two sides compare as the same list.

use std::collections::BTreeSet;
use std::path::Path;

use super::frame::{self, Entry, Frame, Stop, TRAILER_LEN};

/// The flags' name-length field.
const NAME_LENGTH_MASK: u16 = 0x0FFF;

/// The signature of the link block.
const LINK: &[u8; 4] = b"link";

/// Rebuilds a split original into a whole index.
pub(super) fn resolve(mut frame: Frame, git_dir: &Path) -> Result<Frame, Stop> {
    let Some(at) = frame
        .extensions
        .iter()
        .position(|block| block.name() == LINK)
    else {
        return Ok(frame);
    };
    let payload = frame.extensions.remove(at).payload;
    let oid = payload.get(..TRAILER_LEN).ok_or(Stop)?;
    let mut cursor = TRAILER_LEN;
    let deletes = read_ewah(&payload, &mut cursor)?;
    let replaces = read_ewah(&payload, &mut cursor)?;
    if cursor != payload.len() {
        return Err(Stop);
    }
    if oid.iter().all(|byte| *byte == 0) {
        return Err(Stop);
    }
    let shared = read_shared(git_dir, oid)?;
    let count = shared.entries.len();
    let deleted = deletes.set_bits(count)?;
    let replaced = replaces.set_bits(count)?;
    if replaced.iter().any(|position| deleted.contains(position)) {
        return Err(Stop);
    }
    let mut entries = merge(shared.entries, frame.entries, &deleted, &replaced)?;
    entries.sort_by(|a, b| a.key().cmp(&b.key()));
    frame.entries = entries;
    Ok(frame)
}

/// The shared index the link names, which must be exactly the index that
/// object id hashes and must carry no extension of its own.
fn read_shared(git_dir: &Path, oid: &[u8]) -> Result<Frame, Stop> {
    let hex: String = oid.iter().map(|byte| format!("{byte:02x}")).collect();
    let bytes = std::fs::read(git_dir.join(format!("sharedindex.{hex}"))).map_err(|_| Stop)?;
    let shared = frame::parse(&bytes)?;
    if shared.trailer.as_slice() != oid || !shared.extensions.is_empty() {
        return Err(Stop);
    }
    Ok(shared)
}

/// Git's merge: each replacement takes the name of the shared entry at its
/// replace position, the deleted shared entries drop out, and the additions
/// join in path and stage order.
fn merge(
    base: Vec<Entry>,
    split: Vec<Entry>,
    deleted: &BTreeSet<usize>,
    replaced: &BTreeSet<usize>,
) -> Result<Vec<Entry>, Stop> {
    let positions: Vec<usize> = replaced.iter().copied().collect();
    if positions.len() > split.len() {
        return Err(Stop);
    }
    let mut split = split;
    let additions = split.split_off(positions.len());
    let mut base = base;
    for (entry, position) in split.into_iter().zip(&positions) {
        let replaced_entry = with_base_name(entry, &base[*position])?;
        base[*position] = replaced_entry;
    }
    let mut merged: Vec<Entry> = base
        .into_iter()
        .enumerate()
        .filter(|(position, _)| !deleted.contains(position))
        .map(|(_, entry)| entry)
        .collect();
    let mut keys: BTreeSet<(Vec<u8>, u8)> = merged
        .iter()
        .map(|entry| (entry.path.clone(), entry.stage))
        .collect();
    for entry in additions {
        if entry.path.is_empty() || !keys.insert((entry.path.clone(), entry.stage)) {
            return Err(Stop);
        }
        merged.push(entry);
    }
    Ok(merged)
}

/// Gives a replacement entry the shared entry's path and name length. A
/// replacement carries no path of its own.
fn with_base_name(mut entry: Entry, base: &Entry) -> Result<Entry, Stop> {
    if !entry.path.is_empty() {
        return Err(Stop);
    }
    let base_flags = u16::from_be_bytes([base.head[60], base.head[61]]);
    let own_flags = u16::from_be_bytes([entry.head[60], entry.head[61]]);
    let flags = (own_flags & !NAME_LENGTH_MASK) | (base_flags & NAME_LENGTH_MASK);
    entry.head[60..62].copy_from_slice(&flags.to_be_bytes());
    entry.path.clone_from(&base.path);
    Ok(entry)
}

/// One run-length encoded bitmap, as the link block stores it: a bit count, a
/// word count, then that many big-endian 64-bit words.
struct Bitmap {
    bit_size: usize,
    words: Vec<u64>,
}

/// Reads one bitmap and advances `cursor` past it.
fn read_ewah(payload: &[u8], cursor: &mut usize) -> Result<Bitmap, Stop> {
    let header = payload.get(*cursor..*cursor + 8).ok_or(Stop)?;
    let bit_size = u32::from_be_bytes(header[..4].try_into().map_err(|_| Stop)?) as usize;
    let count = u32::from_be_bytes(header[4..].try_into().map_err(|_| Stop)?) as usize;
    let start = *cursor + 8;
    let end = start
        .checked_add(count.checked_mul(8).ok_or(Stop)?)
        .ok_or(Stop)?;
    let raw = payload.get(start..end).ok_or(Stop)?;
    let words = raw
        .chunks_exact(8)
        .map(|word| u64::from_be_bytes(word.try_into().expect("eight bytes")))
        .collect();
    // The run-length word position closes each serialized bitmap and carries
    // nothing a reader of the bits needs.
    let rlw = payload.get(end..end + 4).ok_or(Stop)?;
    let position = u32::from_be_bytes(rlw.try_into().map_err(|_| Stop)?) as usize;
    if position > count {
        return Err(Stop);
    }
    *cursor = end + 4;
    Ok(Bitmap { bit_size, words })
}

impl Bitmap {
    /// The set bit positions, none of which may reach past `limit`.
    fn set_bits(&self, limit: usize) -> Result<BTreeSet<usize>, Stop> {
        if self.bit_size > limit {
            return Err(Stop);
        }
        let mut out = BTreeSet::new();
        let mut bit = 0usize;
        let mut index = 0usize;
        while index < self.words.len() {
            let word = self.words[index];
            index += 1;
            let run_len = (word & 0xFFFF_FFFF) as usize;
            let run_set = (word >> 32) & 1 == 1;
            let literals = (word >> 33) as usize;
            let run_width = run_len.checked_mul(64).ok_or(Stop)?;
            if run_set {
                let end = bit.saturating_add(run_width).min(self.bit_size);
                out.extend(bit..end);
            }
            bit = bit.checked_add(run_width).ok_or(Stop)?;
            for _ in 0..literals {
                let literal = *self.words.get(index).ok_or(Stop)?;
                index += 1;
                if literal != 0 {
                    for offset in 0..64 {
                        let position = bit + offset;
                        if position >= self.bit_size {
                            break;
                        }
                        if literal >> offset & 1 == 1 {
                            out.insert(position);
                        }
                    }
                }
                bit = bit.checked_add(64).ok_or(Stop)?;
            }
        }
        Ok(out)
    }
}
