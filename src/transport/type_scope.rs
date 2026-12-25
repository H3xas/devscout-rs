//! The repository classes a written name can be nested in.
//!
//! A written name inside a type sees that type's own nested types and the
//! nested types of every repository class on its class-base chain. The chain
//! is transitive, and each part of a type contributes its own base names, so
//! parts that name different bases make the nested types of each base
//! candidates.
//!
//! One unreadable input exists: a cycle on the chain. A chain the rule cannot
//! read to an end makes the scope unreadable, and every name qualified in it
//! answers nothing.

use std::collections::HashSet;

use super::inherited::{class_base, ClassBase};
use super::qualify::Ctx;

/// The repository class types on the class-base chain of `id`, transitive and
/// in discovery order, not including `id` itself. `None` when a cycle makes
/// the chain unreadable.
pub(super) fn walk(ctx: &Ctx<'_>, id: &str, visiting: &mut HashSet<String>) -> Option<Vec<usize>> {
    if !visiting.insert(id.to_string()) {
        return None;
    }
    let mut chain: Vec<usize> = Vec::new();
    if let Some(group) = ctx.parts().of(id) {
        let direct: Vec<String> = match class_base(ctx, group) {
            ClassBase::None => Vec::new(),
            ClassBase::One(base) => vec![base],
            ClassBase::Conflict(bases) => bases,
        };
        for base in direct {
            let Some(index) = ctx.def_by_id(&base) else {
                continue;
            };
            if !chain.contains(&index) {
                chain.push(index);
            }
            for inherited in walk(ctx, &base, visiting)? {
                if !chain.contains(&inherited) {
                    chain.push(inherited);
                }
            }
        }
    }
    visiting.remove(id);
    Some(chain)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::super::inputs::TransportInputs;
    use super::super::qualify::Qual;
    use super::*;
    use crate::graph::{
        Def, EdgesByKind, FragDef, Fragment, Graph, HeuristicByTier, Percent1, Stats,
    };

    /// One fragment def. A type id carries its namespace and its nesting with
    /// `+`, and a type the test declares twice is one type with two parts.
    fn def(id: &str, kind: &str, bases: &[&str]) -> FragDef {
        let name = id.rsplit(['.', '+']).next().unwrap_or(id);
        let namespace = id
            .split_once('.')
            .filter(|(_, rest)| !rest.contains('.'))
            .map(|(ns, _)| ns)
            .unwrap_or("");
        serde_json::from_value(json!({
            "id": id,
            "name": name,
            "namespace": namespace,
            "kind": kind,
            "line": 1,
            "methods": [],
            "bases": bases,
        }))
        .expect("a fragment def")
    }

    fn graph_with(defs: &[FragDef]) -> Graph {
        let defs: Vec<Def> = defs
            .iter()
            .map(|d| {
                serde_json::from_value(json!({
                    "id": d.id,
                    "name": d.name,
                    "namespace": d.namespace,
                    "kind": d.kind,
                    "file": "src/Test.cs",
                    "line": 1,
                    "methods": [],
                }))
                .expect("a graph def")
            })
            .collect();
        Graph {
            schema_version: 1,
            built_at_head: None,
            defs,
            edges: Vec::new(),
            stats: Stats {
                def_count: 0,
                file_count: 0,
                edges_by_kind: EdgesByKind::default(),
                ambiguous_count: 0,
                ambiguous_pct: Percent1::zero(),
                unresolved_external_count: 0,
                heuristic_edge_count: 0,
                test_def_count: 0,
                ts: None,
                heuristic_by_tier: HeuristicByTier::default(),
                bus_vocabulary_derived: None,
                semantic: None,
                lane: None,
            },
            names: Vec::new(),
            units: Vec::new(),
            unresolved_imports: Vec::new(),
            transport: Vec::new(),
            template_unsupported: Vec::new(),
            external_type_uses: Vec::new(),
        }
    }

    fn with_ctx<R>(defs: Vec<FragDef>, check: impl FnOnce(&Ctx<'_>) -> R) -> R {
        let graph = graph_with(&defs);
        let fragments = vec![(
            "src/Test.cs".to_string(),
            Fragment {
                defs,
                usings: Vec::new(),
                refs: Vec::new(),
                names: Vec::new(),
                registrations: Vec::new(),
                publishes: Vec::new(),
                handler_registrations: Vec::new(),
                transport: Vec::new(),
            },
        )];
        let inputs = TransportInputs::default();
        let ctx = Ctx::new(Path::new("."), &fragments, &graph, None, &inputs);
        check(&ctx)
    }

    fn chain_ids(ctx: &Ctx<'_>, id: &str) -> Option<Vec<String>> {
        ctx.chain(id)
            .map(|chain| chain.iter().map(|i| ctx.def(*i).id.clone()).collect())
    }

    #[test]
    fn type_scope_ac_6_a_the_class_base_chain_is_transitive() {
        let chain = with_ctx(
            vec![
                def("T.Leaf", "class", &["T.Mid"]),
                def("T.Mid", "class", &["T.Root"]),
                def("T.Root", "class", &[]),
            ],
            |ctx| chain_ids(ctx, "T.Leaf"),
        );
        assert_eq!(chain, Some(vec!["T.Mid".to_string(), "T.Root".to_string()]));
    }

    #[test]
    fn type_scope_ac_6_b_parts_naming_different_bases_offer_both() {
        let (chain, written) = with_ctx(
            vec![
                def("T.Pair", "class", &["T.First"]),
                def("T.Pair", "class", &["T.Second"]),
                def("T.First", "class", &[]),
                def("T.Second", "class", &[]),
                def("T.First+Look", "class", &[]),
                def("T.Second+Look", "class", &[]),
            ],
            |ctx| {
                let chain = chain_ids(ctx, "T.Pair");
                let written = ctx.qualify("Look", "src/Test.cs", "T", &["Pair".to_string()]);
                (chain, written)
            },
        );
        assert_eq!(
            chain,
            Some(vec!["T.First".to_string(), "T.Second".to_string()])
        );
        assert_eq!(written, Qual::Ambiguous);
    }

    #[test]
    fn type_scope_ac_6_c_a_base_cycle_makes_the_scope_unreadable() {
        let (chain, written) = with_ctx(
            vec![def("T.A", "class", &["T.B"]), def("T.B", "class", &["T.A"])],
            |ctx| {
                let chain = chain_ids(ctx, "T.A");
                let written = ctx.qualify("Look", "src/Test.cs", "T", &["A".to_string()]);
                (chain, written)
            },
        );
        assert_eq!(chain, None);
        assert_eq!(written, Qual::Ambiguous);
    }

    #[test]
    fn type_scope_ac_6_d_an_ambiguous_base_adds_no_nested_type() {
        let (chain, other) = with_ctx(
            vec![
                def("A.Host", "class", &["Dup"]),
                def("A.Dup", "class", &[]),
                def("Dup", "class", &[]),
                def("Dup+Look", "class", &[]),
                def("A.Other", "class", &[]),
            ],
            |ctx| {
                let chain = chain_ids(ctx, "A.Host");
                let other = ctx.qualify("Other", "src/Test.cs", "A", &["Host".to_string()]);
                (chain, other)
            },
        );
        assert_eq!(chain, Some(Vec::new()));
        assert!(matches!(other, Qual::Repo(_)));
    }

    #[test]
    fn type_scope_ac_6_e_a_base_outside_the_repository_adds_no_nested_type() {
        let (chain, written) = with_ctx(
            vec![
                def("T.Host", "class", &["Lib.Base"]),
                def("Lib.Base+Look", "class", &[]),
            ],
            |ctx| {
                let chain = chain_ids(ctx, "T.Host");
                let written = ctx.qualify("Look", "src/Test.cs", "T", &["Host".to_string()]);
                (chain, written)
            },
        );
        assert_eq!(chain, Some(Vec::new()));
        assert_eq!(written, Qual::Nothing);
    }

    #[test]
    fn type_scope_ac_6_f_an_interface_base_adds_no_nested_type() {
        let (chain, written) = with_ctx(
            vec![
                def("T.Host", "class", &["T.IThing"]),
                def("T.IThing", "interface", &[]),
                def("T.IThing+Look", "class", &[]),
            ],
            |ctx| {
                let chain = chain_ids(ctx, "T.Host");
                let written = ctx.qualify("Look", "src/Test.cs", "T", &["Host".to_string()]);
                (chain, written)
            },
        );
        assert_eq!(chain, Some(Vec::new()));
        assert_eq!(written, Qual::Nothing);
    }

    #[test]
    fn type_scope_ac_6_g_a_nested_type_of_another_arity_is_a_candidate() {
        let written = with_ctx(
            vec![
                def("T.Host", "class", &["T.Gen"]),
                def("T.Gen", "class", &[]),
                def("T.Gen+Look", "class", &[]),
            ],
            |ctx| ctx.qualify("Look<T>", "src/Test.cs", "T", &["Host".to_string()]),
        );
        assert!(matches!(written, Qual::Repo(_)));
    }
}
