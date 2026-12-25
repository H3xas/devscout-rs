//! Git's origin listing is the only configuration parser used by input capture.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Origin {
    File(PathBuf),
    Environment,
}

#[derive(Debug)]
pub(super) struct Item {
    pub(super) origin: Origin,
    pub(super) key: String,
    pub(super) value: Option<Vec<u8>>,
}

pub(super) fn parse(bytes: &[u8], root: &Path, command_env: bool) -> Option<Vec<Item>> {
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    let mut parts = bytes.strip_suffix(b"\0")?.split(|b| *b == 0);
    let mut out = Vec::new();
    while let Some(origin) = parts.next() {
        let data = parts.next()?;
        let origin = if let Some(path) = origin.strip_prefix(b"file:") {
            if path.is_empty() {
                return None;
            }
            Origin::File(root.join(OsStr::from_bytes(path)))
        } else if origin == b"command line:" && command_env {
            Origin::Environment
        } else {
            return None;
        };
        let at = data.iter().position(|b| *b == b'\n');
        let (key, value) = at.map_or((data, None), |at| {
            (&data[..at], Some(data[at + 1..].to_vec()))
        });
        let key = std::str::from_utf8(key).ok()?.to_owned();
        if key.is_empty() || key.bytes().any(|b| b.is_ascii_control()) || !key.contains('.') {
            return None;
        }
        out.push(Item { origin, key, value });
    }
    Some(out)
}

pub(super) fn expand(
    value: &[u8],
    base: Option<&Path>,
    home: Option<&OsStr>,
    prefix: &Path,
) -> Option<PathBuf> {
    if value.contains(&0) || value.is_empty() {
        return None;
    }
    if let Some(rest) = value.strip_prefix(b"~/") {
        return Some(PathBuf::from(home?).join(OsStr::from_bytes(rest)));
    }
    if value.starts_with(b"~") {
        return None;
    }
    if let Some(rest) = value.strip_prefix(b"%(prefix)/") {
        return Some(prefix.join(OsStr::from_bytes(rest)));
    }
    let path = PathBuf::from(OsString::from_vec(value.to_vec()));
    if path.is_absolute() {
        Some(path)
    } else {
        Some(base?.join(path))
    }
}
