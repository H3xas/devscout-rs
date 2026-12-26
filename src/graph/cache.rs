use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::fragment_types::{AnyFragment, FragHandlerRegistration, FragPublish, FragRegistration};
use super::ordered::OrderedMap;
use super::paths::{atomic_write_json, fragments_cache_path, fragments_index_path};
use super::rebuild::GraphFile;

#[cfg_attr(not(test), derive(Clone))]
#[derive(Debug, PartialEq, Serialize, Deserialize)]
/// Represents `FragmentCacheEntry`.
pub struct FragmentCacheEntry {
    /// The mtime value.
    pub mtime: i64,
    /// The fragment value.
    pub fragment: AnyFragment,
}

#[cfg(test)]
impl Clone for FragmentCacheEntry {
    fn clone(&self) -> Self {
        FRAGMENT_CLONES.with(|count| count.set(count.get() + 1));
        Self {
            mtime: self.mtime,
            fragment: self.fragment.clone(),
        }
    }
}

#[cfg(test)]
thread_local! {
    static FRAGMENT_CLONES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// The cache generation's file shape: the entries plus the worktree that wrote
// them. The owner rides inside the payload rather than in the file name so a
// reader can tell "someone else's cache" from "no cache" in one parse, and so
// nothing needs to be renamed when a worktree takes the cache over.
//
// The payload stamp is required, so a pair an earlier build of the same
// generation wrote in another shape fails to parse. The index is what reuse
// planning trusts, and an index that still parsed would keep fragments the
// rebuild then cannot read: their files would drop out of the graph, and the
// old cache would stay on disk unreplaced.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct OwnerStamped<T> {
    payload: u32,
    build_identity: String,
    #[serde(deserialize_with = "Option::deserialize")]
    owner: Option<String>,
    entries: T,
    // Only the index has it: the digest of the graph file that the same rebuild
    // wrote. Another release can replace the graph and leave this pair as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    graph_sha256: Option<String>,
}

/// The fragment payload's form within the current generation; it changes when
/// the cached shape changes without a generation move.
pub(super) const PAYLOAD_FORM: u32 = 2;

impl<T> OwnerStamped<T> {
    fn of(root: &Path, entries: T) -> Self {
        OwnerStamped {
            payload: PAYLOAD_FORM,
            build_identity: env!("FRAGMENT_BUILD_IDENTITY").to_owned(),
            owner: owning_worktree(root),
            entries,
            graph_sha256: None,
        }
    }
}

fn parse_stamped<V: serde::de::DeserializeOwned>(
    text: &str,
) -> Option<OwnerStamped<OrderedMap<V>>> {
    serde_json::from_str::<OwnerStamped<OrderedMap<V>>>(text)
        .ok()
        .filter(|stamped| {
            stamped.payload == PAYLOAD_FORM
                && stamped
                    .entries
                    .iter()
                    .all(|(key, _)| crate::repo_path::validate_key(key).is_ok())
                && stamped.build_identity.len() == 64
                && stamped
                    .build_identity
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                && stamped.build_identity == env!("FRAGMENT_BUILD_IDENTITY")
        })
}

fn owning_worktree(root: &Path) -> Option<String> {
    crate::freshness::record::owner_of(root)
}

/// One snapshot admitted before extraction planning and reused during rebuild.
#[derive(Default)]
pub(crate) struct FragmentPair {
    pub(crate) cache: OrderedMap<FragmentCacheEntry>,
    pub(crate) index: OrderedMap<i64>,
    pub(crate) usable: bool,
    graph_sha256: String,
}

impl FragmentPair {
    /// Whether the rebuild that wrote this pair also wrote these bytes of `graph.json`.
    pub(crate) fn belongs_to(&self, graph: &[u8]) -> bool {
        self.usable && self.graph_sha256 == crate::freshness::record::sha256_hex(graph)
    }
}

fn pair_matches<V>(
    cache: &OwnerStamped<OrderedMap<V>>,
    index: &OwnerStamped<OrderedMap<i64>>,
    key: impl Fn(&V) -> i64,
) -> bool {
    cache.owner == index.owner
        && cache.entries.len() == index.entries.len()
        && cache
            .entries
            .iter()
            .all(|(rel, entry)| index.entries.get(rel) == Some(&key(entry)))
}

pub(crate) fn read_fragment_pair(root: &Path) -> FragmentPair {
    read_fragment_pair_for_reuse(root).unwrap_or_default()
}

