//! Exact repository-relative source identities and their storage boundary.

#[cfg(unix)]
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

const TAG: &str = "\0unix:";
pub(crate) const INVALID_ENCODING: &str = "invalid repository-relative path encoding";

/// A canonical nonempty source path, ordered by its native bytes.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct RepoPath(Vec<u8>);

impl RepoPath {
    /// Validates native relative components without normalizing identities.
    pub fn from_bytes(bytes: &[u8]) -> io::Result<Self> {
        validate_bytes(bytes)?;
        Ok(Self(bytes.to_vec()))
    }

    /// Validates an artifact key, including the canonical encoding choice.
    pub fn from_key(key: &str) -> io::Result<Self> {
        if !key.contains('\0') {
            return Self::from_bytes(key.as_bytes());
        }
        let hex = key.strip_prefix(TAG).ok_or_else(invalid)?;
        if hex.len() % 2 != 0
            || !hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid());
        }
        let bytes: Vec<u8> = hex
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| digit(pair[0]) * 16 + digit(pair[1]))
            .collect();
        if std::str::from_utf8(&bytes).is_ok() {
            return Err(invalid());
        }
        Self::from_bytes(&bytes)
    }

    /// Captures a path already contained by the repository root.
    pub fn relative_to(root: &Path, path: &Path) -> io::Result<Self> {
        let root = crate::repo::resolve_path(root);
        let path = crate::repo::resolve_path(path);
        let rel = path.strip_prefix(&root).map_err(|_| invalid())?;
        #[cfg(unix)]
        {
            Self::from_bytes(rel.as_os_str().as_encoded_bytes())
        }
        #[cfg(not(unix))]
        {
            let text = rel.to_str().ok_or_else(invalid)?;
            windows_relative_path(text)
        }
    }

    /// The stable artifact key; literal UTF-8 spellings keep their identity.
    #[must_use]
    pub fn key(&self) -> String {
        match std::str::from_utf8(&self.0) {
            Ok(text) => text.to_string(),
            Err(_) => format!("{TAG}{}", self.hex()),
        }
    }

    /// The native bytes, never a human label.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// The exact UTF-8 view, when the native path has one.
    pub(crate) fn utf8(&self) -> Option<&str> {
        std::str::from_utf8(&self.0).ok()
    }

    /// The final component's UTF-8 view, independent of its parent directories.
    pub(crate) fn file_name_utf8(&self) -> Option<&str> {
        std::str::from_utf8(self.0.rsplit(|byte| *byte == b'/').next()?).ok()
    }

    /// Exact slash-delimited components.
    pub fn components(&self) -> impl Iterator<Item = &[u8]> {
        self.0.split(|b| *b == b'/')
    }

    /// The native path to open under a UTF-8 repository root.
    pub fn under(&self, root: &Path) -> io::Result<PathBuf> {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            Ok(root.join(OsString::from_vec(self.0.clone())))
        }
        #[cfg(not(unix))]
        {
            let text = std::str::from_utf8(&self.0).map_err(|_| invalid())?;
            Ok(root.join(text))
        }
    }

    /// The ASCII source extension, excluding the leading dot.
    #[must_use]
    pub fn extension(&self) -> &str {
        let name = self.0.rsplit(|b| *b == b'/').next().unwrap_or_default();
        name.iter()
            .rposition(|b| *b == b'.')
            .and_then(|i| std::str::from_utf8(&name[i + 1..]).ok())
            .unwrap_or("")
    }

    /// Matches application settings for manifest purposes on native basename bytes.
    pub(crate) fn is_manifest_settings_file(&self) -> bool {
        self.has_settings_basename(<[u8]>::eq_ignore_ascii_case)
    }

    fn has_settings_basename(&self, equal: impl Fn(&[u8], &[u8]) -> bool) -> bool {
        let name = self.0.rsplit(|b| *b == b'/').next().unwrap_or_default();
        let Some(extension_start) = name.len().checked_sub(b".json".len()) else {
            return false;
        };
        let (stem, extension) = name.split_at(extension_start);
        let Some((prefix, profile)) = stem.split_at_checked(b"appsettings".len()) else {
            return false;
        };
        equal(prefix, b"appsettings")
            && equal(extension, b".json")
            && matches!(profile, [] | [b'.', _, ..])
    }

    /// Whether this path is inside one configured UTF-8 component scope.
    #[must_use]
    pub fn in_scope(&self, scope: &str) -> bool {
        scope == "."
            || self.0 == scope.as_bytes()
            || self
                .0
                .strip_prefix(scope.as_bytes())
                .is_some_and(|tail| tail.starts_with(b"/"))
    }

    /// Public filename bytes as lowercase hexadecimal.
    #[must_use]
    pub fn hex(&self) -> String {
        let mut out = String::with_capacity(self.0.len() * 2);
        for b in &self.0 {
            use std::fmt::Write;
            write!(out, "{b:02x}").expect("writing a String cannot fail");
        }
        out
    }
}

