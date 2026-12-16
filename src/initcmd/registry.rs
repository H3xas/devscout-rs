// The registry WRITE side: `register_root` and the JSON field helper it shares
// with the hook installer. repo.rs only reads the registry.
//
// The registry is round-tripped through `manifest::Value` (the schema-agnostic,
// order-preserving JSON type) rather than `repo::RegistryEntry` (a typed,
// six-known-field, read-only struct): a `Value`-based round-trip preserves any
// field beyond those six on an EXISTING entry untouched. Going through
// `RegistryEntry` first would silently drop anything else on every
// `devscout init` re-run.

use std::fs;
use std::path::{Path, PathBuf};

use crate::{manifest, repo};

use super::today;

/// Where the registry goes, or the one refusal when nothing names a place for
/// it. `init` asks before its first write.
pub(super) fn location() -> Result<PathBuf, String> {
    repo::registry_location().ok_or_else(|| {
        "no home folder for the registry — set HOME, or set SCOUT_REGISTRY to a file path, then \
         run `devscout init` again"
            .to_string()
    })
}

// Sets `key` on an object `Value`: on an EXISTING key the value is replaced and
// its POSITION preserved; a new key is appended at the end. Same pattern as
// mapcmd.rs's `with_ensured_source` (that module's own doc comment has the
// fuller rationale) -- duplicated rather than imported because that version is
// private and hardcodes `"source"`, while this one operates on `manifest::Value`
// generically (any key).
pub(super) fn set_field(
    value: manifest::Value,
    key: &str,
    new_value: manifest::Value,
) -> manifest::Value {
    let fields = value.as_object().unwrap_or(&[]).to_vec();
    let mut out = Vec::with_capacity(fields.len() + 1);
    let mut replaced = false;
    for (k, v) in fields {
        if k == key {
            out.push((k, new_value.clone()));
            replaced = true;
        } else {
            out.push((k, v));
        }
    }
    if !replaced {
        out.push((key.to_string(), new_value));
    }
    manifest::Value::Object(out)
}

// Reads the registry, returning the WHOLE parsed value (not just its `roots`
// array) so a write-back preserves any top-level field beyond `roots` untouched
// -- see module header. A missing file reads as `{roots: []}`; a present-but-
// corrupt file, or one with no `roots` array, errors with the exact message text
// `repo::RegistryError`'s `Display` impl uses for the same two failures (kept in
// sync by hand: this module cannot `use` that error type -- it is private to
// repo.rs -- so the message text is quoted here verbatim).
fn read_registry_value(path: &Path) -> Result<manifest::Value, String> {
    if !path.exists() {
        return Ok(manifest::Value::object(vec![(
            "roots",
            manifest::Value::array(vec![]),
        )]));
    }
    let bytes = fs::read(path).map_err(|e| {
        format!(
            "registry at {} is not valid JSON: {e}",
            crate::printable::path(path)
        )
    })?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let value: manifest::Value = serde_json::from_str(&text).map_err(|e| {
        format!(
            "registry at {} is not valid JSON: {e}",
            crate::printable::path(path)
        )
    })?;
    match value.get("roots") {
        Some(manifest::Value::Array(_)) => Ok(value),
        _ => Err(format!(
            "registry at {} has no \"roots\" array",
            crate::printable::path(path)
        )),
    }
}

// Writes the registry as 2-space pretty-printed JSON with a trailing `\n`. NOTE
// the trailing `\n`: unlike `manifest::write_manifest` (which does NOT append
// one), the registry writer does.
//
// The write goes through the crate's exclusive writer -- the same rationale
// `manifest::write_manifest`'s doc comment states -- so a concurrent reader
// never observes a truncated file. This closes that window without changing the
// final bytes.
pub(super) fn write_registry_at(path: &Path, value: &manifest::Value) -> Result<(), String> {
    let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let body = format!("{json}\n");

    let failed = |e: std::io::Error| super::cannot_write(path, &e);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(failed)?;
    }
    crate::atomic_file::replace(path, body.as_bytes()).map_err(failed)
}

pub(super) fn new_entry_value(
    root_abs: &str,
    kind: &str,
    label: Option<&str>,
    scope: &[String],
    stamp: &str,
) -> manifest::Value {
    manifest::Value::object(vec![
        ("root", manifest::Value::string(root_abs)),
        ("kind", manifest::Value::string(kind)),
        (
            "label",
            label
                .map(manifest::Value::string)
                .unwrap_or(manifest::Value::Null),
        ),
        (
            "scope",
            manifest::Value::array(
                scope
                    .iter()
                    .map(|s| manifest::Value::string(s.clone()))
                    .collect(),
            ),
        ),
        ("initialized", manifest::Value::string(stamp)),
        ("last_seen", manifest::Value::string(stamp)),
    ])
}

// Updates an EXISTING registry entry: `kind` is set unconditionally;
// `label`/`scope` overwrite only when non-empty (a `None`/empty label or empty
// scope leaves the prior value in place); `last_seen` always bumps to today.
pub(super) fn update_entry_value(
    entry: manifest::Value,
    kind: &str,
    label: Option<&str>,
    scope: &[String],
    stamp: &str,
) -> manifest::Value {
    let mut e = set_field(entry, "kind", manifest::Value::string(kind));
    if let Some(l) = label {
        if !l.is_empty() {
            e = set_field(e, "label", manifest::Value::string(l));
        }
    }
    if !scope.is_empty() {
        e = set_field(
            e,
            "scope",
            manifest::Value::array(
                scope
                    .iter()
                    .map(|s| manifest::Value::string(s.clone()))
                    .collect(),
            ),
        );
    }
    e = set_field(e, "last_seen", manifest::Value::string(stamp));
    e
}

// Registers or updates `root_abs` in the registry. `root_abs` is already the
// fully resolved absolute root (`cmd_init`'s `root`), so no further resolution
// happens here.
pub(super) fn register_root(
    path: &Path,
    root_abs: &str,
    kind: &str,
    label: Option<&str>,
    scope: &[String],
) -> Result<(), String> {
    let registry = read_registry_value(path)?;
    let roots: Vec<manifest::Value> = match registry.get("roots") {
        Some(manifest::Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };

    let stamp = today();
    let mut found = false;
    let mut new_roots = Vec::with_capacity(roots.len() + 1);
    for entry in roots {
        if entry.get("root").and_then(manifest::Value::as_str) == Some(root_abs) {
            found = true;
            new_roots.push(update_entry_value(entry, kind, label, scope, &stamp));
        } else {
            new_roots.push(entry);
        }
    }
    if !found {
        new_roots.push(new_entry_value(root_abs, kind, label, scope, &stamp));
    }

    let updated_registry = set_field(registry, "roots", manifest::Value::Array(new_roots));
    write_registry_at(path, &updated_registry)
}
