use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;

use crate::freshness::record::{sha256_hex, MISSING_INPUT, UNREADABLE_INPUT};
use crate::graph::{atomic_write_json, ts_inputs_path};

/// The directory names the package and workspace walks never enter.
pub(crate) const PACKAGE_WALK_SKIP: &[&str] = &[".git", "node_modules", "target"];

/// The configuration files one TypeScript resolution read: each path with the
/// SHA-256 of the bytes it parsed, or a marker for a file it named and could
/// not read.
///
/// `map` compares it with the sidecar the last rebuild wrote, because a
/// configuration edit moves no graph source and so no fragment key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct TsInputs {
    inputs: BTreeMap<String, String>,
}

impl TsInputs {
    /// Whether the read touched no configuration file.
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.inputs.is_empty()
    }

    /// Each recorded path with its digest or marker, in path order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, &String)> {
        self.inputs.iter()
    }
}

// Each path's recorded value, if any, and, for a file read as UTF-8, its text.
type Seen = BTreeMap<String, (Option<String>, Option<String>)>;

/// The one file reader of a resolution read.
///
/// Every reader that parses a configuration file goes through it, so the
/// recorded digest is of the bytes that reader parsed. A file two readers open
/// is read once, so both parse the same bytes even when the file changes
/// between them.
pub(crate) struct InputReader<'r> {
    root: &'r Path,
    seen: RefCell<Seen>,
}

impl<'r> InputReader<'r> {
    pub(crate) fn new(root: &'r Path) -> Self {
        InputReader {
            root,
            seen: RefCell::new(BTreeMap::new()),
        }
    }

    /// The repository root that every recorded path is relative to.
    pub(crate) fn root(&self) -> &'r Path {
        self.root
    }

    /// The text of `rel`, recorded by the digest of its bytes. A file that
    /// exists and cannot be read is recorded as unreadable. A file that is not
    /// there is not recorded: only an `extends` target is watched as missing.
    ///
    /// Only a regular file is recorded. A query reads a symbolic link as no
    /// file, so a recorded link would read as changed after every `map`.
    pub(crate) fn read_text(&self, rel: &str) -> Option<String> {
        self.read_at(rel, &crate::repo_path::source_path(self.root, rel).ok()?)
    }

    /// [`Self::read_text`] for a walk that holds the entry's own path, which
    /// can differ from `rel` when a name is not valid UTF-8.
    pub(crate) fn read_at(&self, rel: &str, path: &Path) -> Option<String> {
        if let Some((_, text)) = self.seen.borrow().get(rel) {
            return text.clone();
        }
        let regular = fs::symlink_metadata(path).is_ok_and(|m| m.is_file());
        let (value, text) = match fs::read(path) {
            Ok(bytes) => (Some(sha256_hex(&bytes)), String::from_utf8(bytes).ok()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
            Err(_) => (Some(UNREADABLE_INPUT.to_string()), None),
        };
        let value = value.filter(|_| regular);
        self.seen
            .borrow_mut()
            .insert(rel.to_string(), (value, text.clone()));
        text
    }

    /// Whether `rel` is a file, a probe that records nothing.
    pub(crate) fn is_file(&self, rel: &str) -> bool {
        crate::repo_path::source_path(self.root, rel).is_ok_and(|path| path.is_file())
    }

    /// Whether the chain link `rel` is a file. A link other than the chain's
    /// own `start` is an `extends` target, so one that is not there is
    /// recorded as missing: creating it later changes the chain.
    pub(crate) fn link_found(&self, rel: &str, start: &str) -> bool {
        let found = self.is_file(rel);
        if !found && rel != start {
            self.missing(rel);
        }
        found
    }

    /// Records `rel` as looked for and not found, unless a read recorded it.
    pub(crate) fn missing(&self, rel: &str) {
        self.seen
            .borrow_mut()
            .entry(rel.to_string())
            .or_insert_with(|| (Some(MISSING_INPUT.to_string()), None));
    }

    pub(crate) fn finish(self) -> TsInputs {
        TsInputs {
            inputs: self
                .seen
                .into_inner()
                .into_iter()
                .filter_map(|(rel, (value, _))| Some((rel, value?)))
                .collect(),
        }
    }
}

/// Adds the read's inputs to the record's configuration inputs, then the
/// digest of each file that the query watches by its place outside `scope`
/// and the read did not reach.
///
/// The query reads an edit of a watched file as a change unless the record
/// holds its bytes. Without that digest, an edit of an ancestor `tsconfig.json`
/// that no resolution reads would read `stale` after every later `map`.
pub(crate) fn record_inputs(
    root: &Path,
    scope: &[String],
    inputs: &TsInputs,
    out: &mut BTreeMap<String, String>,
) {
    for (rel, value) in inputs.iter() {
        out.entry(rel.clone()).or_insert_with(|| value.clone());
    }
    for rel in crate::freshness::relevance::ts_config_paths_outside_scope(scope) {
        if out.contains_key(&rel) {
            continue;
        }
        let path = root.join(&rel);
        if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            continue;
        }
        let value =
            fs::read(&path).map_or_else(|_| UNREADABLE_INPUT.to_string(), |b| sha256_hex(&b));
        out.insert(rel, value);
    }
}

/// Whether the sidecar on disk records other inputs than `inputs`.
///
/// No inputs and no sidecar agree. Inputs with no sidecar differ, so an index
/// that an earlier release wrote rebuilds once. A sidecar that cannot be read
/// differs.
pub(crate) fn sidecar_differs(root: &Path, inputs: &TsInputs) -> bool {
    let Ok(path) = ts_inputs_path(root) else {
        return true;
    };
    match fs::read(path) {
        Ok(bytes) => {
            inputs.is_empty() || serde_json::to_vec(inputs).map_or(true, |fresh| fresh != bytes)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => !inputs.is_empty(),
        Err(_) => true,
    }
}

/// Writes the sidecar when the read recorded an input, and removes it
/// otherwise. `None` leaves it as it is.
pub(crate) fn write_sidecar(root: &Path, inputs: Option<&TsInputs>) -> io::Result<()> {
    let Some(inputs) = inputs else {
        return Ok(());
    };
    let path = ts_inputs_path(root)?;
    if !inputs.is_empty() {
        return atomic_write_json(&path, inputs);
    }
    match fs::remove_file(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
