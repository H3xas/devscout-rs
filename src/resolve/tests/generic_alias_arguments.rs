use super::*;

fn targets(types: &str, site: &str) -> Vec<String> {
    let graph = resolve_graph(
        &no_git_root(),
        &fragments_for(&[("Types.cs", types), ("Site.cs", site)]),
    );
    member_edges_named(&graph, "Site.cs", "Save")
        .into_iter()
        .map(|(to, _)| to.to_string())
        .collect()
}

#[test]
fn generic_alias_ac_4_argument_and_parameter_heads_resolve_the_written_generic() {
    crate::test_process::run_test(None, || {
        for alias in ["Other.Alias", "Ext.Alias"] {
            for alias_on_argument in [true, false] {
                let directive = format!("using Box = {alias}; using Lib;");
                let types = format!("{} namespace Lib {{ class Box<T> {{}} class Envelope<T> {{}} }} namespace Api {{ class Service {{ public void Save(Lib.Envelope<{}> value) {{}} }} }} namespace Other {{ class Alias<T> {{}} }}", if alias_on_argument { "" } else { &directive }, if alias_on_argument { "Other.Alias<int>" } else { "Box<int>" });
                let site = format!("{} namespace App {{ class Host {{ void Run(Api.Service s, Lib.Envelope<{}> value) {{ s.Save(value); }} }} }}", if alias_on_argument { &directive } else { "using Lib;" }, if alias_on_argument { "Box<int>" } else { "Other.Alias<int>" });
                assert!(
                    targets(&types, &site).is_empty(),
                    "{alias}, argument={alias_on_argument}"
                );
            }
        }
    })
}

#[test]
fn generic_alias_ac_4_external_head_fallback_preserves_arguments_and_arrays() {
    crate::test_process::run_test(None, || {
        for (arg, param, admits) in [
            ("Box<string>", "Ext.Alias<int>", false),
            ("Box<string>[]", "Ext.Alias<int>", false),
            ("Box<int>", "Box<string>", false),
            ("Box<int>[]", "Box<int>[]", true),
            ("Box<int>[]", "Box<int>", false),
            ("Box<int>", "Box<int>", true),
        ] {
            for alias_on_argument in [true, false] {
                let types = format!("{} namespace Lib {{ class Envelope<T> {{}} class Service {{ public void Save(Envelope<{}> value) {{}} }} }}", if alias_on_argument { "" } else { "using Box = Ext.Alias<int>;" }, if alias_on_argument { param } else { arg });
                let site = format!("{} using Lib; namespace App {{ class Host {{ void Run(Service s, Envelope<{}> value) {{ s.Save(value); }} }} }}", if alias_on_argument { "using Box = Ext.Alias<int>;" } else { "" }, if alias_on_argument { arg } else { param });
                assert_eq!(
                    !targets(&types, &site).is_empty(),
                    admits,
                    "{arg} -> {param}, argument={alias_on_argument}"
                );
            }
        }
    })
}

#[test]
fn generic_alias_ac_4_primitive_named_generic_head_keeps_the_written_count() {
    crate::test_process::run_test(None, || {
        let types = "namespace Lib { class String<T> {} class Envelope<T> {} class Service { public void Save(Envelope<Lib.String<int>> value) {} } }";
        assert_eq!(targets(types, "using String = Ext.Plain; using Lib; namespace App { class Host { void Run(Service s, Envelope<String<int>> value) { s.Save(value); } } }"), vec!["Lib.Service"]);
    })
}

#[test]
fn generic_alias_ac_4_matching_nested_generic_and_distinct_controls() {
    crate::test_process::run_test(None, || {
        for (param, admits) in [
            ("Lib.Box<int>[]", true),
            ("Lib.Box<string>[]", false),
            ("Other.Alias<int>[]", false),
        ] {
            let types = format!("namespace Lib {{ class Box<T> {{}} class Envelope<T> {{}} class Service {{ public void Save(Envelope<{param}> value) {{}} }} }} namespace Other {{ class Alias<T> {{}} }}");
            assert_eq!(!targets(&types, "using Box = Other.Alias; using Lib; namespace App { class Host { void Run(Service s, Envelope<Box<int>[]> value) { s.Save(value); } } }").is_empty(), admits, "{param}");
        }
    })
}

#[test]
fn generic_alias_ac_4_top_level_head_keeps_the_invariant_argument_check() {
    crate::test_process::run_test(None, || {
        let types = "using Box = Other.Plain; using Lib; namespace Lib { class Box<T> {} class Service { public void Save(Box<string> value) {} } } namespace Other { class Plain {} }";
        assert!(targets(types, "using Box = Other.Plain; using Lib; namespace App { class Host { void Run(Service s, Box<int> value) { s.Save(value); } } }").is_empty());
    })
}

#[test]
fn generic_alias_ac_4_non_alias_sibling_lookup_keeps_its_existing_admission() {
    crate::test_process::run_test(None, || {
        let types = "namespace Lib { class Box {} class Box<T> {} class Service { public void Save(Box<string> value) {} } }";
        assert_eq!(targets(types, "using Lib; namespace App { class Host { void Run(Service s, Box<int> value) { s.Save(value); } } }"), vec!["Lib.Service"]);
    })
}

#[test]
fn generic_alias_ac_5_non_generic_argument_and_closed_aliases_still_admit() {
    crate::test_process::run_test(None, || {
        let types = "namespace Lib { class Order {} class Box<T> {} class Envelope<T> {} class Service { public void Save(Envelope<Box<Order>> value) {} } }";
        for descriptor in ["Box<O>", "Closed"] {
            let site = format!("using O = Lib.Order; using Closed = Lib.Box<Lib.Order>; using Lib; namespace App {{ class Host {{ void Run(Service s, Envelope<{descriptor}> value) {{ s.Save(value); }} }} }}");
            assert_eq!(targets(types, &site), vec!["Lib.Service"]);
        }
    })
}
