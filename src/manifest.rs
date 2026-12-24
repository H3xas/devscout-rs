// Nav manifest read/write, `find` token scoring, `scope_for`, and the crate's
// one `git` shell-out (`git_head`).
//
// The manifest is completely schema-agnostic: read and write are JSON parse /
// pretty-print with a path in front, nothing more. A manifest can carry unknown
// top-level fields, and a read must round-trip them unchanged -- a fixed-schema
// struct would silently drop them. So the manifest body here is `Value`, a small
// ordered-JSON tree (below) that is Serialize/Deserialize via serde_json's
// Deserializer / Serializer traits but keeps object-key insertion order in a
// `Vec` instead of the default `Value`'s (unordered, `BTreeMap`-backed without
// the `preserve_order` cargo feature) map type. Order is not cosmetic:
// `find_in_manifest`'s pools sort by tokens matched, then inbound-edge count,
// so full ties resolve by manifest on-disk key order -- see
// `find_in_manifest_detailed`'s doc comment for the full chain.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};

use crate::layout::MANIFEST_FILE;
use crate::repo::{entry_for, scout_dir, RegistryEntry, RegistryError};

// ---------------------------------------------------------------------------
// Ordered JSON value -- the manifest's actual "schema" (i.e. none). Numbers
// delegate to `serde_json::Number` so integer-vs-float formatting is preserved
// (mtime values are always integers in practice; the general case is handled
// anyway since nothing here assumes otherwise). Objects are
// `Vec<(String, Value)>`, not a map, so read-then-write and read-then-score
// both preserve on-disk key order without relying on any HashMap/BTreeMap
// iteration order.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
/// Represents `Value`.
pub enum Value {
    /// Represents `Null`.
    Null,
    /// Represents `Bool`.
    Bool(bool),
    /// Represents `Number`.
    Number(serde_json::Number),
    /// Represents `String`.
    String(String),
    /// Represents `Array`.
    Array(Vec<Value>),
    /// Represents `Object`.
    Object(Vec<(String, Value)>),
}

impl Value {
    /// Creates an object from string keys and values.
    pub fn object(entries: Vec<(&str, Value)>) -> Value {
        Value::Object(
            entries
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        )
    }

    /// Creates a string value.
    pub fn string(s: impl Into<String>) -> Value {
        Value::String(s.into())
    }

    /// Creates an array value.
    pub fn array(items: Vec<Value>) -> Value {
        Value::Array(items)
    }

    /// Creates a numeric value.
    pub fn number(n: impl Into<serde_json::Number>) -> Value {
        Value::Number(n.into())
    }

    /// Value for `key`, or `None` -- a missing key, or `self` not being an
    /// object at all. Reading a field off a non-object is `None`, not an error.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_object()?
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// Returns the object entries, or `None` for another value variant.
    pub fn as_object(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Object(entries) => Some(entries.as_slice()),
            _ => None,
        }
    }

    /// `Some` only for the `String` variant -- deliberately does NOT coerce
    /// numbers or bools to text. `find_in_manifest`'s `hay` build and its
    /// `source` default both rely on this narrower behavior; a non-string
    /// `purpose`/`source` (not produced by any real manifest writer) is simply
    /// treated as absent.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ValueVisitor;

        impl<'de> Visitor<'de> for ValueVisitor {
            type Value = Value;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON value")
            }

            fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
                Ok(Value::Bool(v))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
                Ok(Value::Number(v.into()))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
                Ok(Value::Number(v.into()))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
                Ok(Value::Number(
                    serde_json::Number::from_f64(v).unwrap_or_else(|| 0.into()),
                ))
            }
            fn visit_str<E>(self, v: &str) -> Result<Value, E> {
                Ok(Value::String(v.to_owned()))
            }
            fn visit_string<E>(self, v: String) -> Result<Value, E> {
                Ok(Value::String(v))
            }
            fn visit_unit<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }
            fn visit_none<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }
            fn visit_some<D2>(self, deserializer: D2) -> Result<Value, D2::Error>
            where
                D2: Deserializer<'de>,
            {
                Value::deserialize(deserializer)
            }
            fn visit_seq<A>(self, mut seq: A) -> Result<Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element()? {
                    items.push(item);
                }
                Ok(Value::Array(items))
            }
            // Document order, not sorted: `MapAccess::next_entry` yields
            // entries in the order serde_json's Deserializer encounters
            // them in the source text, independent of what `Value`'s OWN
            // (BTreeMap-backed) object type would have done -- we never
            // construct that type, we build this `Vec` instead.
            fn visit_map<A>(self, mut map: A) -> Result<Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut entries = Vec::new();
                while let Some((k, v)) = map.next_entry::<String, Value>()? {
                    entries.push((k, v));
                }
                Ok(Value::Object(entries))
            }
        }

        deserializer.deserialize_any(ValueVisitor)
    }
}

