use super::own_member_calls::{assert_edges, edges_of};

#[test]
fn own_member_reads_ac_7_a_read_binds_the_type_that_declares_the_name() {
    crate::test_process::run_test(None, || {
        assert_edges(&[
            (
                "private field, twice",
                &[("A.cs", "namespace N;\nclass C {\n  private int _x;\n  int Go() => _x;\n  int Do() { return _x; }\n}")],
                "_x",
                &["N.C:4", "N.C:5"],
            ),
            (
                "constant",
                &[("A.cs", "namespace N; class C { const int Max = 3; int Go() => Max; }")],
                "Max",
                &["N.C:1"],
            ),
            (
                "property of another part",
                &[
                    ("A.cs", "namespace N; partial class C { int Go() => Total; }"),
                    ("B.cs", "namespace N; partial class C { int Total { get; } }"),
                ],
                "Total",
                &["N.C:1"],
            ),
            (
                "inherited property",
                &[
                    ("A.cs", "namespace N; class C : B { int Go() => Total; }"),
                    ("B.cs", "namespace N; class B : R {} class R { protected int Total { get; } }"),
                ],
                "Total",
                &["N.R:1"],
            ),
            (
                "override",
                &[("A.cs", "namespace N; class C : B { public override int Total => 1; int Go() => Total; } class B { public virtual int Total => 0; }")],
                "Total",
                &["N.C:1"],
            ),
            (
                "outer constant",
                &[("A.cs", "namespace N; class C { const int Max = 3; class D { int Go() => Max; } }")],
                "Max",
                &["N.C:1"],
            ),
            (
                "own field beside an unread base",
                &[("A.cs", "namespace N; class C : Outside { int _x; int Go() => _x; }")],
                "_x",
                &["N.C:1"],
            ),
            (
                "value named like its type",
                &[("A.cs", "namespace N; class C { Status Status { get; } Status Go() => Status; } enum Status { Active }")],
                "Status",
                &["N.C:1"],
            ),
            (
                "qualifier with another type name",
                &[("A.cs", "namespace N; class C { string Title { get; } int Go() => Title.Length; }")],
                "Title",
                &["N.C:1"],
            ),
        ]);
    })
}

