use super::*;
use crate::graph::ExplicitMark;

const P4_EXPLICIT_LAST: &str = "namespace App;\n\
    public interface IPick { void Choose(double left, int right); }\n\
    public class Pick : IPick\n\
    {\n\
    \tpublic void Choose(int left, double right) { }\n\
    \tvoid IPick.Choose(double left, int right) { }\n\
    }\n";

const P4_EXPLICIT_FIRST: &str = "namespace App;\n\
    public interface IPick { void Choose(double left, int right); }\n\
    public class Pick : IPick\n\
    {\n\
    \tvoid IPick.Choose(double left, int right) { }\n\
    \tpublic void Choose(int left, double right) { }\n\
    }\n";

const P4_RUNNER: &str =
    "namespace App { public class Runner { public void Run(Pick p) { p.Choose(1, 1); } } }";

fn precise_edges(source: &[(&str, &str)], from: &str, member: &str) -> Vec<(String, usize)> {
    let graph = resolve_graph(&no_git_root(), &fragments_for(source));
    graph
        .edges
        .iter()
        .filter_map(|edge| match edge {
            Edge::UsesMember {
                from_file,
                from_line,
                member: Some(name),
                to,
                heuristic: false,
                ..
            } if from_file == from && name == member => Some((to.clone(), *from_line)),
            _ => None,
        })
        .collect()
}

fn crossed_files() -> Vec<(String, Fragment)> {
    fragments_for(&[
        (
            "Domain/Pick.cs",
            "namespace App { public class Pick { public void Choose(int left, double right) { } public void Choose(double left, int right) { } } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Pick p) { p.Choose(1, 1); } } }",
        ),
    ])
}

/// The crossed pair with one mark planted on `Choose`, so a refused mark is
/// observable: the control keeps no precise edge.
fn crossed_with_mark(mark: ExplicitMark) -> Vec<(String, Fragment)> {
    let mut files = crossed_files();
    let mut fragment = files[0].1.clone();
    fragment.defs[0]
        .explicit_overloads
        .insert("Choose".to_string(), mark);
    files[0].1 = fragment;
    files
}

fn precise_choose_targets(files: &[(String, Fragment)]) -> Vec<String> {
    let graph = resolve_graph(&no_git_root(), files);
    graph
        .edges
        .iter()
        .filter_map(|edge| match edge {
            Edge::UsesMember {
                from_file,
                member: Some(name),
                to,
                heuristic: false,
                ..
            } if from_file == "Use/Run.cs" && name == "Choose" => Some(to.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn explicit_overloads_ac_1_p4_keeps_its_precise_edge_with_the_explicit_declaration_last() {
    crate::test_process::run_test(None, || {
        let files = [
            ("Domain/Pick.cs", P4_EXPLICIT_LAST),
            ("Use/Run.cs", P4_RUNNER),
        ];
        assert_eq!(
            precise_edges(&files, "Use/Run.cs", "Choose"),
            vec![("App.Pick".to_string(), 1)],
            "one precise uses-member edge to the declaring class"
        );
    })
}

#[test]
fn explicit_overloads_ac_1_p4_keeps_its_precise_edge_with_the_explicit_declaration_first() {
    crate::test_process::run_test(None, || {
        let files = [
            ("Domain/Pick.cs", P4_EXPLICIT_FIRST),
            ("Use/Run.cs", P4_RUNNER),
        ];
        assert_eq!(
            precise_edges(&files, "Use/Run.cs", "Choose"),
            vec![("App.Pick".to_string(), 1)]
        );
    })
}

#[test]
fn explicit_overloads_ac_1_a_this_receiver_inside_the_type_keeps_its_precise_edge() {
    crate::test_process::run_test(None, || {
        let files = [(
            "Domain/Pick.cs",
            "namespace App;\n\
         public interface IPick { void Choose(double left, int right); }\n\
         public class Pick : IPick\n\
         {\n\
         \tpublic void Choose(int left, double right) { this.Choose(1, 1); }\n\
         \tvoid IPick.Choose(double left, int right) { }\n\
         }\n",
        )];
        let graph = resolve_graph(&no_git_root(), &fragments_for(&files));
        let edges: Vec<(&str, usize, bool)> = graph
            .edges
            .iter()
            .filter_map(|edge| match edge {
                Edge::UsesMember {
                    from_file,
                    from_line,
                    member: Some(name),
                    to,
                    heuristic,
                    ..
                } if from_file == "Domain/Pick.cs" && name == "Choose" && to == "App.Pick" => {
                    Some((to.as_str(), *from_line, *heuristic))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            edges,
            vec![("App.Pick", 5, false)],
            "the this-shaped call keeps one precise edge at the call line"
        );
    })
}

#[test]
fn explicit_overloads_ac_2_the_veto_still_fires_beside_an_explicit_overload() {
    crate::test_process::run_test(None, || {
        let files = [
            (
                "Domain/Pick.cs",
                "namespace App;\n\
             public interface IPick { void Choose(int left, int right); }\n\
             public class Pick : IPick\n\
             {\n\
             \tpublic void Choose(int left, double right) { }\n\
             \tpublic void Choose(double left, int right) { }\n\
             \tvoid IPick.Choose(int left, int right) { }\n\
             }\n",
            ),
            ("Use/Run.cs", P4_RUNNER),
        ];
        assert!(
            precise_edges(&files, "Use/Run.cs", "Choose").is_empty(),
            "lookup does not find the explicit (int, int), and the public pair is ambiguous"
        );

        let control = [
        (
            "Domain/Pick.cs",
            "namespace App { public class Pick { public void Choose(int left, double right) { } public void Choose(double left, int right) { } } }",
        ),
        ("Use/Run.cs", P4_RUNNER),
    ];
        assert!(
            precise_edges(&control, "Use/Run.cs", "Choose").is_empty(),
            "the same type without the explicit member answers the same way"
        );
    })
}

#[test]
fn explicit_overloads_ac_3_an_interface_receiver_keeps_its_interface_member() {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Pick.cs",
            "namespace App;\n\
             public interface IPick { void Choose(double left, int right); }\n\
             public class Pick : IPick { void IPick.Choose(double left, int right) { } }\n",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(IPick ip) { ip.Choose(1, 1); } } }",
        ),
    ];
        assert_eq!(
            precise_edges(&files, "Use/Run.cs", "Choose"),
            vec![("App.IPick".to_string(), 1)],
            "the interface owner declares the one overload lookup finds"
        );
    })
}