impl Serialize for Value {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Value::Null => serializer.serialize_unit(),
            Value::Bool(b) => serializer.serialize_bool(*b),
            Value::Number(n) => n.serialize(serializer),
            Value::String(s) => serializer.serialize_str(s),
            Value::Array(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(item)?;
                }
                seq.end()
            }
            // Iterates the `Vec` in stored order -- this, not any property
            // of `serde_json`'s formatter, is what makes output key order
            // match input key order end to end.
            Value::Object(entries) => {
                let mut map = serializer.serialize_map(Some(entries.len()))?;
                for (k, v) in entries {
                    map.serialize_entry(k, v)?;
                }
                map.end()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Manifest path resolution.
// ---------------------------------------------------------------------------

fn manifest_path(root: &Path) -> io::Result<PathBuf> {
    Ok(crate::index_store::directory(root)?.join(MANIFEST_FILE))
}

/// The manifest path of a regular non-Git initialized root.
pub fn legacy_manifest_path(root: &Path) -> PathBuf {
    scout_dir(root).join(MANIFEST_FILE)
}

// ---------------------------------------------------------------------------
// Errors -- a corrupt manifest file surfaces as `Result::Err` from
// `read_manifest`, and a corrupt registry surfaces from `scope_for` (propagated
// from `entry_for`) -- the same error-return discipline repo.rs uses for
// `RegistryError`.
// ---------------------------------------------------------------------------

#[derive(Debug)]
/// Represents `ManifestError`.
pub enum ManifestError {
    /// The manifest file could not be read (permission, or the file vanishing
    /// in a race after the existence check -- the same "safer, not narrower"
    /// TOCTOU behavior documented on `repo::git_dir_for`).
    Io {
        /// The manifest path.
        path: PathBuf,
        /// The I/O error text.
        detail: String,
    },
    /// The manifest file is present but not valid JSON.
    InvalidJson {
        /// The manifest path.
        path: PathBuf,
        /// The JSON parsing error text.
        detail: String,
    },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::Io { path, detail } => {
                write!(
                    f,
                    "failed to read manifest at {}: {detail}",
                    crate::printable::path(path)
                )
            }
            ManifestError::InvalidJson { path, detail } => {
                write!(
                    f,
                    "manifest at {} is not valid JSON: {detail}",
                    crate::printable::path(path)
                )
            }
        }
    }
}

impl std::error::Error for ManifestError {}

fn read_json_value(path: &Path) -> Result<Value, ManifestError> {
    let text = fs::read_to_string(path).map_err(|e| ManifestError::Io {
        path: path.to_path_buf(),
        detail: e.to_string(),
    })?;
    serde_json::from_str::<Value>(&text).map_err(|e| ManifestError::InvalidJson {
        path: path.to_path_buf(),
        detail: e.to_string(),
    })
}

mod paths;
pub use paths::{has_current_paths, PATH_ENCODING};
pub(crate) use paths::{notice_retired_manifests, read_manifest_for_map};

pub(crate) const SETTINGS_PURPOSE: &str = "Application settings";
const GENERATED_SOURCE: &str = "heuristic";

pub(crate) fn normalize_settings_entry(path: &str, entry: &mut Value) {
    if !crate::repo_path::is_manifest_settings_file(path) {
        return;
    }
    let Value::Object(fields) = entry else {
        *entry = Value::object(vec![
            ("purpose", Value::string(SETTINGS_PURPOSE)),
            ("source", Value::string(GENERATED_SOURCE)),
        ]);
        return;
    };
    for (name, text) in [("purpose", SETTINGS_PURPOSE), ("source", GENERATED_SOURCE)] {
        let mut present = false;
        for (_, value) in fields.iter_mut().filter(|(field, _)| field == name) {
            *value = Value::string(text);
            present = true;
        }
        if !present {
            fields.push((name.to_string(), Value::string(text)));
        }
    }
}

fn effective_purpose<'a>(path: &str, entry: &'a Value) -> (Option<&'a str>, &'a str) {
    if crate::repo_path::is_manifest_settings_file(path) {
        return (Some(SETTINGS_PURPOSE), GENERATED_SOURCE);
    }
    let purpose = entry.get("purpose").and_then(Value::as_str);
    let source = entry
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or(GENERATED_SOURCE);
    (purpose, source)
}

/// Reads the selected manifest. Absence means unmapped.
pub fn read_manifest(root: &Path) -> Result<Option<Value>, ManifestError> {
    #[cfg(test)]
    tests::READS.with(|reads| reads.set(reads.get() + 1));
    let path = manifest_path(root).map_err(|e| ManifestError::Io {
        path: root.to_path_buf(),
        detail: e.to_string(),
    })?;
    read_manifest_at(&path)
}

