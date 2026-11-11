use super::*;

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
    let tight = inputs(false);
    let spaced = inputs(true);
    assert_eq!(
        serde_json::to_value(&tight[3].1).unwrap(),
        serde_json::to_value(&spaced[3].1).unwrap()
    );
    let tight_graph = resolve_graph(&no_git_root(), &tight);
    let spaced_graph = resolve_graph(&no_git_root(), &spaced);
    for member in ["Configure", "Bind"] {
        let base = member_edges_named(&tight_graph, "Host.cs", member);
        assert_eq!(base.len(), 1, "{member}");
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
}