/// Tests a source suffix on native bytes.
#[must_use]
pub(crate) fn has_suffix(key: &str, suffix: &str) -> bool {
    RepoPath::from_key(key).is_ok_and(|p| p.bytes().ends_with(suffix.as_bytes()))
}

/// A source's ASCII extension for grammar dispatch.
#[must_use]
pub(crate) fn extension(key: &str) -> String {
    RepoPath::from_key(key).map_or_else(|_| String::new(), |p| p.extension().to_string())
}

/// A validated directory identity, with an explicit repository-root variant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum RepoDir {
    /// The repository root has no stored source-file identity.
    Root,
    /// A nonempty descendant directory.
    Descendant(RepoPath),
}

impl RepoDir {
    /// Reads the internal directory representation.
    pub fn from_key(key: &str) -> io::Result<Self> {
        if key.is_empty() {
            Ok(Self::Root)
        } else {
            RepoPath::from_key(key).map(Self::Descendant)
        }
    }

    /// The internal root spelling or a canonical descendant key.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Root => String::new(),
            Self::Descendant(path) => path.key(),
        }
    }

    /// Resolves existing written relative-path rules without escaping the root.
    pub fn join(&self, relative: &str) -> io::Result<Self> {
        if relative.contains('\0') {
            return Err(invalid());
        }
        let mut bytes = match self {
            Self::Root => Vec::new(),
            Self::Descendant(path) => path.0.clone(),
        };
        for component in relative.as_bytes().split(|b| *b == b'/') {
            match component {
                b"" | b"." => {}
                b".." => {
                    if bytes.is_empty() {
                        return Err(invalid());
                    }
                    bytes.truncate(bytes.iter().rposition(|b| *b == b'/').unwrap_or(0));
                }
                _ => {
                    if !bytes.is_empty() {
                        bytes.push(b'/');
                    }
                    bytes.extend_from_slice(component);
                }
            }
        }
        if bytes.is_empty() {
            Ok(Self::Root)
        } else {
            RepoPath::from_bytes(&bytes).map(Self::Descendant)
        }
    }
}

/// The exact parent directory of a source or descendant directory.
pub(crate) fn parent_key(key: &str) -> io::Result<String> {
    let path = RepoPath::from_key(key)?;
    match path.0.iter().rposition(|b| *b == b'/') {
        None => Ok(String::new()),
        Some(i) => Ok(RepoPath::from_bytes(&path.0[..i])?.key()),
    }
}

/// Joins a known relative resolver spelling to an internal directory key.
pub(crate) fn join_key(base: &str, relative: &str) -> Option<String> {
    RepoDir::from_key(base)
        .ok()?
        .join(relative)
        .ok()
        .map(|dir| dir.key())
}

/// Appends a literal suffix to the native final component.
pub(crate) fn append_suffix(key: &str, suffix: &str) -> Option<String> {
    let mut path = RepoPath::from_key(key).ok()?;
    path.0.extend_from_slice(suffix.as_bytes());
    RepoPath::from_bytes(&path.0).ok().map(|p| p.key())
}

/// Removes a native suffix while preserving the complete path identity.
pub(crate) fn strip_suffix(key: &str, suffix: &str) -> Option<String> {
    let path = RepoPath::from_key(key).ok()?;
    RepoPath::from_bytes(path.0.strip_suffix(suffix.as_bytes())?)
        .ok()
        .map(|p| p.key())
}

/// Deserializes a source key only after validating its native identity.
pub(crate) fn deserialize_key<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<String, D::Error> {
    use serde::Deserialize;
    let key = String::deserialize(reader)?;
    validate_key(&key).map_err(serde::de::Error::custom)?;
    Ok(key)
}

