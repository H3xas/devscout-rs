use super::*;

fn chain_inputs(qualifier: &str, returns: &str) -> Vec<(String, Fragment)> {
    let host = format!("using MakeRoot = App.Collision; namespace App {{ public class Host : Parent {{ public Other MakeRoot() => null; public void Run() {{ {qualifier}.Touch(); }} }} }}");
    let parent = format!(
        "namespace App {{ public class Parent {{ public {returns} MakeRoot() => null; }} }}"
    );
    fragments_for(&[
        ("Root.cs", "namespace App { public class Root { public void Touch() {} } }"),
        ("Other.cs", "namespace App { public class Other { public void Touch() {} } }"),
        ("Collision.cs", "namespace App { public class Collision { public void Touch() {} } public class MakeRoot { public void Touch() {} } }"),
        ("Parent.cs", &parent),
        ("Host.cs", &host),
    ])
}

#[test]
fn extractor_comment_extras_ac_10_call_surrogate_nonbinding_and_base_hop() {
    crate::test_process::run_test(None, || {
        use super::super::ladder::{resolve_ref, Resolution};
        use super::super::scope::build_file_contexts;
        let mut baseline = None;
        for qualifier in [
            "base.MakeRoot()",
            "base . MakeRoot ( )",
            "base./* x.y , */MakeRoot()",
        ] {
            let files = chain_inputs(qualifier, "Root");
            let contexts = build_file_contexts(&files, &Default::default(), None);
            let index = build_def_index(&files);
            let reference = files[4]
                .1
                .refs
                .iter()
                .find(|r| r.member.as_deref() == Some("Touch"))
                .unwrap();
            assert!(matches!(
                resolve_ref(
                    reference,
                    &contexts["Host.cs"].usings,
                    "App",
                    &index,
                    &contexts
                ),
                Resolution::External
            ));
            let graph = resolve_graph(&no_git_root(), &files);
            assert_eq!(
                member_edges_named(&graph, "Host.cs", "Touch"),
                [("App.Root", 1)]
            );
            assert!(heuristic_member_edges_from(&graph, "Host.cs").is_empty());
            let value = serde_json::to_value(graph).unwrap();
            if let Some(expected) = &baseline {
                assert_eq!(&value, expected);
            } else {
                baseline = Some(value);
            }
        }
        let clean = resolve_graph(&no_git_root(), &chain_inputs("base.\nMakeRoot()", "Root"));
        let commented = resolve_graph(
            &no_git_root(),
            &chain_inputs("base.// ,\nMakeRoot()", "Root"),
        );
        assert_eq!(
            serde_json::to_value(clean).unwrap(),
            serde_json::to_value(commented).unwrap()
        );
    })
}

#[test]
fn extractor_comment_extras_ac_10_call_surrogate_failed_hops_stay_silent() {
    crate::test_process::run_test(None, || {
        for returns in ["Missing", "void"] {
            for qualifier in ["base.MakeRoot()", "base . /* x.y , */ MakeRoot ( )"] {
                let files = chain_inputs(qualifier, returns);
                let graph = resolve_graph(&no_git_root(), &files);
                assert!(member_edges_named(&graph, "Host.cs", "Touch").is_empty());
                assert!(heuristic_member_edges_from(&graph, "Host.cs").is_empty());
            }
        }
    })
}

#[test]
fn extractor_comment_extras_ac_10_call_surrogate_normal_hop() {
    crate::test_process::run_test(None, || {
        let mut baseline = None;
        for qualifier in [
            "this.MakeRoot()",
            "this . MakeRoot ( )",
            "this./* x.y , */MakeRoot()",
        ] {
            let graph = resolve_graph(&no_git_root(), &chain_inputs(qualifier, "Root"));
            assert_eq!(
                member_edges_named(&graph, "Host.cs", "Touch"),
                [("App.Other", 1)]
            );
            assert!(heuristic_member_edges_from(&graph, "Host.cs").is_empty());
            let value = serde_json::to_value(graph).unwrap();
            if let Some(expected) = &baseline {
                assert_eq!(&value, expected);
            } else {
                baseline = Some(value);
            }
        }
    })
}

