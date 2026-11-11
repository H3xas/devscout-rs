use super::index::DefIndex;
use super::ladder::{type_candidate, Resolution, Via};
use super::scope::FileUsings;
use crate::graph::FragRef;
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) enum AliasEligibility {
    Eligible,
    Ineligible,
}

impl AliasEligibility {
    pub(super) fn from_written_arity(arity: Option<usize>) -> Self {
        if arity.is_some_and(|n| n > 0) {
            Self::Ineligible
        } else {
            Self::Eligible
        }
    }

    pub(super) fn allows_alias(self) -> bool {
        matches!(self, Self::Eligible)
    }
}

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

/// Every enclosing-namespace prefix of a site, innermost first and ending with
/// the empty prefix (the global namespace). The type ladder and the extension
/// tier both walk it one level at a time, so both read the same list.
pub(super) fn namespace_prefixes(ns: &str) -> Vec<String> {
    let segments: Vec<&str> = if ns.is_empty() {
        Vec::new()
    } else {
        ns.split('.').collect()
    };
    (0..=segments.len())
        .rev()
        .map(|i| segments[..i].join("."))
        .collect()
}

/// Which candidate an extension lookup at one site sees, by C#'s own lookup
/// rule: the site's namespace first, then each enclosing namespace, innermost
/// first, and last the global namespace. Each level offers two sets in order --
/// the candidates its own namespace declares, then the candidates whose
/// namespace a plain using directive declared at exactly that level names.
/// Compilation-unit and `global using` directives sit at the global level, and
/// a directive declared in a namespace block that does not enclose the site is
/// never consulted for it.
///
/// The first non-empty set decides. Two or more distinct classes there give no
/// edge. One class gives the edge, except that a call which passes a value
/// argument and finds a distinct class in a later set gives no edge: the closer
/// class can be inapplicable for the argument where the farther one is not.
/// The global level's own set counts only at a site in the global namespace, so
/// a static class declared with no namespace admits nothing from a named one.
pub(super) fn extension_level_winner(
    prefixes: &[String],
    site_namespace: &str,
    usings: &FileUsings,
    candidates: &[(usize, &str)],
    passes_value_argument: bool,
) -> Option<usize> {
    let mut decided: Option<Vec<usize>> = None;
    let mut later_candidate = false;
    for prefix in prefixes {
        let own: Vec<usize> = candidates
            .iter()
            .filter(|(_, def_ns)| {
                *def_ns == prefix.as_str() && (site_namespace.is_empty() || !prefix.is_empty())
            })
            .map(|(idx, _)| *idx)
            .collect();
        let imported: Vec<usize> = candidates
            .iter()
            .filter(|(_, def_ns)| usings.at_level(prefix).any(|text| text == *def_ns))
            .map(|(idx, _)| *idx)
            .collect();
        for set in [own, imported] {
            if set.is_empty() {
                continue;
            }
            if let Some(decided) = &decided {
                later_candidate |= set.iter().any(|idx| !decided.contains(idx));
                continue;
            }
            decided = Some(set);
        }
    }
    let decided = decided?;
    if decided.len() > 1 {
        return None;
    }
    if passes_value_argument && later_candidate {
        return None;
    }
    decided.first().copied()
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
    aliases: AliasEligibility,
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
        if let Some(target) = aliases
            .allows_alias()
            .then(|| usings.alias_at(prefix, name))
            .flatten()
        {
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
    match walk_levels(
        head,
        None,
        AliasEligibility::Eligible,
        prefixes,
        usings,
        index,
    ) {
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
