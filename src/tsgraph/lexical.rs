use std::collections::HashMap;

use crate::extract::ts_lexical_types::{TsLexical, TsLexicalTarget};
use crate::extract::{TsFragment, TsRef};

pub(super) fn path(fragment: &TsFragment, index: usize) -> &str {
    fragment
        .lexical
        .as_ref()
        .and_then(|f| f.declarations.get(index))
        .map_or(fragment.defs[index].name.as_str(), String::as_str)
}

fn valid(f: &TsLexical, fragment: &TsFragment) -> bool {
    f.declarations.len() == fragment.defs.len()
        && f.declarations
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            == f.declarations.len()
        && f.reference_bindings.len() == fragment.refs.len()
        && !f.scopes.is_empty()
        && f.scopes.iter().enumerate().all(|(i, s)| {
            s.start <= s.end
                && if i == 0 {
                    s.parent.is_none()
                } else {
                    s.parent.is_some_and(|p| {
                        p < i && f.scopes[p].start <= s.start && s.end <= f.scopes[p].end
                    })
                }
        })
        && f.bindings
            .iter()
            .map(|b| (b.scope, &b.name))
            .collect::<std::collections::HashSet<_>>()
            .len()
            == f.bindings.len()
        && f.bindings.iter().all(|b| {
            b.scope < f.scopes.len()
                && match &b.target {
                    TsLexicalTarget::Declaration(d) => fragment.defs.get(*d).is_some_and(|d| {
                        d.name == b.name && !matches!(d.kind.as_str(), "type" | "interface")
                    }),
                    TsLexicalTarget::Import(name) => {
                        name == &b.name
                            && fragment
                                .imports
                                .iter()
                                .any(|i| i.bindings.iter().any(|b| &b.local == name))
                    }
                    TsLexicalTarget::Blocked => true,
                }
        })
        && fragment
            .refs
            .iter()
            .zip(&f.reference_bindings)
            .all(|(r, key)| valid_reference(f, r, *key))
}

fn valid_reference(f: &TsLexical, r: &TsRef, key: Option<usize>) -> bool {
    if !matches!(
        r.kind.as_str(),
        "call" | "jsx-use" | "dispatch" | "value-use"
    ) || r.at.is_none_or(|at| at.line() != r.line)
    {
        return false;
    }

    let Some(binding) = key.and_then(|key| f.bindings.get(key)) else {
        return false;
    };
    r.at.and_then(|at| f.selected(&r.name, at)) == key
        && binding.name == r.name
        && match binding.target {
            TsLexicalTarget::Declaration(_) => r.member.is_none(),
            TsLexicalTarget::Import(_) => true,
            TsLexicalTarget::Blocked => false,
        }
}

pub(super) enum Selection<'a> {
    Local(usize),
    Import(&'a str),
    Legacy,
    Refused,
}

pub(super) struct References<'a> {
    fragment: &'a TsFragment,
    local: &'a HashMap<String, usize>,
    valid: bool,
}

impl<'a> References<'a> {
    pub(super) fn new(fragment: &'a TsFragment, local: &'a HashMap<String, usize>) -> Self {
        Self {
            fragment,
            local,
            valid: valid_fragment(fragment),
        }
    }

    pub(super) fn select(&self, index: usize) -> Selection<'_> {
        let Some(f) = &self.fragment.lexical else {
            return Selection::Legacy;
        };
        if !self.valid {
            return Selection::Refused;
        }
        let Some(binding) = f
            .reference_bindings
            .get(index)
            .and_then(|i| *i)
            .and_then(|i| f.bindings.get(i))
        else {
            return Selection::Refused;
        };
        match &binding.target {
            TsLexicalTarget::Declaration(d) => self
                .local
                .get(&f.declarations[*d])
                .copied()
                .map_or(Selection::Refused, Selection::Local),
            TsLexicalTarget::Import(name) => Selection::Import(name),
            TsLexicalTarget::Blocked => Selection::Refused,
        }
    }
}

pub(crate) fn valid_fragment(fragment: &TsFragment) -> bool {
    fragment
        .lexical
        .as_ref()
        .is_some_and(|f| valid(f, fragment))
}
