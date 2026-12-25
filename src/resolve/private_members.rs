use super::index::DefIndex;
use super::members::inheritance_walk_matches;
use super::scope::FileContext;
use crate::graph::FragRef;
use std::collections::HashMap;

pub(super) fn private_member_inaccessible(index: &DefIndex, idx: usize, r: &FragRef) -> bool {
    if r.arg_count.is_some()
        || !r.member.as_ref().is_some_and(|name| {
            index.member_lists[idx].private_members.contains(name)
                && !index.member_lists[idx].accessible_members.contains(name)
        })
    {
        return false;
    }
    let ns = r.namespace.as_deref().unwrap_or("");
    let mut site = if ns.is_empty() {
        String::new()
    } else {
        format!("{ns}.")
    };
    for (depth, name) in r.outer_types.iter().enumerate() {
        if depth > 0 {
            site.push('+');
        }
        site.push_str(name);
        if site == index.defs[idx].id {
            return false;
        }
    }
    true
}

// Type certainty cannot vouch for a member the graph knows is inaccessible.
pub(super) fn private_member_in_closure(
    index: &DefIndex,
    contexts: &HashMap<String, FileContext>,
    idx: usize,
    r: &FragRef,
) -> bool {
    inheritance_walk_matches(index, contexts, idx, |idx| {
        private_member_inaccessible(index, idx, r)
    })
}