#[test]
fn own_member_reads_ac_7_an_unproven_owner_gives_no_edge() {
    crate::test_process::run_test(None, || {
        assert_edges(&[
            (
                "path in a property pattern",
                &[("A.cs", "namespace N; class Graph { Group[] Chains; bool Go(Group g) => g is not { Chains.Count: > 0 }; } class Group { public Row[] Chains; }")],
                "Chains",
                &[],
            ),
            (
                "type in a pattern",
                &[("A.cs", "namespace N; class C { Row Events; bool Go(object e) => e is Events.Placed && e != null; }")],
                "Events",
                &[],
            ),
            (
                "type before a condition",
                &[("A.cs", "namespace N; class C { Row Placed; bool Go(object e) => e is Placed && e != null; }")],
                "Placed",
                &[],
            ),
            (
                "params parameter of a constructor",
                &[("A.cs", "namespace N; class C { int[] items; C(params int[] items) { this.items2 = items; } }")],
                "items",
                &[],
            ),
            (
                "params parameter of a lambda",
                &[("A.cs", "namespace N; class C { int[] items; void Go() { Use((params int[] items) => items.Length); } }")],
                "items",
                &[],
            ),
            (
                "variable of a generic pattern",
                &[("A.cs", "namespace N; class C { int[] items; void Go(object o) { if (o is Q.Box<Row> items) Use(items); } }")],
                "items",
                &[],
            ),
            (
                "variables of a negated deconstruction",
                &[("A.cs", "namespace N; class C { int[] items; void Go(object o) { if (o is not var (items, n)) return; Use(items); } }")],
                "items",
                &[],
            ),
            (
                "type named by a using alias",
                &[("A.cs", "using Kind = N.RealKind; namespace N { class C { RealKind Kind; int Go() => Kind.Make(); } class RealKind { public static int Make() => 1; } }")],
                "Kind",
                &[],
            ),
            (
                "member the parser cannot read",
                &[("A.cs", "namespace N; class C { int[] items; void Go(C c) { c?.items = null; Use(items); } }")],
                "items",
                &[],
            ),
            (
                "qualifier named like its type",
                &[("A.cs", "namespace N; class C { Status Status { get; } object Go() => Status.Active; } enum Status { Active }")],
                "Status",
                &[],
            ),
            (
                "qualifier named like a type outside the index",
                &[("A.cs", "namespace N; class C { Guid Guid { get; } object Go() => Guid.Empty; }")],
                "Guid",
                &[],
            ),
            (
                "method group",
                &[("A.cs", "namespace N; class C { void M() {} void Go() { Use(M); } }")],
                "M",
                &[],
            ),
            (
                "method group beside an outer property",
                &[("A.cs", "namespace N; class C { static int M => 1; class D { void M() {} void Go() { Use(M); } } }")],
                "M",
                &[],
            ),
            (
                "nested type beside an outer property",
                &[("A.cs", "namespace N; class C { static D M => null; class D { enum M { A } object Go() => M.A; } }")],
                "M",
                &[],
            ),
            (
                "inner type with an unread base",
                &[("A.cs", "namespace N; class C { const int Max = 3; class D : Outside { int Go() => Max; } }")],
                "Max",
                &[],
            ),
            (
                "private field of a base",
                &[("A.cs", "namespace N; class C : B { int Go() => _x; } class B { private int _x; }")],
                "_x",
                &[],
            ),
            (
                "property of an implemented interface",
                &[("A.cs", "namespace N; class C : I { int Go() => Total; } interface I { int Total => 1; }")],
                "Total",
                &[],
            ),
            (
                "explicit implementation",
                &[("A.cs", "namespace N; class C : I { int I.Total => 1; int Go() => Total; } interface I { int Total { get; } }")],
                "Total",
                &[],
            ),
            (
                "two base interfaces",
                &[("A.cs", "namespace N; interface I : J, K { int Go() => Total; } interface J { int Total { get; } } interface K { int Total { get; } }")],
                "Total",
                &[],
            ),
            (
                "using static",
                &[("A.cs", "using static N.Tools; namespace P; class C { int Go() => Max; }"), ("T.cs", "namespace N; static class Tools { public const int Max = 1; }")],
                "Max",
                &[],
            ),
            (
                "a unique property elsewhere is no guess",
                &[("A.cs", "namespace N; class C { int Go() => Total; }"), ("T.cs", "namespace N; class D { public int Total { get; } }")],
                "Total",
                &[],
            ),
        ]);
    })
}

#[test]
fn own_member_reads_ac_7_a_generic_loop_declaration_hides_its_variable_only() {
    crate::test_process::run_test(None, || {
        for declaration in [
            "Box<Item> x",
            "Box<Box<Item>> x",
            "Box<Box<Box<Item>>> x",
            "Box<Box<Item>[]> x",
            "Box<Box<(Item, int)>> x",
            "N.Box<Box<Box<Item>>> x",
            "ref Box<Item> x",
            "ref Box<Box<Item>> x",
            "ref Box<Box<Box<Item>>> x",
        ] {
            let source = format!(
                "class C {{\nobject Item; object x; object Box; object rows;\nobject F() {{ foreach ({declaration}\nin rows)\nreturn Use(x,\nItem); }}\nobject G() {{ foreach ({declaration}\nin x)\nreturn 1; }} }}"
            );
            let edges = |member: &str| edges_of(&[("A.cs", &source)], member);
            assert_eq!(edges("Item"), vec!["C:6"], "{declaration}");
            assert_eq!(edges("x"), vec!["C:8"], "{declaration}");
            assert_eq!(edges("rows"), vec!["C:4"], "{declaration}");
            let mut of_a_type_name = edges("Box").into_iter();
            assert!(of_a_type_name.all(|edge| edge.ends_with(" guess")));
        }
    })
}

