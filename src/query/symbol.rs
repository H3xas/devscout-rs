use super::index::GraphIndex;

// ============================================================================
// resolve_symbol.
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
/// Represents `Resolution`.
pub enum Resolution {
    /// Represents `Resolved`.
    Resolved(String),
    /// Represents `Ambiguous`.
    Ambiguous(Vec<String>),
    /// Represents `NotFound`.
    NotFound,
}

/// Resolve an exact id or run the prior bare-name ladder over non-local defs.
///
/// A step with multiple non-local candidates includes its local candidates in
/// the ambiguity; callers try member and local fallbacks after a miss.
pub fn resolve_symbol(index: &GraphIndex, query: &str) -> Resolution {
    if index.by_id.contains_key(query) {
        return Resolution::Resolved(query.to_string());
    }
    if query.contains('#') {
        if let Some(result) = ts_nested_step(index, query) {
            return result;
        }
    }
    if let Some(exact) = index.by_simple_name.get(query) {
        if let Some(result) = non_local_step(index, exact) {
            return result;
        }
    }
    let lower = query.to_lowercase();
    if let Some(ci) = index.by_lower_name.get(&lower) {
        if let Some(result) = non_local_step(index, ci) {
            return result;
        }
    }
    // A TAIL of a def id, which is how a caller spells an enum member:
    // `Toggles.EnableX`, never the namespace-qualified
    // `App.Config.Toggles.EnableX` the graph keys it under. Reached only after
    // every step above has missed, so no query that resolved before still
    // resolves differently. Restricted to a dotted query on purpose -- every
    // def is indexed under its simple name, so `by_simple_name` above is
    // already exhaustive for an undotted one and this step could only repeat
    // it. Two or more ids ending in the same tail is an ambiguity, reported as
    // one rather than guessed at. Iterates `graph.defs` directly (its array
    // order) rather than the unordered `by_id` map.
    if query.contains('.') {
        let suffix = format!(".{query}");
        let tail: Vec<usize> = index
            .graph
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.id.ends_with(&suffix))
            .map(|(i, _)| i)
            .collect();
        if let Some(result) = non_local_step(index, &tail) {
            return result;
        }
    }
    // A `::` path of a Rust item: `Type::item` or `module::Type::item`, a
    // tail of the path after the id's last `#`, matched with or without the
    // `-N` suffix a repeated path carries. Last on purpose: no C# or TS id
    // contains `::`, so no query that resolved before resolves differently.
    if query.contains("::") {
        let tail = format!("::{query}");
        let matches: Vec<usize> = index
            .graph
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                d.id.rfind('#').is_some_and(|hash| {
                    let path = &d.id[hash + 1..];
                    [path, strip_repeat_suffix(path)]
                        .iter()
                        .any(|p| *p == query || p.ends_with(&tail))
                })
            })
            .map(|(i, _)| i)
            .collect();
        if let Some(result) = non_local_step(index, &matches) {
            return result;
        }
    }
    Resolution::NotFound
}

fn non_local_step(index: &GraphIndex, candidates: &[usize]) -> Option<Resolution> {
    let count = candidates
        .iter()
        .filter(|&&i| !index.graph.defs[i].local)
        .count();
    match count {
        0 => None,
        1 => Some(Resolution::Resolved(
            index.graph.defs[*candidates.iter().find(|&&i| !index.graph.defs[i].local)?]
                .id
                .clone(),
        )),
        _ => {
            let mut ids: Vec<String> = candidates
                .iter()
                .map(|&i| index.graph.defs[i].id.clone())
                .collect();
            ids.sort();
            Some(Resolution::Ambiguous(ids))
        }
    }
}

/// Resolve a file-local declaration after graph and member lookup miss, and
/// then a type by its nested spelling, `Outer.Nested`.
///
/// The nested step is last, so it answers only a seed that names nothing else.
/// It also gives a caller that skips [`resolve_symbol`] the namespace tail.
pub fn resolve_local_symbol(index: &GraphIndex, query: &str) -> Resolution {
    match resolve_file_local(index, query) {
        Resolution::NotFound => nested_type_step(index, query).unwrap_or(Resolution::NotFound),
        found => found,
    }
}

