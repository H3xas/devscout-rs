// Why a query has no index to read: there is none, or the one on disk is not
// of this version. Every verb that reads the index takes its refusal here, so
// the verbs name one cause and one command.

use std::fs;
use std::path::Path;

use crate::exit::EXIT_FAILURE;
use crate::graph;
use crate::index_store::IndexStore;
use crate::layout;
use crate::manifest::{self, Value};

use super::session::{self, ManifestRead};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cause {
    Absent,
    Older,
    Unreadable,
}

/// The message for a root whose graph this version cannot read. `manifest` is
/// what the call has read of it.
pub(crate) fn message(root: &Path, manifest: Option<&Value>) -> String {
    match cause(root, manifest) {
        Cause::Absent => format!(
            "no {} for this repo — there is no index yet, run `devscout map` to build it",
            layout::GRAPH_FILE
        ),
        Cause::Older => "the index for this repo was written by an older devscout version — run \
                         `devscout map` to rebuild it"
            .to_string(),
        Cause::Unreadable => "the index for this repo cannot be read by this devscout version — \
                              run `devscout map` to rebuild it"
            .to_string(),
    }
}

/// The refusal of `find`, which also answers from a manifest alone. `None`
/// when the manifest is usable and no unreadable graph lies beside it, so an
/// empty answer means that the search found nothing.
pub(crate) fn find_refusal(
    root: &Path,
    manifest: &ManifestRead,
    graph_read: bool,
) -> Option<(i32, String)> {
    let usable = match manifest {
        Ok(Some(value)) => manifest::has_current_paths(value) && !(graph_file(root) && !graph_read),
        Ok(None) => graph_read,
        // The search reports a damaged manifest with its path.
        Err(_) => true,
    };
    (!usable).then(|| {
        let message = message(root, session::usable(manifest));
        (EXIT_FAILURE, format!("error: {message}"))
    })
}

fn graph_file(root: &Path) -> bool {
    graph::graph_json_path(root).is_ok_and(|path| path.is_file())
}

fn cause(root: &Path, manifest: Option<&Value>) -> Cause {
    let old_manifest = manifest.is_some_and(|value| value.get("path_encoding").is_none());
    let schema = graph::graph_json_path(root)
        .ok()
        .and_then(|path| fs::read(path).ok())
        .map(|bytes| schema_version(&bytes));
    match schema {
        Some(Some(version)) if version < graph::GRAPH_SCHEMA_VERSION => Cause::Older,
        _ if old_manifest => Cause::Older,
        Some(_) => Cause::Unreadable,
        None if manifest.is_some_and(|value| !manifest::has_current_paths(value)) => {
            Cause::Unreadable
        }
        None if manifest.is_none() && retired_index(root) => Cause::Older,
        None => Cause::Absent,
    }
}

fn schema_version(bytes: &[u8]) -> Option<u32> {
    #[derive(serde::Deserialize)]
    struct Header {
        schema_version: u32,
    }
    serde_json::from_slice::<Header>(bytes)
        .ok()
        .map(|header| header.schema_version)
}

// Versions before 0.11.0 kept one index for all worktrees, in the common Git
// directory. A current index there means that its files are only left over.
fn retired_index(root: &Path) -> bool {
    let Some(common) = IndexStore::resolve(root)
        .ok()
        .and_then(|store| store.common)
    else {
        return false;
    };
    let shared = common.join(layout::SCOUT_DIR);
    !shared
        .join(layout::INDEX_DIR)
        .join(layout::MANIFEST_FILE)
        .is_file()
        && (shared.join(layout::MANIFEST_FILE).is_file()
            || shared
                .join(layout::GRAPH_DIR)
                .join(layout::GRAPH_FILE)
                .is_file()
            || manifest::legacy_manifest_path(root).is_file())
}
