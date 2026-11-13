use super::*;
use crate::resolve::arity::{resolve_receiver_type, resolve_ref_by_arity};
use crate::resolve::edges::type_probe;
use crate::resolve::ladder::{resolve_ref, Resolution, Via};
use crate::resolve::scope::{build_file_contexts, collect_global_usings_by_unit, FileContext};
use std::collections::HashMap;

fn contexts(files: &[(String, Fragment)]) -> HashMap<String, FileContext> {
    let (globals, _) = collect_global_usings_by_unit(files, &HashMap::new());
    build_file_contexts(files, &globals, None)
}

fn assert_lookup(files: &[(&str, &str)], arity: Option<usize>, target: &str, via: Via) {
    let files = fragments_for(files);
    let index = build_def_index(&files);
    let contexts = contexts(&files);
    let mut probe = type_probe("Box", "App.Inner", &[]);
    probe.type_arg_count = arity;
    let answer = resolve_ref(
        &probe,
        &contexts["Site.cs"].usings,
        "App.Inner",
        &index,
        &contexts,
    );
    assert!(
        matches!(answer, Resolution::Resolved(i, path) if index.defs[i].id == target && path == via)
    );
}

#[test]
fn generic_alias_ac_1_each_alias_level_is_skipped_for_a_written_list() {
    crate::test_process::run_test(None, || {
        for target in ["Other.Box", "Ext.Box"] {
            for site in [
            format!("namespace App.Inner {{ using Box = {target}; using Lib; class Host {{ Box<int> value; }} }}"),
            format!("namespace App {{ using Box = {target}; using Lib; namespace Inner {{ class Host {{ Box<int> value; }} }} }}"),
            format!("using Box = {target}; using Lib; namespace App.Inner {{ class Host {{ Box<int> value; }} }}"),
        ] {
            assert_lookup(&[("Types.cs", "namespace Lib { class Box<T> {} } namespace Other { class Box<T> {} }"), ("Site.cs", &site)], Some(1), "Lib.Box", Via::Usings);
        }
            assert_lookup(
                &[
                    (
                        "Types.cs",
                        "namespace Lib { class Box<T> {} } namespace Other { class Box<T> {} }",
                    ),
                    ("Globals.cs", &format!("global using Box = {target};")),
                    (
                        "Site.cs",
                        "using Lib; namespace App.Inner { class Host { Box<int> value; } }",
                    ),
                ],
                Some(1),
                "Lib.Box",
                Via::Usings,
            );
        }
    })
}

#[test]
fn generic_alias_ac_1_enclosing_and_namespace_types_keep_precedence() {
    crate::test_process::run_test(None, || {
        assert_lookup(&[("Site.cs", "using Box = Ext.Box; namespace App.Inner { class Box<T> {} class Host { Box<int> value; } }")], Some(1), "App.Inner.Box", Via::Namespace);
        let files = fragments_for(&[("Site.cs", "using Box = Ext.Box; namespace App.Inner { class Host { class Box<T> {} Box<int> value; } }")]);
        let index = build_def_index(&files);
        let contexts = contexts(&files);
        let mut probe = type_probe("Box", "App.Inner", &["Host".into()]);
        probe.type_arg_count = Some(1);
        assert!(
            matches!(resolve_ref(&probe, &contexts["Site.cs"].usings, "App.Inner", &index, &contexts), Resolution::Resolved(i, Via::Nested) if index.defs[i].id == "App.Inner.Host+Box")
        );
    })
}

#[test]
fn generic_alias_ac_2_source_receivers_keep_the_ordinary_member_and_site() {
    crate::test_process::run_test(None, || {
        for types in [
        "namespace Lib { class Box<T> { public void Use() {} } } namespace Other { class Alias<T> { public void Use() {} } }",
        "namespace Lib { class Box { public void Use() {} } class Box<T> { public void Use() {} } } namespace Other { class Alias<T> { public void Use() {} } }",
    ] {
        let source = "using Box = Other.Alias;\nusing Lib;\nnamespace App { class Host { void Run(Box<int> b) {\nb.Use();\n} } }";
        let graph = resolve_graph(&no_git_root(), &fragments_for(&[("Types.cs", types), ("Site.cs", source)]));
        assert_eq!(member_edges_named(&graph, "Site.cs", "Use"), vec![("Lib.Box", 4)]);
        assert!(heuristic_member_edges_from(&graph, "Site.cs").is_empty());
    }
    })
}

