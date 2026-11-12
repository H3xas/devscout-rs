use super::super::index::{build_def_index, DefIndex, OwnTypeParams};
use super::partial_explicit_fallback_cases::*;
use super::*;
use crate::graph::ExplicitMark;

#[derive(Debug, PartialEq)]
struct OverloadRecord {
    params: Vec<String>,
    file: String,
    arity: Option<(usize, i64)>,
    type_params: Option<TypeParamRecord>,
    explicit: bool,
}

#[derive(Debug, PartialEq)]
struct TypeParamRecord {
    count: usize,
    sites: Vec<Vec<(usize, i64)>>,
}

fn records(index: &DefIndex, id: &str, arity: usize, name: &str) -> Vec<OverloadRecord> {
    let idx = index.qualified_name_and_arity_to_def[&(id.into(), arity)];
    index.member_lists[idx].method_params[name]
        .iter()
        .map(|o| OverloadRecord {
            params: o.params.clone(),
            file: o.file.clone(),
            arity: o.arity,
            type_params: o
                .type_params
                .as_ref()
                .map(|OwnTypeParams { count, sites }| TypeParamRecord {
                    count: *count,
                    sites: sites.clone(),
                }),
            explicit: o.explicit,
        })
        .collect()
}

fn assert_control(files: &Files, unmarked: &Files) {
    let index = build_def_index(files);
    let actual = records(&index, "App.Pick", 0, "Send");
    assert!(!actual.is_empty());
    assert_eq!(
        actual,
        records(&build_def_index(unmarked), "App.Pick", 0, "Send")
    );
    assert!(actual.iter().all(|o| !o.explicit));
    assert!(index.member_lists[def_index(&index, "App.Pick")]
        .unknown_explicit_names
        .contains(&"Send".into()));
}

fn refused(mark: ExplicitMark) {
    let mut files = partial_files(
        "public void Send(Widget w) { } public void Send(int n) { }",
        "void I.Send(Gadget g) { }",
    );
    first_pick(&mut files)
        .explicit_overloads
        .insert("Send".into(), mark);
    both_orders(files, assert_control);
}

#[test]
fn partial_explicit_fallback_ac_1_non_positions() {
    crate::test_process::run_test(None, || {
        for value in [
            serde_json::json!("positions"),
            serde_json::json!([-1]),
            serde_json::json!({"at": 0}),
            serde_json::Value::Null,
        ] {
            refused(ExplicitMark::Unreadable(value));
        }
    })
}

#[test]
fn partial_explicit_fallback_ac_1_empty() {
    crate::test_process::run_test(None, || {
        refused(ExplicitMark::Positions(vec![]));
    })
}

#[test]
fn partial_explicit_fallback_ac_1_nonascending() {
    crate::test_process::run_test(None, || {
        for positions in [vec![0, 0], vec![1, 0]] {
            refused(ExplicitMark::Positions(positions));
        }
    })
}

#[test]
fn partial_explicit_fallback_ac_1_out_of_range() {
    crate::test_process::run_test(None, || {
        for positions in [vec![2], vec![99]] {
            refused(ExplicitMark::Positions(positions));
        }
    })
}

#[test]
fn partial_explicit_fallback_ac_1_missing_overloads() {
    crate::test_process::run_test(None, || {
        let mut files = partial_files("public void Other() { }", "void I.Send(Gadget g) { }");
        first_pick(&mut files)
            .explicit_overloads
            .insert("Send".into(), ExplicitMark::Positions(vec![0]));
        assert!(first_pick(&mut files).method_params.get("Send").is_none());
        both_orders(files, assert_control);
    })
}

#[test]
fn partial_explicit_fallback_ac_1_reserved() {
    crate::test_process::run_test(None, || {
        let mut files = partial_files(
            "public void Send(Widget w) { }",
            "void I.Send(Gadget g) { }",
        );
        let d = first_pick(&mut files);
        d.method_params
            .insert("@variant".into(), vec![vec!["Widget".into()]]);
        d.explicit_overloads
            .insert("@variant".into(), ExplicitMark::Positions(vec![0]));
        both_orders(files, |files, _| {
            let index = build_def_index(files);
            let pick = def_index(&index, "App.Pick");
            assert_eq!(
                index.member_lists[pick].unknown_explicit_names,
                vec!["@variant"]
            );
            assert!(!index.member_lists[pick].method_params["@variant"][0].explicit);
            assert!(index.member_lists[pick].method_params["Send"]
                .iter()
                .any(|o| o.explicit));
        });
    })
}

#[test]
fn partial_explicit_fallback_ac_2_duplicates_keep_the_control_file_and_range() {
    crate::test_process::run_test(None, || {
        let mut files = partial_files(
            "void I.Send<T>(T value, int n = 0) { }",
            "public void Send<T>(T value, int n) { }",
        );
        files[1].1.defs[0]
            .explicit_overloads
            .insert("Send".into(), ExplicitMark::Positions(vec![99]));
        for order in [[0, 1], [1, 0]] {
            let ordered = order.map(|i| files[i].clone()).to_vec();
            let unmarked = control(&ordered, "App.Pick", 0, "Send");
            assert_control(&ordered, &unmarked);
            let index = build_def_index(&ordered);
            let retained =
                &index.member_lists[def_index(&index, "App.Pick")].method_params["Send"][0];
            assert_eq!(retained.file, ordered[0].0);
            assert_eq!(
                retained.arity,
                Some(if order[0] == 0 { (1, 2) } else { (2, 2) })
            );
            assert_eq!(retained.type_params.as_ref().unwrap().count, 1);
            assert_eq!(
                retained.type_params.as_ref().unwrap().sites,
                vec![vec![(0, -1)], vec![]]
            );
        }
    })
}