#[test]
fn explicit_overloads_ac_3_a_crossed_interface_keeps_no_precise_edge() {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Pick.cs",
            "namespace App;\n\
             public interface IPick { void Choose(int left, double right); void Choose(double left, int right); }\n\
             public class Pick : IPick\n\
             {\n\
             \tvoid IPick.Choose(int left, double right) { }\n\
             \tvoid IPick.Choose(double left, int right) { }\n\
             }\n",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(IPick ip) { ip.Choose(1, 1); } } }",
        ),
    ];
        assert!(
            precise_edges(&files, "Use/Run.cs", "Choose").is_empty(),
            "the crossed pair on the interface is ambiguous, exactly as C# reports"
        );
    })
}

#[test]
fn explicit_overloads_ac_4_a_partial_class_keeps_the_lookup_overload_in_both_file_orders() {
    crate::test_process::run_test(None, || {
        let public_part = "namespace App { public partial class X : System.IDisposable { public void Dispose() { } } }";
        let explicit_part =
        "namespace App { public partial class X : System.IDisposable { void System.IDisposable.Dispose() { } } }";
        let runner =
            "namespace App { public class Runner { public void Run(X x) { x.Dispose(); } } }";
        for parts in [[public_part, explicit_part], [explicit_part, public_part]] {
            let files = [
                ("Domain/A.cs", parts[0]),
                ("Domain/B.cs", parts[1]),
                ("Use/Run.cs", runner),
            ];
            let merged = build_def_index(&fragments_for(&files));
            let def = merged
                .defs
                .iter()
                .position(|d| d.name == "X")
                .expect("X def present");
            let overloads = merged.member_lists[def]
                .method_params
                .get("Dispose")
                .expect("Dispose overloads present");
            assert_eq!(overloads.len(), 1, "the duplicate parameter list merges");
            assert!(!overloads[0].explicit, "the lookup overload wins the merge");
            assert_eq!(
                precise_edges(&files, "Use/Run.cs", "Dispose"),
                vec![("App.X".to_string(), 1)],
                "the call keeps its precise edge in this order"
            );
        }
    })
}

