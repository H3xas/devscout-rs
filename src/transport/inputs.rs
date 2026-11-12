//! The project inputs transport recognition reads besides source files: the
//! namespaces each project's SDK and `Using` items import, and the settings
//! files in each project directory.
//!
//! Neither is a graph source, so an edit to one moves no indexed file. The
//! sidecar this module writes is how `map` notices such an edit.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::usings::{self, Inputs, Read};
use crate::graph::{atomic_write_json, transport_inputs_path};
use crate::project::inputs::{Observation, ProjectInputSnapshot};
use crate::project::ProjectModel;

/// What one map read for transport recognition, per project unit.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TransportInputs {
    /// One entry per project unit, sorted by unit id.
    pub units: Vec<UnitInputs>,
}

/// The inputs of one project unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitInputs {
    /// The unit's `.csproj` path.
    pub unit: String,
    /// The namespaces the SDK's implicit usings and the `Using` items add.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub namespaces: Vec<String>,
    /// The settings files directly in the unit's directory.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<SettingsFile>,
}

/// One settings file and the digest of the bytes it held.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsFile {
    /// The repository path.
    pub file: String,
    /// The SHA-256 of its content.
    pub digest: String,
}

/// Whether a repository path names a settings file a binding reads:
/// `appsettings.json` or `appsettings.<name>.json`.
pub(crate) fn is_settings_file(rel: &str) -> bool {
    let Ok(path) = crate::repo_path::RepoPath::from_key(rel) else {
        return false;
    };
    let Some(name) = path.components().last() else {
        return false;
    };
    let Some(stem) = name.strip_suffix(b".json") else {
        return false;
    };
    stem == b"appsettings"
        || stem
            .strip_prefix(b"appsettings.")
            .is_some_and(|suffix| !suffix.is_empty())
}

fn parent_dir(rel: &str) -> String {
    crate::repo_path::parent_key(rel).unwrap_or_default()
}

/// Discovers the inputs of every unit of `model`. `files` is the run's
/// walked file list, so a settings file outside the scope or ignored by git
/// is never read.
pub(crate) fn discover(
    root: &Path,
    model: Option<&ProjectModel>,
    files: &[String],
    snapshot: &mut ProjectInputSnapshot<'_>,
) -> TransportInputs {
    let Some(model) = model else {
        return TransportInputs::default();
    };
    let mut units = Vec::new();
    let mut usings_cache = usings::Cache::default();
    for unit in &model.units {
        let mut settings: Vec<SettingsFile> = files
            .iter()
            .filter(|f| is_settings_file(f) && parent_dir(f) == unit.dir)
            .filter_map(|f| {
                let bytes = crate::repo_path::source_path(root, f)
                    .and_then(fs::read)
                    .ok()?;
                Some(SettingsFile {
                    file: f.clone(),
                    digest: crate::freshness::record::sha256_hex(&bytes),
                })
            })
            .collect();
        settings.sort_by(|a, b| a.file.cmp(&b.file));
        units.push(UnitInputs {
            unit: unit.id.clone(),
            namespaces: usings_cache.evaluate(&unit.id, snapshot).namespaces(),
            settings,
        });
    }
    TransportInputs { units }
}

impl Inputs for ProjectInputSnapshot<'_> {
    fn root(&self) -> &Path {
        self.root()
    }
    fn begin_pass(&mut self) {
        self.begin_evaluation();
    }
    fn finish_pass(&mut self, known: bool) {
        self.finish_evaluation(known);
    }
    fn read(&mut self, rel: &str) -> Read {
        match self.read_evaluation(rel) {
            Observation::Bytes(bytes) => Read::Bytes(bytes),
            Observation::Missing => Read::Missing,
            Observation::Unreadable => Read::Unreadable,
            Observation::Excluded => Read::Excluded,
        }
    }
}

/// Whether the sidecar on disk records other inputs than `inputs`. A
/// missing sidecar is no difference: the last rebuild found no transport
/// site, and a new one moves a source file.
pub(crate) fn sidecar_differs(root: &Path, inputs: &TransportInputs) -> bool {
    let Ok(path) = transport_inputs_path(root) else {
        return true;
    };
    match fs::read(path) {
        Ok(bytes) => serde_json::to_vec(inputs).map_or(true, |fresh| fresh != bytes),
        Err(_) => false,
    }
}

/// Writes the sidecar when a fragment holds a transport site, and removes
/// it otherwise. `None` leaves it as it is.
pub(crate) fn write_sidecar(
    root: &Path,
    inputs: Option<&TransportInputs>,
    any_site: bool,
) -> io::Result<()> {
    let Some(inputs) = inputs else {
        return Ok(());
    };
    let path = transport_inputs_path(root)?;
    if any_site {
        return atomic_write_json(&path, inputs);
    }
    match fs::remove_file(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "inputs_tests.rs"]
mod tests;