fn read_manifest_at(path: &Path) -> Result<Option<Value>, ManifestError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => read_json_value(path).map(Some),
        Ok(_) => Err(ManifestError::Io {
            path: path.to_path_buf(),
            detail: "expected a regular manifest file".into(),
        }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ManifestError::Io {
            path: path.to_path_buf(),
            detail: e.to_string(),
        }),
    }
}

/// Creates the manifest's parent directory, then writes `value` as 2-space
/// pretty-printed JSON (`serde_json::to_string_pretty`). The write goes through
/// the crate's exclusive writer, so a reader racing a writer never observes a
/// half-written `manifest.json`.
pub fn write_manifest(root: &Path, value: &Value) -> io::Result<()> {
    let json = manifest_json(value)?;
    write_manifest_json(root, &json)
}

pub(crate) fn manifest_json(value: &Value) -> io::Result<String> {
    serde_json::to_string_pretty(value).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub(crate) fn write_manifest_json(root: &Path, json: &str) -> io::Result<()> {
    let path = manifest_path(root)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    crate::atomic_file::replace(&path, json.as_bytes())
}

// ---------------------------------------------------------------------------
// `find` scoring.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
/// Represents `FindHit`.
pub struct FindHit {
    /// The path value.
    pub path: String,
    /// The entry's `purpose`, passed through as-is and NOT defaulted the way
    /// `source` is. `None` when the key is absent; an explicit JSON `null`
    /// purpose also collapses to `None` (not produced by any real manifest
    /// writer).
    pub purpose: Option<String>,
    /// The entry's `source`, defaulting to `"heuristic"` -- always resolved,
    /// never absent in the output (an absent key and an explicit `null` both
    /// default to `"heuristic"`).
    pub source: String,
}

#[derive(Debug)]
/// Represents `FindError`.
pub enum FindError {
    /// Represents `Manifest`.
    Manifest(ManifestError),
    /// The manifest has no object-valued `entries` field -- the realistic case
    /// being a manifest missing its `entries` key entirely. A non-object
    /// `entries` (e.g. a string or array), which no real manifest writer
    /// produces, collapses to this same error rather than being silently scored
    /// as zero entries.
    EntriesNotObject,
    /// The source identities require a rebuild or have invalid encodings.
    InvalidPathEncoding,
}

impl From<ManifestError> for FindError {
    fn from(e: ManifestError) -> Self {
        FindError::Manifest(e)
    }
}

impl fmt::Display for FindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FindError::InvalidPathEncoding => write!(
                f,
                "invalid repository-relative path encoding; rebuild the index"
            ),
            FindError::Manifest(e) => write!(f, "{e}"),
            FindError::EntriesNotObject => write!(f, "manifest has no \"entries\" object"),
        }
    }
}

impl std::error::Error for FindError {}

struct Scored {
    path: String,
    purpose: Option<String>,
    source: String,
    hits: usize,
    /// The entry's file's precise inbound-edge count, from the ranking map the
    /// caller passes (see `query::file_inbound_counts` for what feeds it). A
    /// caller without a graph passes an empty map, so every entry reads 0 and
    /// the sort below degrades to today's order.
    inbound: usize,
}

/// AND across whitespace-split, lowercased tokens over `path + ' ' + purpose`;
/// else ANY-token matches, best hit first. Every inbound-edge count reads 0,
/// see `find_in_manifest_detailed`.
pub fn find_in_manifest(root: &Path, query: &str) -> Result<Vec<FindHit>, FindError> {
    Ok(find_in_manifest_detailed(root, query, &HashMap::new())?.hits)
}

/// `find_in_manifest_detailed`'s return shape: the hits plus which pool
/// answered.
pub struct FindResult {
    /// The hits value.
    pub hits: Vec<FindHit>,
    /// The fallback value.
    pub fallback: bool,
}

/// Same search as `find_in_manifest`, plus WHICH pool answered: `fallback: true`
/// means no entry matched every token and the OR pool is speaking. The CLI caps
/// the two pools differently (`cmd_find`); the flat `find_in_manifest` stays for
/// callers that only want hits.
///
/// Ranking, applied to WHICHEVER pool answers and BEFORE either cap: by tokens
/// matched descending, then by the entry's file's inbound-edge count
/// (`inbound`) descending. No third sort key -- `sort_by` is documented stable,
/// so a full tie keeps the manifest's on-disk key order, which is already
/// deterministic (see the module header). In the AND pool the primary key is
/// constant by construction (every entry there matched every token), so the
/// inbound tie-break does all the ranking work; in the OR pool it breaks the
/// hit-count ties the old sort left in manifest order. An empty `inbound` map
/// (no graph available) reads 0 everywhere and returns today's order byte for
/// byte.
///
/// Tie stability of the input order itself: `scored` is built by iterating
/// `entries` -- this module's ordered `Value::Object` `Vec`, populated by
/// `Value`'s `Deserialize` impl above in exactly the JSON text's key order (see
/// its `visit_map` doc comment) -- via a single `.map()` that does not reorder.
/// So JSON text order flows through to `scored` order and, because the sort
/// preserves ties, to pool order.
///
/// Returns `Ok(FindResult{..})` with no hits for no manifest or no tokens;
/// `Err` on a corrupt manifest file or a missing `entries`.
pub fn find_in_manifest_detailed(
    root: &Path,
    query: &str,
    inbound: &HashMap<String, usize>,
) -> Result<FindResult, FindError> {
    find_in(read_manifest(root)?.as_ref(), query, inbound)
}