/// Checks the path portion of an internally file-derived identifier.
pub(crate) fn validate_identifier(id: &str) -> io::Result<()> {
    if id.contains('\0') {
        let (file, symbol) = id.split_once('#').ok_or_else(invalid)?;
        if symbol.contains('\0') {
            return Err(invalid());
        }
        RepoPath::from_key(file)?;
    }
    Ok(())
}

/// Deserializes a language or file-derived identifier without accepting corrupt tags.
pub(crate) fn deserialize_identifier<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<String, D::Error> {
    use serde::Deserialize;
    let id = String::deserialize(reader)?;
    validate_identifier(&id).map_err(serde::de::Error::custom)?;
    Ok(id)
}

/// A path for one line of text output, with its control characters escaped.
#[must_use]
pub(crate) fn human_path(key: &str) -> String {
    crate::printable::inline(&search_path(key)).into_owned()
}

/// The path text a search compares with: UTF-8 paths retain their spelling,
/// other paths are an explicit byte literal.
#[must_use]
pub(crate) fn search_path(key: &str) -> String {
    let Ok(path) = RepoPath::from_key(key) else {
        return key.to_string();
    };
    if let Ok(text) = std::str::from_utf8(path.bytes()) {
        return text.to_string();
    }
    let mut out = String::from("unix-bytes b\"");
    for byte in path.bytes() {
        match byte {
            b'\\' => out.push_str("\\\\"),
            b'"' => out.push_str("\\\""),
            0x20..=0x7e => out.push(char::from(*byte)),
            _ => {
                use std::fmt::Write;
                write!(out, "\\x{byte:02x}").expect("String write");
            }
        }
    }
    out.push('"');
    out
}

/// Displays file-derived identifiers without exposing their internal key.
#[must_use]
pub(crate) fn human_identifier(id: &str) -> String {
    if id.starts_with(TAG) {
        if let Some((file, symbol)) = id.split_once('#') {
            return format!("{}#{}", human_path(file), crate::printable::inline(symbol));
        }
        return human_path(id);
    }
    crate::printable::inline(id).into_owned()
}

/// Opens an internal directory key, including the explicit repository root.
pub(crate) fn directory_path(root: &Path, key: &str) -> io::Result<PathBuf> {
    match RepoDir::from_key(key)? {
        RepoDir::Root => Ok(root.to_path_buf()),
        RepoDir::Descendant(path) => path.under(root),
    }
}

/// Matches the exact spelling used by transport inventory discovery.
pub(crate) fn is_settings_file(rel: &str) -> bool {
    RepoPath::from_key(rel).is_ok_and(|path| path.has_settings_basename(|a, b| a == b))
}

/// Matches a manifest path key without changing the path's case or encoding.
pub(crate) fn is_manifest_settings_file(rel: &str) -> bool {
    RepoPath::from_key(rel).is_ok_and(|path| path.is_manifest_settings_file())
}

/// Tests an exact native final component.
#[must_use]
pub(crate) fn has_name(key: &str, name: &str) -> bool {
    RepoPath::from_key(key)
        .is_ok_and(|path| path.0.rsplit(|b| *b == b'/').next() == Some(name.as_bytes()))
}

/// Serializes source maps in native byte order while keeping their string wire keys.
pub(crate) fn serialize_source_map<S: serde::Serializer, V: serde::Serialize>(
    files: &std::collections::BTreeMap<String, V>,
    writer: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeMap;
    let mut entries = files
        .iter()
        .map(|(key, value)| RepoPath::from_key(key).map(|path| (path, key, value)))
        .collect::<io::Result<Vec<_>>>()
        .map_err(serde::ser::Error::custom)?;
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut map = writer.serialize_map(Some(entries.len()))?;
    for (_, key, value) in entries {
        map.serialize_entry(key, value)?;
    }
    map.end()
}

/// The native descendant suffix below an internal directory identity.
pub(crate) fn relative_key(key: &str, directory: &str) -> Option<String> {
    let path = RepoPath::from_key(key).ok()?;
    let RepoDir::Descendant(dir) = RepoDir::from_key(directory).ok()? else {
        return Some(path.key());
    };
    let tail = path.bytes().strip_prefix(dir.bytes())?.strip_prefix(b"/")?;
    RepoPath::from_bytes(tail).ok().map(|path| path.key())
}