#[test]
fn explicit_overloads_ac_4_one_part_declaring_both_keeps_the_lookup_overload() {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/X.cs",
            "namespace App { public class X : System.IDisposable { public void Dispose() { } void System.IDisposable.Dispose() { } } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(X x) { x.Dispose(); } } }",
        ),
    ];
        assert_eq!(
            precise_edges(&files, "Use/Run.cs", "Dispose"),
            vec![("App.X".to_string(), 1)]
        );
    })
}

#[test]
fn explicit_overloads_ac_4_p4_split_across_partial_parts_keeps_the_edge_in_both_orders() {
    crate::test_process::run_test(None, || {
        let public_part =
        "namespace App { public partial class Pick : IPick { public void Choose(int left, double right) { } } }";
        let explicit_part =
        "namespace App { public partial class Pick : IPick { void IPick.Choose(double left, int right) { } } }";
        let interface =
            "namespace App { public interface IPick { void Choose(double left, int right); } }";
        for parts in [[public_part, explicit_part], [explicit_part, public_part]] {
            let files = [
                ("Domain/IPick.cs", interface),
                ("Domain/A.cs", parts[0]),
                ("Domain/B.cs", parts[1]),
                ("Use/Run.cs", P4_RUNNER),
            ];
            assert_eq!(
                precise_edges(&files, "Use/Run.cs", "Choose"),
                vec![("App.Pick".to_string(), 1)],
                "the merged lookup view holds the public overload in this order"
            );
        }
    })
}

#[test]
fn explicit_overloads_ac_8_a_refused_mark_leaves_the_classifier_open() {
    crate::test_process::run_test(None, || {
        assert!(
            precise_choose_targets(&crossed_files()).is_empty(),
            "control: the unmarked crossed pair keeps the veto"
        );
        for mark in [
            ExplicitMark::Positions(vec![2]),
            ExplicitMark::Positions(vec![1, 1]),
            ExplicitMark::Positions(vec![1, 0]),
            ExplicitMark::Positions(Vec::new()),
            ExplicitMark::Unreadable(serde_json::json!("two")),
            ExplicitMark::Unreadable(serde_json::json!([-1])),
        ] {
            let files = crossed_with_mark(mark.clone());
            assert_eq!(
                precise_choose_targets(&files),
                vec!["App.Pick".to_string()],
                "{mark:?} is refused, so the name is unknown and the classifier abstains"
            );
        }
    })
}

#[test]
fn explicit_overloads_ac_8_a_name_with_no_overloads_and_a_reserved_key_are_unknown() {
    crate::test_process::run_test(None, || {
        let mut files = fragments_for(&[
            ("Domain/Pick.cs", P4_EXPLICIT_LAST),
            ("Use/Run.cs", P4_RUNNER),
        ]);
        let mut fragment = files[0].1.clone();
        let pick = fragment
            .defs
            .iter()
            .position(|d| d.name == "Pick")
            .expect("Pick def present");
        fragment.defs[pick]
            .explicit_overloads
            .insert("Ghost".to_string(), ExplicitMark::Positions(vec![0]));
        fragment.defs[pick]
            .explicit_overloads
            .insert("@variant".to_string(), ExplicitMark::Positions(vec![0]));
        let marks = super::super::explicit_overloads::readable_marks(&fragment.defs[pick]);
        assert!(marks
            .positions
            .get("Choose")
            .is_some_and(|at| at.as_slice() == [1]));
        assert_eq!(
            marks.unknown,
            vec!["Ghost".to_string(), "@variant".to_string()]
        );
        files[0].1 = fragment;
        let graph = resolve_graph(&no_git_root(), &files);
        assert_eq!(
            graph
                .edges
                .iter()
                .filter_map(|edge| match edge {
                    Edge::UsesMember {
                        from_file,
                        member: Some(name),
                        to,
                        heuristic: false,
                        ..
                    } if from_file == "Use/Run.cs" && name == "Choose" => Some(to.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            vec!["App.Pick".to_string()],
            "the readable Choose mark still narrows the view for the call"
        );
    })
}

#[test]
fn explicit_overloads_ac_8_a_non_object_mark_map_fails_the_fragment() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[("Domain/Pick.cs", P4_EXPLICIT_LAST)]);
        let mut value = serde_json::to_value(&files[0].1).expect("fragment serializes");
        value["defs"][0]["explicitOverloads"] = serde_json::json!(5);
        assert!(
            serde_json::from_value::<Fragment>(value).is_err(),
            "a non-object mark map is not a readable fragment, so the cache is re-extracted"
        );
    })
}