pub(crate) fn read_fragment_pair_for_reuse(root: &Path) -> io::Result<FragmentPair> {
    let mut texts = Vec::new();
    for path in [fragments_cache_path(root)?, fragments_index_path(root)?] {
        let Ok(text) = fs::read_to_string(path) else {
            return Ok(FragmentPair::default());
        };
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(entries) = value.get("entries").and_then(serde_json::Value::as_object) {
                for key in entries.keys() {
                    crate::repo_path::validate_key(key)?;
                }
            }
        }
        texts.push(text);
    }
    let read = || {
        let cache = parse_stamped::<FragmentCacheEntry>(&texts[0])?;
        let index = parse_stamped::<i64>(&texts[1])?;
        if cache.owner != owning_worktree(root)
            || !pair_matches(&cache, &index, |entry| entry.mtime)
            || cache.entries.iter().any(|(_, entry)| matches!(&entry.fragment, AnyFragment::Ts(fragment) if !crate::tsgraph::lexical::valid_fragment(fragment)))
        {
            return None;
        }
        Some(FragmentPair {
            graph_sha256: index.graph_sha256?,
            cache: cache.entries,
            index: index.entries,
            usable: true,
        })
    };
    Ok(read().unwrap_or_default())
}

#[cfg(test)]
pub(crate) fn read_fragments_cache(root: &Path) -> OrderedMap<FragmentCacheEntry> {
    read_fragment_pair(root).cache
}

pub(crate) fn write_fragments_cache(
    root: &Path,
    cache: &OrderedMap<FragmentCacheEntry>,
) -> io::Result<()> {
    atomic_write_json(&fragments_cache_path(root)?, &OwnerStamped::of(root, cache))
}

/// Read the reuse keys of an admitted fragment pair.
pub fn read_fragments_index(root: &Path) -> OrderedMap<i64> {
    read_fragment_pair(root).index
}

pub(crate) fn write_fragments_index(
    root: &Path,
    cache: &OrderedMap<FragmentCacheEntry>,
    graph_sha256: String,
) -> io::Result<()> {
    let mut index = OrderedMap::new();
    for (rel, entry) in cache.iter() {
        index.insert(rel.clone(), entry.mtime);
    }
    let mut stamped = OwnerStamped::of(root, index);
    stamped.graph_sha256 = Some(graph_sha256);
    atomic_write_json(&fragments_index_path(root)?, &stamped)
}

/// Whether the fragments index is stale for the given graph files (any key
/// mismatch, or a differing file count).
pub fn index_is_stale(index: &OrderedMap<i64>, graph_files: &[GraphFile]) -> bool {
    graph_files
        .iter()
        .any(|f| index.get(&f.rel) != Some(&f.mtime))
        || index.len() != graph_files.len()
}

// ---------------------------------------------------------------------------
// The strict reader.
//
// `read_fragment_pair` above fails cold: a missing, unparseable or
// foreign-owned cache reads as "no cache", which `map` recovers from by
// re-extracting every file. A consumer that publishes what it read cannot fail
// open -- an empty cache would silently export a repository with no messaging
// facts at all -- so it needs the same parse to answer which of those three it
// found.
//
// The owner it checks against is the CALLER's, never the reading worktree's:
// the exporting worktree is usually not the one that ran `map`, and comparing
// against itself would read every other worktree's cache as empty.
// ---------------------------------------------------------------------------

/// What a strict read of the fragment cache found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StrictCacheError {
    /// The current generation's cache file is not there.
    Missing,
    /// The file is present but does not parse as this generation's shape.
    Unreadable,
    /// The file parses but was written by another worktree.
    ForeignOwner,
    /// The pair was written with another graph than the one the caller read.
    ForeignGraph,
    /// The file's identity changed between the two reads bracketing the parse.
    Changed,
}

/// The cached messaging facts of one file: what the export publishes about a
/// repository's message bus and its dependency registrations.
///
/// Deserialized in place of a whole fragment so the read is bounded by these
/// arrays rather than by the entire cache, which is tens of megabytes per
/// repository. A TypeScript or Rust entry carries none of the three keys and
/// parses as an empty view; the other keys of a C# entry are skipped.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FragMessaging {
    /// The file's two-type-argument DI service registrations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registrations: Vec<FragRegistration>,
    /// The file's message-bus publish-site facts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub publishes: Vec<FragPublish>,
    /// The file's one-type-argument handler registrations.
    #[serde(
        default,
        rename = "handlerRegistrations",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub handler_registrations: Vec<FragHandlerRegistration>,
}

#[derive(Debug, Clone, Deserialize)]
struct LightEntry {
    mtime: i64,
    fragment: FragMessaging,
}