#[test]
fn partial_explicit_fallback_ac_2_three_parts_all_permutations() {
    crate::test_process::run_test(None, || {
        let mut files = partial_files("void I.Send(int n = 0) { }", "public void Send(int n) { }");
        files.extend(fragments_for(&[(
            "App/Damage.cs",
            "namespace App; public partial class Pick { public void Send(string text) { } }",
        )]));
        files[2].1.defs[0]
            .explicit_overloads
            .insert("Send".into(), ExplicitMark::Positions(vec![99]));
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let ordered = order.map(|i| files[i].clone()).to_vec();
            assert_control(&ordered, &control(&ordered, "App.Pick", 0, "Send"));
            let index = build_def_index(&ordered);
            let overloads =
                &index.member_lists[def_index(&index, "App.Pick")].method_params["Send"];
            assert_eq!(overloads.len(), 2);
            let retained = overloads.iter().find(|o| o.params == ["int"]).unwrap();
            let expected = order.into_iter().find(|&i| i != 2).unwrap();
            assert_eq!(retained.file, files[expected].0);
            assert_eq!(
                retained.arity,
                Some(if expected == 0 { (0, 1) } else { (1, 1) })
            );
        }
    })
}

#[test]
fn partial_explicit_fallback_ac_4_isolates_names_namespaces_and_generic_arities() {
    crate::test_process::run_test(None, || {
        let mut files = partial_files(
            "public void Send(Widget w) { } public void Other(Widget w) { }",
            "void I.Send(Gadget g) { } void I.Other(Gadget g) { }",
        );
        files.extend(fragments_for(&[("Other/Types.cs", "namespace Other { public class Pick { public void Send(Widget w) { } void I.Send(Gadget g) { } } } namespace App { public class Pick<T> { public void Send(Widget w) { } void I.Send(Gadget g) { } } }")]));
        damage(&mut files, "Send");
        both_orders(files, |files, unmarked| {
            assert_control(files, unmarked);
            let index = build_def_index(files);
            for (id, arity, name) in [
                ("App.Pick", 0, "Other"),
                ("Other.Pick", 0, "Send"),
                ("App.Pick", 1, "Send"),
            ] {
                let records = records(&index, id, arity, name);
                assert_eq!(records.len(), 2);
                assert_eq!(records.iter().filter(|o| o.explicit).count(), 1);
                let idx = index.qualified_name_and_arity_to_def[&(id.into(), arity)];
                assert!(!index.member_lists[idx]
                    .unknown_explicit_names
                    .contains(&name.into()));
            }
        });
    })
}

#[test]
fn partial_explicit_fallback_ac_4_readable_groups_keep_their_lookup_behavior() {
    crate::test_process::run_test(None, || {
        let files = partial_files(
            "public void Send(Widget w) { }",
            "void I.Send(Gadget g) { }",
        );
        both_orders(files, |files, _| {
            let index = build_def_index(files);
            let overloads =
                &index.member_lists[def_index(&index, "App.Pick")].method_params["Send"];
            let lookup = super::super::explicit_overloads::lookup(overloads);
            assert_eq!(lookup.len(), 1);
            assert_eq!(lookup[0].params, ["Widget"]);
        });
        let files = partial_files("void I.Send(Widget w) { }", "void J.Send(Gadget g) { }");
        both_orders(files, |files, _| {
            let index = build_def_index(files);
            let overloads =
                &index.member_lists[def_index(&index, "App.Pick")].method_params["Send"];
            assert!(overloads.iter().all(|o| o.explicit));
            assert_eq!(super::super::explicit_overloads::lookup(overloads).len(), 2);
        });
    })
}

#[test]
fn partial_explicit_fallback_ac_4_loaded_fragments_recompute_refusal() {
    crate::test_process::run_test(None, || {
        let mut files = partial_files(
            "public void Send(Widget w) { }",
            "void I.Send(Gadget g) { }",
        );
        damage(&mut files, "Send");
        let loaded: Files = serde_json::from_slice(&serde_json::to_vec(&files).unwrap()).unwrap();
        both_orders(loaded, |files, unmarked| {
            assert_control(files, unmarked);
            let index = build_def_index(unmarked);
            assert!(index.member_lists[def_index(&index, "App.Pick")]
                .unknown_explicit_names
                .is_empty());
        });
    })
}

#[test]
fn partial_explicit_fallback_ac_5_original_graph_regression() {
    crate::test_process::run_test(None, || {
        let mut files = fragments_for(&[
            ("App/First.cs", "namespace App; public class Widget { } public class Gadget { } public interface I { void Send(Gadget g); } public class Base { public void Send(Gadget g) { } } public partial class Pick : Base, I { public void Send(Widget w) { } }"),
            ("App/Second.cs", "namespace App; public partial class Pick { void I.Send(Gadget g) { } }"),
            ("Use/Run.cs", "namespace App; public class Runner { public void Run(Pick p, Gadget gadget) { p.Send(gadget); } }"),
        ]);
        damage(&mut files, "Send");
        both_orders(files, |files, unmarked| {
            let expected = precise_targets(unmarked, "Use/Run.cs", "Send");
            assert_eq!(expected, ["App.Pick"]);
            assert_eq!(precise_targets(files, "Use/Run.cs", "Send"), expected);
        });
    })
}