/// [`find_in_manifest_detailed`] over a manifest that the caller already read.
pub(crate) fn find_in(
    manifest: Option<&Value>,
    query: &str,
    inbound: &HashMap<String, usize>,
) -> Result<FindResult, FindError> {
    let tokens: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(String::from)
        .collect();
    let Some(manifest) = manifest.filter(|_| !tokens.is_empty()) else {
        return Ok(FindResult {
            hits: Vec::new(),
            fallback: false,
        });
    };

    let entries = manifest
        .get("entries")
        .and_then(Value::as_object)
        .ok_or(FindError::EntriesNotObject)?;

    if !has_current_paths(manifest) {
        return Err(FindError::InvalidPathEncoding);
    }

    let scored: Vec<Scored> = entries
        .iter()
        .map(|(path, e)| {
            let (purpose, source) = effective_purpose(path, e);
            let hay = format!(
                "{} {}",
                crate::repo_path::search_path(path),
                purpose.unwrap_or("")
            )
            .to_lowercase();
            let hits = tokens.iter().filter(|t| hay.contains(t.as_str())).count();
            Scored {
                path: path.clone(),
                purpose: purpose.map(String::from),
                source: source.to_string(),
                hits,
                inbound: inbound.get(path).copied().unwrap_or(0),
            }
        })
        .collect();

    let full: Vec<&Scored> = scored.iter().filter(|s| s.hits == tokens.len()).collect();
    let fallback = full.is_empty();
    let mut pool: Vec<&Scored> = if !full.is_empty() {
        full
    } else {
        scored.iter().filter(|s| s.hits > 0).collect()
    };
    // Both pools rank identically: tokens first, inbound second, stability
    // third. One comparator, applied once, keeps that rule in exactly one place.
    pool.sort_by(|a, b| b.hits.cmp(&a.hits).then_with(|| b.inbound.cmp(&a.inbound)));

    let hits = pool
        .into_iter()
        .map(|s| FindHit {
            path: s.path.clone(),
            purpose: s.purpose.clone(),
            source: s.source.clone(),
        })
        .collect();
    Ok(FindResult { hits, fallback })
}

// ---------------------------------------------------------------------------
// `git_head` -- the crate's ONE `git` shell-out that lives in this module (see
// repo.rs's header comment: its git helpers never shell out).
// ---------------------------------------------------------------------------

/// The repo's `HEAD` commit via `git -C <root> rev-parse HEAD`, trimmed. `None`
/// on any failure (spawn failure, non-zero exit, e.g. no commits yet or not a
/// repo).
pub fn git_head(root: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(crate::repo::git_path(root).as_os_str())
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    Some(stdout.trim().to_string())
}

// ---------------------------------------------------------------------------
// `scope_for`.
// ---------------------------------------------------------------------------

/// The directory scope for `root`: explicit dirs win if non-empty; else the
/// registry entry's `scope` if non-empty; else `["."]`. A corrupt registry
/// surfaces as `Err`, propagated straight from `repo::entry_for`.
pub fn scope_for(
    root: &Path,
    explicit_dirs: Option<&[String]>,
) -> Result<Vec<String>, RegistryError> {
    if let Some(dirs) = explicit_dirs {
        if !dirs.is_empty() {
            return Ok(dirs.to_vec());
        }
    }
    let entry: Option<RegistryEntry> = entry_for(root)?;
    if let Some(e) = entry {
        if !e.scope.is_empty() {
            return Ok(e.scope);
        }
    }
    Ok(vec![".".to_string()])
}

// ---------------------------------------------------------------------------
// Unit tests -- pure-function / single-process coverage (Value ser/de, path
// resolution on plain non-git dirs, write+read round trip, find_in_manifest
// scoring logic, scope_for). Ordering, byte-identical write, and git_head
// against a real repo are covered in the integration suite.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod atomic_write_tests;

#[cfg(test)]
mod test_support;

#[cfg(test)]
pub(crate) mod tests;