/// Joins two validated identities, preserving native descendant bytes.
pub(crate) fn join_path_keys(directory: &str, relative: &str) -> Option<String> {
    let dir = RepoDir::from_key(directory).ok()?;
    let path = RepoPath::from_key(relative).ok()?;
    let mut bytes = match dir {
        RepoDir::Root => Vec::new(),
        RepoDir::Descendant(dir) => dir.0,
    };
    if !bytes.is_empty() {
        bytes.push(b'/');
    }
    bytes.extend_from_slice(path.bytes());
    RepoPath::from_bytes(&bytes).ok().map(|path| path.key())
}

/// Validates an optional source identity when deserializing an artifact.
pub(crate) fn deserialize_optional_key<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<Option<String>, D::Error> {
    use serde::Deserialize;
    let value = Option::<String>::deserialize(reader)?;
    if let Some(key) = &value {
        validate_key(key).map_err(serde::de::Error::custom)?;
    }
    Ok(value)
}

/// Validates a list of language or file-derived identifiers.
pub(crate) fn deserialize_identifiers<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<Vec<String>, D::Error> {
    use serde::Deserialize;
    let values = Vec::<String>::deserialize(reader)?;
    for value in &values {
        validate_identifier(value).map_err(serde::de::Error::custom)?;
    }
    Ok(values)
}

/// Resolves an existing UTF-8 scope spelling to its canonical relative directory.
pub(crate) fn normalize_scope(root: &Path, scope: &str) -> io::Result<String> {
    if scope.is_empty() || scope.contains('\0') {
        return Err(invalid());
    }
    let root = crate::repo::resolve_path(root);
    let path = crate::repo::resolve_path(&root.join(scope));
    if path == root {
        return Ok(".".to_string());
    }
    RepoPath::relative_to(&root, &path).map(|path| path.key())
}

pub(crate) fn validate_key(key: &str) -> io::Result<()> {
    if key.contains('\0') {
        RepoPath::from_key(key).map(|_| ())
    } else {
        validate_bytes(key.as_bytes())
    }
}

fn validate_bytes(bytes: &[u8]) -> io::Result<()> {
    #[cfg(not(unix))]
    validate_windows_bytes(bytes)?;

    validate_components(bytes)
}

fn validate_components(bytes: &[u8]) -> io::Result<()> {
    if bytes.is_empty()
        || bytes.contains(&0)
        || bytes
            .split(|b| *b == b'/')
            .any(|p| p.is_empty() || p == b"." || p == b"..")
    {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(any(not(unix), test))]
fn validate_windows_bytes(bytes: &[u8]) -> io::Result<()> {
    let path = std::str::from_utf8(bytes).map_err(|_| invalid())?;
    if path.contains('\\') || matches!(bytes, [drive, b':', ..] if drive.is_ascii_alphabetic()) {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(any(not(unix), test))]
fn windows_relative_path(text: &str) -> io::Result<RepoPath> {
    let key = text.replace('\\', "/").into_bytes();
    validate_windows_bytes(&key)?;
    validate_components(&key)?;
    Ok(RepoPath(key))
}

/// Orders validated source keys by native identity.
pub(crate) fn cmp_keys(left: &str, right: &str) -> std::cmp::Ordering {
    match (RepoPath::from_key(left), RepoPath::from_key(right)) {
        (Ok(left), Ok(right)) => left.cmp(&right),
        _ => left.cmp(right),
    }
}

fn digit(byte: u8) -> u8 {
    if byte <= b'9' {
        byte - b'0'
    } else {
        byte - b'a' + 10
    }
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, INVALID_ENCODING)
}

/// Opens only validated source identities, never display text.
pub(crate) fn source_path(root: &Path, key: &str) -> io::Result<PathBuf> {
    RepoPath::from_key(key)?.under(root)
}

/// The bytes of a regular file, also through a link. Anything else is refused
/// before it is opened, because a pipe or a device can block without an end.
pub(crate) fn read_regular(path: &Path) -> io::Result<Vec<u8>> {
    if std::fs::metadata(path)?.is_file() {
        std::fs::read(path)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ))
    }
}

#[cfg(test)]
mod tests;