#[test]
fn generic_alias_ac_2_arity_retry_and_shortcut_keep_alias_ineligibility() {
    crate::test_process::run_test(None, || {
        for types in [
        "namespace Lib { class Box<T> {} } namespace Other { class Alias<T, U> {} }",
        "namespace Lib { class Box<T> {} } namespace More { class Box<T, U, V> {} } namespace Other { class Alias<T, U> {} }",
    ] {
        let files = fragments_for(&[("Types.cs", types), ("Site.cs", "using Box = Other.Alias; using Lib; namespace App.Inner { class Host {} }")]);
        let index = build_def_index(&files);
        let contexts = contexts(&files);
        let ctx = &contexts["Site.cs"];
        let answer = resolve_ref_by_arity(type_probe("Box", "App.Inner", &[]), Some(2), &ctx.usings, "App.Inner", &index, &ctx.aliases, &contexts);
        assert!(matches!(answer, Resolution::Resolved(i, Via::Usings) if index.defs[i].id == "Lib.Box"));
        let receiver = resolve_receiver_type(type_probe("Box", "App.Inner", &[]), Some(2), &ctx.usings, "App.Inner", &index, &ctx.aliases, &contexts);
        if types.contains("namespace More") {
            assert!(matches!(receiver, Resolution::External));
        } else {
            assert!(matches!(receiver, Resolution::Resolved(i, Via::Usings) if index.defs[i].id == "Lib.Box"));
        }
    }
    })
}

#[test]
fn generic_alias_ac_3_parsed_class_and_interface_bases_skip_aliases() {
    crate::test_process::run_test(None, || {
        let source = "using Box = Other.Alias;\nusing Lib;\nnamespace App { class Child : Box<int> { void Run() {\nbase.Use();\n} } interface IChild : IBox<int> {} }";
        let files = fragments_for(&[("Types.cs", "namespace Lib { class Box<T> { public void Use() {} } interface IBox<T> {} } namespace Other { class Alias<T> { public void Use() {} } interface IAlias<T> {} }"), ("Site.cs", &source.replace("using Lib;", "using IBox = Other.IAlias; using Lib;"))]);
        let graph = resolve_graph(&no_git_root(), &files);
        assert_eq!(
            member_edges_named(&graph, "Site.cs", "Use"),
            vec![("Lib.Box", 4)]
        );
        assert!(graph.edges.iter().any(|edge| matches!(edge, Edge::Inherits { from_file, to, .. } if from_file == "Site.cs" && to == "Lib.Box")));
        assert!(graph.edges.iter().any(|edge| matches!(edge, Edge::Inherits { from_file, to, .. } if from_file == "Site.cs" && to == "Lib.IBox")));
    })
}

#[test]
fn generic_alias_ac_3_base_closure_retry_retains_the_written_arguments() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[("Types.cs", "namespace Lib { class Box<T> { public void Use() {} } } namespace More { class Box<T, U, V> {} } namespace Other { class Alias<T, U> { public void Use() {} } }"), ("Site.cs", "using Box = Other.Alias; using Lib; namespace App { class Child : Box<int, int> {} }")]);
        let index = build_def_index(&files);
        let contexts = contexts(&files);
        let child = index.qualified_name_to_def["App.Child"];
        assert_eq!(crate::resolve::arity::base_arity(&index, child, "Box"), 2);
        let found = crate::resolve::members::inheritance_walk_find(&index, &contexts, child, |i| {
            index.defs[i].id == "Lib.Box"
        });
        assert!(found.is_some());
        assert!(crate::resolve::members::inheritance_walk_find(
            &index,
            &contexts,
            child,
            |i| index.defs[i].id == "Other.Alias"
        )
        .is_none());
    })
}

#[test]
fn generic_alias_ac_3_constructor_implementation_base_skips_the_alias() {
    crate::test_process::run_test(None, || {
        let graph = resolve_graph(&no_git_root(), &fragments_for(&[("Types.cs", "namespace Lib { interface IBox<T> {} } namespace Other { interface IAlias<T> {} }"), ("Site.cs", "using IBox = Other.IAlias; using Lib; namespace App { class Impl : IBox<int> {} class Host { public Host(IBox<int> box) {} } }")]));
        let edges = ctor_di_edges(&graph, "IBox");
        assert_eq!(edges.len(), 1);
        assert!(
            matches!(edges[0], Edge::CtorDi { to, resolution, .. } if to.as_deref() == Some("App.Impl") && resolution == "closed")
        );
    })
}

