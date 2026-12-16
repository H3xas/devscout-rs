use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::layout;

// ---------------------------------------------------------------------------
// Path resolution (private helpers for the graph directory and cache paths).
// ---------------------------------------------------------------------------

pub(crate) fn graph_dir(root: &Path) -> io::Result<PathBuf> {
    Ok(crate::index_store::directory(root)?.join(layout::GRAPH_DIR))
}

/// Path to the graph artifact (`graph.json`) for `root`.
pub fn graph_json_path(root: &Path) -> io::Result<PathBuf> {
    Ok(graph_dir(root)?.join(layout::GRAPH_FILE))
}

/// Path to the project-model staleness sidecar for `root`.
///
/// Holds exactly the bytes `graph.json`'s `units` array would carry -- the
/// serialized `Vec<GraphUnit>` and nothing else. `map` compares this file
/// against a freshly discovered model to notice a `.csproj` edit, which no
/// mtime in the fragments index can see: `.csproj` is not a `SOURCE_EXT`, so
/// editing one moves no graph file and `index_is_stale` stays false. Written
/// by `rebuild_graph` only when a model exists and DELETED when one does not,
/// so a repo that never had a `.csproj` never grows the file and one whose
/// last `.csproj` was removed still sees a difference on the next run.
pub fn project_units_path(root: &Path) -> io::Result<PathBuf> {
    Ok(graph_dir(root)?.join(layout::PROJECT_UNITS_FILE))
}

/// Path to the Rust crate-model sidecar for `root`.
///
/// Holds the serialized Cargo package model (`rsgraph::crates::RustCrates`)
/// the last rebuild resolved Rust paths against. `map` compares it with a
/// freshly discovered model to notice a `Cargo.toml` edit, which moves no
/// walked mtime. Written only when a package is in scope and deleted
/// otherwise, the same rule as `project_units_path`.
pub fn rust_crates_path(root: &Path) -> io::Result<PathBuf> {
    Ok(graph_dir(root)?.join(layout::RUST_CRATES_FILE))
}

/// Path to the transport-input sidecar for `root`.
///
/// Holds the serialized `transport::TransportInputs` the last rebuild read.
/// `map` compares it with freshly discovered inputs to notice an edit of a
/// settings file or of a project's implicit usings, which moves no graph
/// source. Written only when a fragment holds a transport site and deleted
/// otherwise.
pub fn transport_inputs_path(root: &Path) -> io::Result<PathBuf> {
    Ok(graph_dir(root)?.join(layout::TRANSPORT_INPUTS_FILE))
}

/// Path to the TypeScript resolution-input sidecar for `root`.
///
/// Holds the inputs the last rebuild's TypeScript resolution read. `map`
/// compares it with a fresh read to notice a configuration edit, which moves
/// no graph source.
pub fn ts_inputs_path(root: &Path) -> io::Result<PathBuf> {
    Ok(graph_dir(root)?.join(layout::TS_INPUTS_FILE))
}

// Release preparation advances the paired filename generation once. Source
// changes within that release invalidate both headers through the build identity.
pub(crate) fn fragments_cache_path(root: &Path) -> io::Result<PathBuf> {
    Ok(graph_dir(root)?.join(layout::FRAGMENT_CACHE_FILE))
}

/// The fragment generation this build reads and writes.
///
/// Parsed from the release-named cache path. Build identities govern reuse within
/// that release without changing this numeric provenance.
pub fn fragment_generation() -> u32 {
    layout::FRAGMENT_CACHE_FILE
        .trim_start_matches("fragments-v")
        .trim_end_matches(".json")
        .parse()
        .expect("the fragment cache file name carries its generation")
}

pub(crate) fn fragments_index_path(root: &Path) -> io::Result<PathBuf> {
    Ok(graph_dir(root)?.join(layout::FRAGMENT_INDEX_FILE))
}