#[test]
fn own_member_reads_ac_7_a_lost_end_of_a_nested_type_gives_no_edge_to_the_outer_one() {
    crate::test_process::run_test(None, || {
        let torn = "void Go() { _next?.K = 0; }";
        let edges = |source: &str, member: &str| edges_of(&[("A.cs", source)], member);
        for later in [
            "int Size() => N;",
            "void Size() { Use(N); }",
            "int Size() { var a = 1; return N; }",
            "class Deep { int Size() => N; }",
            "class Deep { class Deeper { int Size() => N; } }",
        ] {
            let source = format!(
                "class Pool {{ int N; class Lease {{ Lease _next; int K; int N; {torn} {later} }} }}"
            );
            assert_eq!(edges(&source, "N"), Vec::<String>::new(), "{later}");
        }
        let calls = format!(
            "class Pool {{ void M() {{}} class Lease {{ Lease _next; int K; int N; {torn} void M() {{}} void Run() {{ M(); }} }} }}"
        );
        assert_eq!(edges(&calls, "M"), Vec::<String>::new());
        for body in [
            format!("int Size() => N; class Lease {{ Lease _next; int K; {torn} int N; }}"),
            "Pool _next; int K; int Size() => N; void Go() { _next?.K = 0; int N = 1; }"
                .to_string(),
        ] {
            let source =
                format!("class Root {{ protected int N; }} class Pool : Root {{ {body} }}");
            assert_eq!(edges(&source, "N"), Vec::<String>::new(), "{body}");
        }
        let lost = format!("class Lease {{ Lease _next; int K; {torn} public static int N; }}");
        for (heir, pool) in [
            ("class Heir : Pool { int Size() => N; }", lost.clone()),
            ("", format!("class Early {{ int Size() => N; }} {lost}")),
        ] {
            let source = format!(
                "class Root {{ protected static int N; }} class Pool : Root {{ {pool} }} {heir}"
            );
            assert_eq!(edges(&source, "N"), Vec::<String>::new(), "{source}");
        }
    })
}

#[test]
fn own_member_reads_ac_7_a_lost_end_leaves_the_other_members_searchable() {
    crate::test_process::run_test(None, || {
        let edges = |source: &str| edges_of(&[("A.cs", source)], "N");
        let torn = "class Lease { Lease _next; int K; int N; void Go() { _next?.K = 0; } }";
        for (source, target) in [
            (format!("class Pool {{ int N; int Size() => N; {torn} }}"), "Pool:1"),
            (
                format!("class Pool {{ {torn} class Deep {{ int N; int Size() => N; }} }}"),
                "Deep:1",
            ),
            (
                format!("class Top {{ class Pool {{ {torn} class Deep {{ int N; int Size() => N; }} }} }}"),
                "Top+Deep:1",
            ),
            (
                format!("namespace A {{ class Pool {{ {torn} }} class Deep {{ int N; int Size() => N; }} }}"),
                "Deep:1",
            ),
            (
                "class Pool { Pool _next; int K; int Size() => N; int N { set { _next?.K = value; } } }".to_string(),
                "Pool:1",
            ),
            (
                format!("class Pool {{ {torn} }} class Heir : Pool {{ int N; int Size() => N; }}"),
                "Heir:1",
            ),
            (
                "class Pool { int N; class Lease { int Bad = ; } int Size() => N; }".to_string(),
                "Pool:1",
            ),
            (
                "class Pool { int N; class Lease { Lease _next; int K; void Go() { _next?.K = 0; Use(K); } } int Size() => N; }".to_string(),
                "Pool:1",
            ),
        ] {
            assert_eq!(edges(&source), vec![target], "{source}");
        }
    })
}
