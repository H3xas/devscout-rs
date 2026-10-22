use super::index::DefIndex;
use super::ladder::{type_candidate, Resolution, Via};
use super::scope::FileUsings;
use crate::graph::FragRef;
use std::collections::HashSet;

// The enclosing TYPE chain of the site, longest prefix first (innermost out).
// A nested def id is its chain joined with "+" onto the ref's own namespace,
// so this is one exact id lookup per level and can never produce two
// candidates. A ref with no stack -- every namespace-level ref, every fragment
// cached without a type stack -- finds nothing.
pub(super) fn enclosing_type(
    name: &str,
    arity: Option<usize>,
    ref_: &FragRef,
    ns: &str,
    index: &DefIndex,
) -> Option<usize> {
    (1..=ref_.outer_types.len()).rev().find_map(|i| {
        let stack = ref_.outer_types[..i].join("+");
        let candidate = if ns.is_empty() {
            format!("{stack}+{name}")
        } else {
            format!("{ns}.{stack}+{name}")
        };
        type_candidate(index, &candidate, arity)
    })
}

/// What the first namespace level with an answer gives for a bare name.
pub(super) enum LevelAnswer<'u> {
    /// A type of the level, or the types the level's plain usings import.
    Found(Resolution),
    /// The target of an alias declared at the level.
    Alias(&'u str),
}

// Steps 2 and 3, interleaved one namespace level at a time: the site's
// namespace, then each ancestor, innermost first, ending with the global
// namespace. At each level a type declared there answers first, then an alias
// declared at exactly that level, and only then the plain using directives
// declared at exactly that level. Compilation-unit and `global using`
// directives sit at the global level, so they come after every enclosing
// namespace's own types, and a directive declared in a namespace block that
// does not enclose the site is never consulted for it. A candidate the site
// file's project cannot reference is passed over at its level, after each
// directive's own first-match reading, so the directive is never re-read
// further out.
pub(super) fn walk_levels<'u>(
    name: &str,
    arity: Option<usize>,
    prefixes: &[String],
    usings: &'u FileUsings,
    index: &DefIndex,
) -> Option<LevelAnswer<'u>> {
    for prefix in prefixes {
        let candidate = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}.{name}")
        };
        if let Some(idx) =
            type_candidate(index, &candidate, arity).filter(|&idx| usings.reaches(idx))
        {
            return Some(LevelAnswer::Found(Resolution::Resolved(
                idx,
                Via::Namespace,
            )));
        }
        if let Some(target) = usings.alias_at(prefix, name) {
            return Some(LevelAnswer::Alias(target));
        }
        let mut using_matches =
            imported_at_level(usings.at_level(prefix), prefixes, name, arity, index);
        using_matches.retain(|&idx| usings.reaches(idx));
        match using_matches.as_slice() {
            [idx] => return Some(LevelAnswer::Found(Resolution::Resolved(*idx, Via::Usings))),
            [_, _, ..] => {
                return Some(LevelAnswer::Found(Resolution::Ambiguous(
                    using_matches,
                    Via::Usings,
                )))
            }
            [] => {}
        }
    }
    None
}

// The alias target the head of a dotted name is read through: the bare-name
// lookup for the head, with no type-argument count, must meet the alias
// before an enclosing type, a type of a level or a type a level's usings
// import.
pub(super) fn alias_for_head<'u>(
    head: &str,
    ref_: &FragRef,
    ns: &str,
    prefixes: &[String],
    usings: &'u FileUsings,
    index: &DefIndex,
) -> Option<&'u str> {
    if enclosing_type(head, None, ref_, ns, index).is_some() {
        return None;
    }
    match walk_levels(head, None, prefixes, usings, index) {
        Some(LevelAnswer::Alias(target)) => Some(target),
        _ => None,
    }
}

// The candidates one level's using directives import for a bare name. Each
// directive's OWN text is walked over every enclosing-namespace prefix of the
// site -- `using Configuration;` inside `namespace A.B.C` reaches
// `A.Configuration.T` -- and contributes at most one candidate, its innermost
// reading, exactly like step 1's first-match-wins walk. Two directive texts
// landing on the same def count once.
fn imported_at_level<'u>(
    directives: impl Iterator<Item = &'u str>,
    prefixes: &[String],
    name: &str,
    arity: Option<usize>,
    index: &DefIndex,
) -> Vec<usize> {
    let mut matches: Vec<usize> = Vec::new();
    let mut seen_ids: HashSet<&str> = HashSet::new();
    for u in directives {
        for prefix in prefixes {
            let candidate = if prefix.is_empty() {
                format!("{u}.{name}")
            } else {
                format!("{prefix}.{u}.{name}")
            };
            if let Some(idx) = type_candidate(index, &candidate, arity) {
                if seen_ids.insert(index.defs[idx].id.as_str()) {
                    matches.push(idx);
                }
                break;
            }
        }
    }
    matches
}
