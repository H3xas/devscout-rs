use std::collections::HashMap;

use crate::extract::is_reserved_method_params_key;
use crate::graph::{ExplicitMark, FragDef, Fragment};

use super::index::MethodOverloadParams;

/// The marks of one fragment def that the catch-all rule accepts, plus the
/// names whose marks it refused.
///
/// A refused name answers "unknown": none of its overloads is marked, so every
/// reader keeps the base behavior for that name.
pub(super) struct ReadableMarks {
    pub(super) positions: HashMap<String, Vec<usize>>,
    pub(super) unknown: Vec<String>,
}

/// The one catch-all rule for a fragment def's explicit-overload marks.
///
/// A name is refused, and becomes unknown, when its value is not positions,
/// its position list is empty, not strictly ascending, or out of range for the
/// def's own `methodParams` list of that name, when the name has no such list,
/// or when it is a reserved `@` key that never names a declared method.
pub(super) fn readable_marks(d: &FragDef) -> ReadableMarks {
    let mut positions: HashMap<String, Vec<usize>> = HashMap::new();
    let mut unknown: Vec<String> = Vec::new();
    for (name, mark) in d.explicit_overloads.iter() {
        let ExplicitMark::Positions(list) = mark else {
            unknown.push(name.clone());
            continue;
        };
        let readable = !list.is_empty()
            && !is_reserved_method_params_key(name)
            && list.windows(2).all(|pair| pair[0] < pair[1])
            && d.method_params
                .get(name)
                .is_some_and(|overloads| list.last().is_some_and(|&at| at < overloads.len()));
        if readable {
            positions.insert(name.clone(), list.clone());
        } else {
            unknown.push(name.clone());
        }
    }
    ReadableMarks { positions, unknown }
}

pub(super) fn refused_names(
    fragments: &[(String, Fragment)],
) -> HashMap<(String, usize), Vec<String>> {
    let mut refused: HashMap<(String, usize), Vec<String>> = HashMap::new();
    for (_, fragment) in fragments {
        for d in &fragment.defs {
            let names = refused
                .entry((d.id.clone(), d.type_params.len()))
                .or_default();
            for name in readable_marks(d).unknown {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    refused
}

pub(super) fn effective_marks(d: &FragDef, unknown: &[String]) -> ReadableMarks {
    let mut marks = readable_marks(d);
    marks.positions.retain(|name, _| !unknown.contains(name));
    marks.unknown = unknown.to_vec();
    marks
}

/// The overloads C# member lookup finds on a receiver typed as the declaring
/// def: the unmarked overloads when the name carries marks beside at least one
/// unmarked overload, and every overload in every other case.
///
/// Thus an explicit-only name and an unknown name both keep the base behavior.
pub(super) fn lookup(overloads: &[MethodOverloadParams]) -> Vec<&MethodOverloadParams> {
    let unmarked: Vec<&MethodOverloadParams> = overloads
        .iter()
        .filter(|overload| !overload.explicit)
        .collect();
    if unmarked.is_empty() || unmarked.len() == overloads.len() {
        overloads.iter().collect()
    } else {
        unmarked
    }
}

/// Whether `lookup` returns fewer overloads than `overloads`, so a reader can
/// keep its own answer for the case the view does not narrow.
pub(super) fn narrows(overloads: &[MethodOverloadParams]) -> bool {
    let marked = overloads
        .iter()
        .filter(|overload| overload.explicit)
        .count();
    marked > 0 && marked < overloads.len()
}
