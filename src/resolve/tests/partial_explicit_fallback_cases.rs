use super::*;
use crate::graph::ExplicitMark;
use std::collections::HashMap;

pub(super) type Files = Vec<(String, Fragment)>;

pub(super) fn partial_files(first: &str, second: &str) -> Files {
    fragments_for(&[
        (
            "App/First.cs",
            &format!("namespace App; public partial class Pick {{ {first} }}"),
        ),
        (
            "App/Second.cs",
            &format!("namespace App; public partial class Pick {{ {second} }}"),
        ),
    ])
}

pub(super) fn first_pick(files: &mut Files) -> &mut FragDef {
    files
        .iter_mut()
        .find(|(file, _)| file == "App/First.cs")
        .unwrap()
        .1
        .defs
        .iter_mut()
        .find(|d| d.id == "App.Pick")
        .unwrap()
}

pub(super) fn damage(files: &mut Files, name: &str) {
    first_pick(files)
        .explicit_overloads
        .insert(name.into(), ExplicitMark::Positions(vec![99]));
}

pub(super) fn control(files: &Files, id: &str, arity: usize, name: &str) -> Files {
    let mut files = files.clone();
    for (_, fragment) in &mut files {
        for d in &mut fragment.defs {
            if d.id == id && d.type_params.len() == arity {
                let mut marks = OrderedMap::new();
                for (key, mark) in d.explicit_overloads.iter() {
                    if key != name {
                        marks.insert(key.clone(), mark.clone());
                    }
                }
                d.explicit_overloads = marks;
            }
        }
    }
    files
}

pub(super) fn both_orders(files: Files, mut check: impl FnMut(&Files, &Files)) {
    for reverse in [false, true] {
        let mut ordered = files.clone();
        if reverse {
            ordered.reverse();
        }
        let unmarked = control(&ordered, "App.Pick", 0, "Send");
        check(&ordered, &unmarked);
    }
}

pub(super) fn def_index(index: &super::super::index::DefIndex, id: &str) -> usize {
    index.qualified_name_and_arity_to_def[&(id.into(), 0)]
}

pub(super) fn contexts_for(files: &Files) -> HashMap<String, super::super::scope::FileContext> {
    files
        .iter()
        .map(|(file, _)| {
            (
                file.clone(),
                super::super::scope::FileContext {
                    usings: super::super::scope::FileUsings::default(),
                    aliases: HashMap::new(),
                },
            )
        })
        .collect()
}

pub(super) fn precise_targets(files: &Files, from: &str, member: &str) -> Vec<String> {
    resolve_graph(&no_git_root(), files)
        .edges
        .iter()
        .filter_map(|edge| match edge {
            Edge::UsesMember {
                from_file,
                member: Some(name),
                to,
                heuristic: false,
                ..
            } if from_file == from && name == member => Some(to.clone()),
            _ => None,
        })
        .collect()
}
