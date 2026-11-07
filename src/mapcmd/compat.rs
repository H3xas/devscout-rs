use std::io;
use std::path::Path;

use crate::manifest::Value;
use crate::{freshness, graph, manifest, repo};

pub(super) fn reusable(
    root: &Path,
    prior: Option<&Value>,
    record: Option<&freshness::record::Record>,
    fragments_usable: bool,
) -> io::Result<bool> {
    freshness::record::validate_path_encodings(root)?;
    if !prior.is_some_and(manifest::has_current_paths)
        || graph::read_graph_for_reuse(root)?.is_none()
    {
        return Ok(false);
    }
    if !fragments_usable {
        return Ok(false);
    }
    Ok(match freshness::record::owner_of(root) {
        Some(_) => record.is_some_and(|r| {
            freshness::record::read_digests(root).is_some_and(|d| d.generation == r.generation)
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
        let prior_scope = value
            .get("scoped_dirs")
            .and_then(|value| match value {
                Value::Array(items) => Some(items),
                _ => None,
            })
            .ok_or_else(|| io::Error::other("cannot establish previous indexed scopes"))?;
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
    let text = match std::fs::read_to_string(repo::registry_path()) {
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
        if !roots.iter().any(|(_, value)| {
            value
                .as_str()
                .is_some_and(|path| repo::resolve_path(Path::new(path)) == root)
        }) {
            continue;
        }
        if roots.len() != 1 || found.is_some() {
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