/// Reads every repository file's messaging facts, in the cache's own file
/// order, or names why it could not. `graph` is the bytes of the graph file
/// that the caller publishes the facts with.
pub(crate) fn read_fragments_messaging(
    root: &Path,
    owner: &str,
    graph: &[u8],
) -> Result<Vec<(String, FragMessaging)>, StrictCacheError> {
    let path = fragments_cache_path(root).map_err(|_| StrictCacheError::Unreadable)?;
    let index_path = fragments_index_path(root).map_err(|_| StrictCacheError::Unreadable)?;
    let before = crate::freshness::record::ArtifactIdentity::of(&path);
    let index_before = crate::freshness::record::ArtifactIdentity::of(&index_path);
    let text = fs::read_to_string(&path).map_err(|_| StrictCacheError::Missing)?;
    let stamped = parse_stamped::<LightEntry>(&text).ok_or(StrictCacheError::Unreadable)?;
    if stamped.owner.as_deref() != Some(owner) {
        return Err(StrictCacheError::ForeignOwner);
    }
    let index_text = fs::read_to_string(&index_path).map_err(|_| StrictCacheError::Unreadable)?;
    let index = parse_stamped::<i64>(&index_text).ok_or(StrictCacheError::Unreadable)?;
    if !pair_matches(&stamped, &index, |entry| entry.mtime) {
        return Err(StrictCacheError::Unreadable);
    }
    if index.graph_sha256.ok_or(StrictCacheError::Unreadable)?
        != crate::freshness::record::sha256_hex(graph)
    {
        return Err(StrictCacheError::ForeignGraph);
    }
    let after = crate::freshness::record::ArtifactIdentity::of(&path);
    if before.is_none()
        || before != after
        || index_before.is_none()
        || index_before != crate::freshness::record::ArtifactIdentity::of(&index_path)
    {
        return Err(StrictCacheError::Changed);
    }
    Ok(stamped
        .entries
        .iter()
        .map(|(rel, entry)| (rel.clone(), entry.fragment.clone()))
        .collect())
}

/// Whether any fragment cache of another generation is on disk beside the
/// current one's path -- what tells a missing current-generation cache apart
/// from an index this build does not know how to read.
pub(crate) fn superseded_cache_present(root: &Path) -> bool {
    let Ok(current) = fragments_cache_path(root) else {
        return false;
    };
    let Some(dir) = current.parent().map(Path::to_path_buf) else {
        return false;
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return false;
        };
        entry.path() != current && name.starts_with("fragments-v") && name.ends_with(".json")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{fragment_types::HtmlFragment, paths::JSON_SERIALIZATIONS};

    #[derive(Serialize)]
    struct CachePayload<'a, V> {
        payload: u32,
        build_identity: &'a str,
        owner: Option<String>,
        entries: &'a OrderedMap<V>,
        #[serde(skip_serializing_if = "Option::is_none")]
        graph_sha256: Option<&'a str>,
    }

    fn payload_bytes<V: Serialize>(
        root: &Path,
        entries: &OrderedMap<V>,
        graph_sha256: Option<&str>,
    ) -> Vec<u8> {
        serde_json::to_vec(&CachePayload {
            payload: 2,
            build_identity: env!("FRAGMENT_BUILD_IDENTITY"),
            owner: owning_worktree(root),
            entries,
            graph_sha256,
        })
        .unwrap()
    }

    #[test]
    fn cold_map_publication_ac2_fragment_pair_writes_once_without_cloning_rows() {
        crate::test_process::run_test(None, || {
            let root = crate::test_process::fresh_dir("fragment-publication");
            let mut last_size = 0;
            for rows in [1, 64] {
                let mut cache = OrderedMap::new();
                let mut index = OrderedMap::new();
                for key in (0..rows).rev() {
                    let path = format!("src/template-{key}.html");
                    index.insert(path.clone(), key);
                    cache.insert(
                        path,
                        FragmentCacheEntry {
                            mtime: key,
                            fragment: HtmlFragment {
                                html: 1,
                                reads: Vec::new(),
                                gaps: Vec::new(),
                            }
                            .into(),
                        },
                    );
                }

                FRAGMENT_CLONES.with(|count| count.set(0));
                JSON_SERIALIZATIONS.with(|stats| stats.set(Some((0, 0))));
                write_fragments_cache(&root, &cache).unwrap();
                let cache_bytes = fs::read(fragments_cache_path(&root).unwrap()).unwrap();
                assert_eq!(FRAGMENT_CLONES.with(std::cell::Cell::get), 0);
                assert_eq!(
                    JSON_SERIALIZATIONS.with(std::cell::Cell::get),
                    Some((1, cache_bytes.len()))
                );
                assert_eq!(cache_bytes, payload_bytes(&root, &cache, None));
                assert!(!read_fragment_pair(&root).usable);

                let digest = "a".repeat(64);
                write_fragments_index(&root, &cache, digest.clone()).unwrap();
                let index_bytes = fs::read(fragments_index_path(&root).unwrap()).unwrap();
                assert_eq!(FRAGMENT_CLONES.with(std::cell::Cell::get), 0);
                assert_eq!(
                    JSON_SERIALIZATIONS.with(|stats| stats.replace(None)),
                    Some((2, cache_bytes.len() + index_bytes.len()))
                );
                assert_eq!(index_bytes, payload_bytes(&root, &index, Some(&digest)));
                let pair = read_fragment_pair(&root);
                assert!(pair.usable);
                assert_eq!(pair.cache, cache);
                assert_eq!(pair.index, index);
                let size = cache_bytes.len() + index_bytes.len();
                assert!(size > last_size);
                last_size = size;
            }
        })
    }
}