/// Whether `spelling` names `id` or a tail of it when the `+` before a nested
/// type reads as a `.`. An id with a `#` belongs to TypeScript or Rust, which
/// have their own path rules.
pub(super) fn nested_spelling_matches(id: &str, spelling: &str) -> bool {
    if id.contains('#') {
        return false;
    }
    let dotted = id.replace('+', ".");
    dotted
        .strip_suffix(spelling)
        .is_some_and(|head| head.is_empty() || head.ends_with('.'))
}

fn nested_type_step(index: &GraphIndex, query: &str) -> Option<Resolution> {
    if !query.contains('.') {
        return None;
    }
    let matches: Vec<usize> = index
        .graph
        .defs
        .iter()
        .enumerate()
        .filter(|(_, d)| nested_spelling_matches(&d.id, query))
        .map(|(i, _)| i)
        .collect();
    non_local_step(index, &matches)
}

/// The file-local steps alone. A nested member owner asks them first, because
/// a declaration that they find keeps its answer.
pub(super) fn resolve_file_local(index: &GraphIndex, query: &str) -> Resolution {
    if query.contains('.') || query.contains('#') {
        if let Some(result) = ts_nested_step(index, query) {
            return result;
        }
    }
    if let Some(exact) = index.by_simple_name.get(query) {
        if let Some(result) = local_step(index, exact) {
            return result;
        }
    }
    if let Some(ci) = index.by_lower_name.get(&query.to_lowercase()) {
        if let Some(result) = local_step(index, ci) {
            return result;
        }
    }
    if query.contains('.') {
        let suffix = format!(".{query}");
        let matches: Vec<usize> = index
            .graph
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.local && d.id.ends_with(&suffix))
            .map(|(i, _)| i)
            .collect();
        if let Some(result) = local_step(index, &matches) {
            return result;
        }
    }
    Resolution::NotFound
}

fn local_step(index: &GraphIndex, candidates: &[usize]) -> Option<Resolution> {
    let mut matches: Vec<String> = candidates
        .iter()
        .filter_map(|&i| {
            let d = &index.graph.defs[i];
            d.local.then(|| d.id.clone())
        })
        .collect();
    matches.sort();
    match matches.len() {
        0 => None,
        1 => Some(Resolution::Resolved(matches[0].clone())),
        _ => Some(Resolution::Ambiguous(matches)),
    }
}

// `Gadget::fmt-1` without its `-1`. A path segment is an identifier, which
// never holds a `-`, so a trailing `-<digits>` can only be a repeat suffix.
fn strip_repeat_suffix(path: &str) -> &str {
    match path.rsplit_once('-') {
        Some((head, digits))
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) =>
        {
            head
        }
        _ => path,
    }
}

fn ts_nested_step(index: &GraphIndex, query: &str) -> Option<Resolution> {
    let (file, wanted) = query
        .rsplit_once('#')
        .map_or((None, query), |(f, p)| (Some(f), p));
    let suffix = format!(".{wanted}");
    let mut ids: Vec<String> = index
        .graph
        .defs
        .iter()
        .filter(|d| {
            if crate::parse::ts_grammar_for(&d.file).is_none() || file.is_some_and(|f| f != d.file)
            {
                return false;
            }
            let Some((_, path)) = d.id.rsplit_once('#') else {
                return false;
            };
            [path, strip_repeat_suffix(path)]
                .iter()
                .any(|p| *p == wanted || p.ends_with(&suffix))
                || (file.is_some() && d.name == wanted)
        })
        .map(|d| d.id.clone())
        .collect();
    ids.sort();
    match ids.len() {
        0 => None,
        1 => Some(Resolution::Resolved(ids.remove(0))),
        _ => Some(Resolution::Ambiguous(ids)),
    }
}

#[cfg(test)]
mod tests {
    use super::nested_spelling_matches;

    #[test]
    fn nested_seed_ac_6_a_nested_spelling_starts_on_a_segment() {
        let id = "App.Constants+Codes";
        for spelling in ["Codes", "Constants.Codes", "App.Constants.Codes"] {
            assert!(nested_spelling_matches(id, spelling), "{spelling}");
        }
        for spelling in ["stants.Codes", "Constants", "Lib.App.Constants.Codes"] {
            assert!(!nested_spelling_matches(id, spelling), "{spelling}");
        }
        assert!(!nested_spelling_matches("src/a.ts#Outer.Codes", "Codes"));
    }
}
