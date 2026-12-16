use std::io;
use std::path::Path;

use crate::manifest::Value;
use crate::{freshness, graph, manifest, repo};

pub(super) fn reusable(
    root: &Path,
    prior: Option<&Value>,
    record: Option<&freshness::record::Record>,
    pair: &graph::FragmentPair,
) -> io::Result<bool> {
    freshness::record::validate_path_encodings(root)?;
    if !prior.is_some_and(manifest::has_current_paths) {
        return Ok(false);
    }
    let Some((_, graph_bytes)) = graph::read_graph_for_reuse(root)? else {
        return Ok(false);
    };
    if !pair.belongs_to(&graph_bytes) || graph::superseded_cache_written_later(root) {
        return Ok(false);
    }
    let graph_path = graph::graph_json_path(root)?;
    let state_dir = freshness::record::state_dir(root)?;
    Ok(match freshness::record::owner_of(root) {
        Some(owner) => record.is_some_and(|r| {
            r.owner == owner
                && r.artifacts.graph == freshness::record::ArtifactIdentity::of(&graph_path)
                && r.artifacts.manifest
                    == freshness::record::ArtifactIdentity::of(
                        &state_dir.join(crate::layout::MANIFEST_FILE),
                    )
                && freshness::record::read_digests(root)
                    .is_some_and(|d| d.generation == r.generation)
        }),
        None => true,
    })
}

pub(super) fn rebuild_scope(
    root: &Path,
    requested: Vec<String>,
    prior: Option<&Value>,
) -> io::Result<Vec<String>> {
    let mut scope = requested;
    if let Some(registered) = registered_scope(root)? {
        scope.extend(registered);
    }
    if let Some(value) = prior {
        let invalid = || io::Error::other("cannot establish previous indexed scopes");
        let fields = value.as_object().ok_or_else(invalid)?;
        let scopes: Vec<_> = fields
            .iter()
            .filter(|(name, _)| name == "scoped_dirs")
            .collect();
        let [(_, Value::Array(prior_scope))] = scopes.as_slice() else {
            return Err(invalid());
        };
        for value in prior_scope {
            scope.push(
                value
                    .as_str()
                    .ok_or_else(|| io::Error::other("cannot establish previous indexed scopes"))?
                    .to_string(),
            );
        }
    }
    scope = scope
        .iter()
        .map(|dir| crate::repo_path::normalize_scope(root, dir))
        .collect::<io::Result<_>>()?;
    if scope.iter().any(|dir| dir == ".") {
        return Ok(vec![".".into()]);
    }
    scope.sort();
    scope.dedup();
    Ok(scope)
}

fn registered_scope(root: &Path) -> io::Result<Option<Vec<String>>> {
    let Some(path) = repo::registry_location() else {
        return Ok(None);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let invalid = || io::Error::other("cannot establish registered scopes for index rebuild");
    let value: Value = serde_json::from_str(&text).map_err(|_| invalid())?;
    let fields = value.as_object().ok_or_else(invalid)?;
    let roots: Vec<_> = fields.iter().filter(|(name, _)| name == "roots").collect();
    let [(_, Value::Array(entries))] = roots.as_slice() else {
        return Err(invalid());
    };
    let root = repo::resolve_path(root);
    let mut found = None;
    for entry in entries {
        let fields = entry.as_object().ok_or_else(invalid)?;
        let roots: Vec<_> = fields.iter().filter(|(name, _)| name == "root").collect();
        let [(_, value)] = roots.as_slice() else {
            return Err(invalid());
        };
        let path = value.as_str().ok_or_else(invalid)?;
        if path.contains('\0') || !Path::new(path).is_absolute() {
            return Err(invalid());
        }
        if repo::resolve_path(Path::new(path)) != root {
            continue;
        }
        if found.is_some() {
            return Err(invalid());
        }
        let scopes: Vec<_> = fields.iter().filter(|(name, _)| name == "scope").collect();
        let scope = match scopes.as_slice() {
            [] => vec![".".to_string()],
            [(_, Value::Array(values))] if values.is_empty() => vec![".".to_string()],
            [(_, Value::Array(values))] => values
                .iter()
                .map(|value| value.as_str().map(str::to_string).ok_or_else(invalid))
                .collect::<io::Result<_>>()?,
            _ => return Err(invalid()),
        };
        found = Some(scope);
    }
    Ok(found)
}