#[test]
fn generic_alias_ac_5_absent_and_zero_counts_keep_aliases() {
    crate::test_process::run_test(None, || {
        for arity in [None, Some(0)] {
            assert_lookup(
                &[
                    ("Types.cs", "namespace Other { class Target {} }"),
                    (
                        "Site.cs",
                        "using Box = Other.Target; namespace App.Inner { class Host {} }",
                    ),
                ],
                arity,
                "Other.Target",
                Via::Alias,
            );
        }
    })
}

#[test]
fn generic_alias_ac_5_namespace_alias_head_keeps_its_precise_member() {
    crate::test_process::run_test(None, || {
        let graph = resolve_graph(&no_git_root(), &fragments_for(&[("Types.cs", "namespace Lib { class Box<T> { public void Use() {} } }"), ("Site.cs", "using Kit = Lib; namespace App { class Host { void Run(Kit.Box<int> b) { b.Use(); } } }")]));
        assert_eq!(
            member_edges_named(&graph, "Site.cs", "Use"),
            vec![("Lib.Box", 1)]
        );
    })
}

#[test]
fn generic_alias_ac_5_external_alias_and_bare_base_remain_settled() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[("Types.cs", "namespace Lib { class Box<T> { public void Use() {} } }"), ("Site.cs", "using Box = Ext.Box; using Lib; namespace App.Inner { class Child : Box { void Run(Box b) { b.Use(); } } }")]);
        let index = build_def_index(&files);
        let contexts = contexts(&files);
        for arity in [None, Some(0)] {
            let mut probe = type_probe("Box", "App.Inner", &[]);
            probe.type_arg_count = arity;
            assert!(matches!(
                resolve_ref(
                    &probe,
                    &contexts["Site.cs"].usings,
                    "App.Inner",
                    &index,
                    &contexts
                ),
                Resolution::SettledExternal
            ));
        }
        let graph = resolve_graph(&no_git_root(), &files);
        assert!(member_edges_from(&graph, "Site.cs").is_empty());
        assert!(heuristic_member_edges_from(&graph, "Site.cs").is_empty());
    })
}

#[test]
fn generic_alias_ac_6_skipped_alias_keeps_global_unique_ambiguous_and_external_results() {
    crate::test_process::run_test(None, || {
        for (types, expected) in [
            ("namespace Lib { class Box<T> {} }", 1),
            (
                "namespace Lib { class Box<T> {} } namespace Other { class Box<T> {} }",
                2,
            ),
            ("namespace Lib { class Box {} }", 0),
        ] {
            let files = fragments_for(&[
                ("Types.cs", types),
                (
                    "Site.cs",
                    "using Box = Ext.Box; namespace App.Inner { class Host { Box<int> value; } }",
                ),
            ]);
            let index = build_def_index(&files);
            let contexts = contexts(&files);
            let mut probe = type_probe("Box", "App.Inner", &[]);
            probe.type_arg_count = Some(1);
            let answer = resolve_ref(
                &probe,
                &contexts["Site.cs"].usings,
                "App.Inner",
                &index,
                &contexts,
            );
            match expected {
                1 => assert!(
                    matches!(answer, Resolution::Resolved(i, Via::Global) if index.defs[i].id == "Lib.Box")
                ),
                2 => assert!(
                    matches!(answer, Resolution::Ambiguous(ref candidates, Via::Global) if candidates.len() == 2)
                ),
                _ => assert!(matches!(answer, Resolution::External)),
            }
        }
    })
}

#[test]
fn generic_alias_ac_6_alias_target_is_still_an_ordinary_global_candidate() {
    crate::test_process::run_test(None, || {
        assert_lookup(
            &[
                ("Types.cs", "namespace Lib { class Box<T> {} }"),
                (
                    "Site.cs",
                    "using Box = Lib.Box; namespace App.Inner { class Host { Box<int> value; } }",
                ),
            ],
            Some(1),
            "Lib.Box",
            Via::Global,
        );
    })
}