#[test]
fn extractor_comment_extras_ac_10_call_surrogate_ambiguous_hops_stay_silent() {
    crate::test_process::run_test(None, || {
        for owner in ["Factory", "Missing"] {
            let mut baseline = None;
            for qualifier in ["factory.MakeRoot()", "factory . /* x.y */ MakeRoot ( )"] {
                let host = format!("using A; using B; namespace App {{ public class Host {{ {owner} factory; void Run() {{ {qualifier}.Touch(); }} }} }}");
                let files = fragments_for(&[
                    ("A.cs", "namespace A { public class Factory { public Root MakeRoot() => null; } public class Root { public void Touch() {} } }"),
                    ("B.cs", "namespace B { public class Factory { public Root MakeRoot() => null; } public class Root { public void Touch() {} } }"),
                    ("Host.cs", &host),
                ]);
                let graph = resolve_graph(&no_git_root(), &files);
                assert_silent_tail(&graph);
                let value = serde_json::to_value(graph).unwrap();
                if let Some(expected) = &baseline {
                    assert_eq!(&value, expected);
                } else {
                    baseline = Some(value);
                }
            }
        }
    })
}

fn assert_silent_tail(graph: &Graph) {
    assert!(
        !graph.edges.iter().any(|edge| matches!(
            edge,
            Edge::UsesMember { from_file, member, .. }
                if from_file == "Host.cs" && member.as_deref() == Some("Touch")
        )),
        "{:?}",
        graph.edges
    );
}

#[test]
fn extractor_comment_extras_ac_10_extension_parameter_marker_keeps_static_call() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[
            ("Extensions.cs", "namespace App { public static class Extensions { public static string Shout(this string value) => value; } }"),
            ("Host.cs", "namespace App { public class Host { public void Run() { Extensions.Shout(\"x\"); } } }"),
        ]);
        let graph = resolve_graph(&no_git_root(), &files);
        assert_eq!(
            member_edges_named(&graph, "Host.cs", "Shout"),
            [("App.Extensions", 1)]
        );
    })
}

fn inputs(spaced: bool) -> Vec<(String, Fragment)> {
    [
        ("Options.cs", "namespace App { public class Options { public void Configure() {} } }"),
        ("Endpoint.cs", "namespace App { public class Endpoint { public void Bind() {} } }"),
        ("Registrar.cs", "using System; namespace App { public class Registrar { public void Route(string name, Action<Options, Endpoint> configure) {} } }"),
        ("Host.cs", "namespace App { public class Host { Registrar reg; public void Run() { reg.Route(\"main\", (o,e) => e.Bind()); reg.Route(\"alt\", (o,e) => o.Configure()); } } }"),
    ].into_iter().map(|(name, source)| {
        let mut extraction = crate::extract::extract(source);
        for def in &mut extraction.defs {
            for (_, overloads) in &mut def.method_params {
                for params in overloads {
                    for param in params {
                        if param.starts_with("Action<") {
                            *param = if spaced { "Action<Options, Endpoint>" } else { "Action<Options,Endpoint>" }.into();
                        }
                    }
                }
            }
        }
        (name.to_string(), crate::graph::fragment_from_extraction(&extraction))
    }).collect()
}

#[test]
fn extractor_comment_extras_ac_10_both_descriptor_spellings_preserve_answers() {
    crate::test_process::run_test(None, || {
        let tight = inputs(false);
        let spaced = inputs(true);
        assert_eq!(
            serde_json::to_value(&tight[3].1).unwrap(),
            serde_json::to_value(&spaced[3].1).unwrap()
        );
        let tight_graph = resolve_graph(&no_git_root(), &tight);
        let spaced_graph = resolve_graph(&no_git_root(), &spaced);
        for (member, target) in [("Configure", "App.Options"), ("Bind", "App.Endpoint")] {
            let base = member_edges_named(&tight_graph, "Host.cs", member);
            assert_eq!(base, [(target, 1)], "{member}");
            assert_eq!(
                member_edges_named(&spaced_graph, "Host.cs", member),
                base,
                "{member}"
            );
        }
        assert_eq!(
            serde_json::to_value(&tight_graph).unwrap(),
            serde_json::to_value(&spaced_graph).unwrap()
        );
    })
}