// Every generation below the current one, not just the immediately previous:
// a repo mapped last under v1 and never since would otherwise keep its v1
// pair forever.
pub(crate) const SUPERSEDED_CACHE_FILES: &[&str] = &[
    "fragments.json",
    "fragments-index.json",
    "fragments-v2.json",
    "fragments-index-v2.json",
    "fragments-v3.json",
    "fragments-index-v3.json",
    "fragments-v4.json",
    "fragments-index-v4.json",
    "fragments-v5.json",
    "fragments-index-v5.json",
    "fragments-v6.json",
    "fragments-index-v6.json",
    "fragments-v7.json",
    "fragments-index-v7.json",
    "fragments-v8.json",
    "fragments-index-v8.json",
    "fragments-v9.json",
    "fragments-index-v9.json",
    "fragments-v10.json",
    "fragments-index-v10.json",
    "fragments-v11.json",
    "fragments-index-v11.json",
    "fragments-v12.json",
    "fragments-index-v12.json",
    "fragments-v13.json",
    "fragments-index-v13.json",
    "fragments-v14.json",
    "fragments-index-v14.json",
    "fragments-v15.json",
    "fragments-index-v15.json",
    "fragments-v16.json",
    "fragments-index-v16.json",
    "fragments-v17.json",
    "fragments-index-v17.json",
    "fragments-v18.json",
    "fragments-index-v18.json",
    "fragments-v19.json",
    "fragments-index-v19.json",
    "fragments-v20.json",
    "fragments-index-v20.json",
    "fragments-v21.json",
    "fragments-index-v21.json",
    "fragments-v22.json",
    "fragments-index-v22.json",
    "fragments-v23.json",
    "fragments-index-v23.json",
    "fragments-v24.json",
    "fragments-index-v24.json",
    "fragments-v25.json",
    "fragments-index-v25.json",
    "fragments-v26.json",
    "fragments-index-v26.json",
    "fragments-v27.json",
    "fragments-index-v27.json",
    "fragments-v28.json",
    "fragments-index-v28.json",
    "fragments-v29.json",
    "fragments-index-v29.json",
    "fragments-v30.json",
    "fragments-index-v30.json",
    "fragments-v31.json",
    "fragments-index-v31.json",
    "fragments-v32.json",
    "fragments-index-v32.json",
    "fragments-v33.json",
    "fragments-index-v33.json",
    "fragments-v34.json",
    "fragments-index-v34.json",
    "fragments-v35.json",
    "fragments-index-v35.json",
    "fragments-v36.json",
    "fragments-index-v36.json",
    "fragments-v37.json",
    "fragments-index-v37.json",
    "fragments-v38.json",
    "fragments-index-v38.json",
    "fragments-v39.json",
    "fragments-index-v39.json",
    "fragments-v40.json",
    "fragments-index-v40.json",
    "fragments-v41.json",
    "fragments-index-v41.json",
    "fragments-v42.json",
    "fragments-index-v42.json",
    "fragments-v43.json",
    "fragments-index-v43.json",
    "fragments-v44.json",
    "fragments-index-v44.json",
    "fragments-v45.json",
    "fragments-index-v45.json",
    "fragments-v46.json",
    "fragments-index-v46.json",
    "fragments-v47.json",
    "fragments-index-v47.json",
    "fragments-v48.json",
    "fragments-index-v48.json",
    "fragments-v49.json",
    "fragments-index-v49.json",
    "fragments-v50.json",
    "fragments-index-v50.json",
    "fragments-v51.json",
    "fragments-index-v51.json",
    "fragments-v52.json",
    "fragments-index-v52.json",
    "fragments-v53.json",
    "fragments-index-v53.json",
    "fragments-v54.json",
    "fragments-index-v54.json",
    "fragments-v55.json",
    "fragments-index-v55.json",
    "fragments-v56.json",
    "fragments-index-v56.json",
    "fragments-v57.json",
    "fragments-index-v57.json",
    "fragments-v58.json",
    "fragments-index-v58.json",
    "fragments-v59.json",
    "fragments-index-v59.json",
    "fragments-v60.json",
    "fragments-index-v60.json",
    "fragments-v61.json",
    "fragments-index-v61.json",
    "fragments-v62.json",
    "fragments-index-v62.json",
    "fragments-v63.json",
    "fragments-index-v63.json",
    "fragments-v64.json",
    "fragments-index-v64.json",
    "fragments-v65.json",
    "fragments-index-v65.json",
];

/// Whether an older release has written its cache since this one wrote its index.
///
/// A file that [`remove_superseded_caches`] could not remove is older than the
/// index and does not count, so it cannot make each `map` extract again. An
/// equal or unreadable time counts.
pub(crate) fn superseded_cache_written_later(root: &Path) -> bool {
    let (Ok(dir), Ok(index)) = (graph_dir(root), fragments_index_path(root)) else {
        return false;
    };
    let modified = |path: &Path| fs::metadata(path).and_then(|meta| meta.modified()).ok();
    let index = modified(&index);
    SUPERSEDED_CACHE_FILES
        .iter()
        .map(|name| dir.join(name))
        .filter(|path| path.is_file())
        .any(|path| match (modified(&path), index) {
            (Some(older), Some(index)) => older >= index,
            _ => true,
        })
}

pub(crate) fn remove_superseded_caches(root: &Path) {
    for name in SUPERSEDED_CACHE_FILES {
        // Best effort: a file that stays is older than the index of this run.
        if let Ok(dir) = graph_dir(root) {
            let _ = fs::remove_file(dir.join(name));
        }
    }
}

// Atomic writes go through the crate's one exclusive writer, which puts a
// temporary file in the target's own directory and renames it into place.

pub(crate) fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    crate::index_store::replace(path, bytes)
}

pub(super) fn json_bytes<T: Serialize>(value: &T) -> io::Result<Vec<u8>> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    #[cfg(test)]
    JSON_SERIALIZATIONS.with(|stats| {
        if let Some((passes, size)) = stats.get() {
            stats.set(Some((passes + 1, size + bytes.len())));
        }
    });
    Ok(bytes)
}

pub(crate) fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    atomic_write_bytes(path, &json_bytes(value)?)
}

#[cfg(test)]
thread_local! {
    pub(super) static JSON_SERIALIZATIONS: std::cell::Cell<Option<(usize, usize)>> =
        const { std::cell::Cell::new(None) };
}
