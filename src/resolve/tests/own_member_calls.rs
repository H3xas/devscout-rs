use super::*;

/// Every member edge of `member` from `A.cs`, precise or not, as
/// (target, line), with the guessed ones marked.
fn edges_of(files: &[(&str, &str)], member: &str) -> Vec<String> {
    let graph = resolve_graph(&no_git_root(), &fragments_for(files));
    graph
        .edges
        .iter()
        .filter_map(|edge| match edge {
            Edge::UsesMember {
                from_file,
                from_line,
                to,
                heuristic,
                member: Some(name),
                ..
            } if from_file == "A.cs" && name == member => Some(format!(
                "{to}:{from_line}{}",
                if *heuristic { " guess" } else { "" }
            )),
            _ => None,
        })
        .collect()
}

pub(super) fn assert_edges(cases: &[(&str, &[(&str, &str)], &str, &[&str])]) {
    for (label, files, member, expected) in cases {
        assert_eq!(edges_of(files, member), *expected, "{label}");
    }
}

#[test]
fn own_member_calls_ac_1_a_call_binds_the_type_that_declares_the_method() {
    crate::test_process::run_test(None, || {
        assert_edges(&[
            (
                "public",
                &[("A.cs", "namespace N;\nclass C {\n  public void M() {}\n  void Go() { M(); }\n}")],
                "M",
                &["N.C:4"],
            ),
            (
                "private static",
                &[("A.cs", "namespace N;\nclass C {\n  private static int M(int x) => x;\n  int Go() => M(1);\n}")],
                "M",
                &["N.C:4"],
            ),
            (
                "written type argument",
                &[("A.cs", "namespace N; class C { void M<T>() {} void Go() { M<int>(); } }")],
                "M",
                &["N.C:1"],
            ),
            (
                "another part of the type",
                &[
                    ("A.cs", "namespace N; partial class C { void Go() { M(); } }"),
                    ("B.cs", "namespace N; partial class C { void M() {} }"),
                ],
                "M",
                &["N.C:1"],
            ),
            (
                "inherited and protected",
                &[
                    ("A.cs", "namespace N; class C : B { void Go() { M(); } }"),
                    ("B.cs", "namespace N; class B : R {} class R { protected void M() {} }"),
                ],
                "M",
                &["N.R:1"],
            ),
            (
                "inside a lambda",
                &[("A.cs", "namespace N; class C { void M() {} void Go() { Use(() => M()); } }")],
                "M",
                &["N.C:1"],
            ),
            (
                "outer type",
                &[("A.cs", "namespace N; class C { static void M() {} class D { void Go() { M(); } } }")],
                "M",
                &["N.C:1"],
            ),
            (
                "generic type beside its plain sibling",
                &[("A.cs", "namespace N; class C { } class C<T> { void M() {} void Go() { M(); } }")],
                "M",
                &["N.C:1"],
            ),
            (
                "interface default method",
                &[("A.cs", "namespace N; interface I : J { void Go() { M(); } } interface J { void M(); }")],
                "M",
                &["N.J:1"],
            ),
            (
                "two calls",
                &[("A.cs", "namespace N; class C { int M(int x) => x; int Go() => M(M(1)); }")],
                "M",
                &["N.C:1", "N.C:1"],
            ),
        ]);
    })
}

#[test]
fn own_member_calls_ac_2_only_a_method_of_an_enclosing_type_binds() {
    crate::test_process::run_test(None, || {
        const TOOLS: (&str, &str) = (
            "T.cs",
            "namespace N; static class Tools { public static void M() {} }",
        );
        assert_edges(&[
            (
                "using static alone",
                &[("A.cs", "using static N.Tools; namespace P; class C { void Go() { M(); } }"), TOOLS],
                "M",
                &[],
            ),
            (
                "own method beside using static",
                &[("A.cs", "using static N.Tools; namespace P; class C { void M() {} void Go() { M(); } }"), TOOLS],
                "M",
                &["P.C:1"],
            ),
            (
                "method of an implemented interface",
                &[("A.cs", "namespace N; class C : I { void Go() { M(); } } interface I { void M() {} }")],
                "M",
                &[],
            ),
            (
                "explicit implementation",
                &[("A.cs", "namespace N; class C : I { void I.M() {} void Go() { M(); } } interface I { void M(); }")],
                "M",
                &[],
            ),
            (
                "a unique method elsewhere is no guess",
                &[("A.cs", "namespace N; class C { void Go() { M(); } }"), TOOLS],
                "M",
                &[],
            ),
            (
                "own extension is no receiver",
                &[
                    ("A.cs", "namespace N; class C { void Go() { M(); } }"),
                    ("E.cs", "namespace N; static class E { public static void M(this C c) {} }"),
                ],
                "M",
                &[],
            ),
        ]);
    })
}

#[test]
fn own_member_calls_ac_3_a_base_overload_with_other_parameters_withholds() {
    crate::test_process::run_test(None, || {
        assert_edges(&[
            (
                "collection that adds a typed overload",
                &[("A.cs", "namespace N; class List : Items { public void Add(Token t) {} void Go(object o) { Add(o); } } class Items { public virtual void Add(object o) {} } class Token {}")],
                "Add",
                &[],
            ),
            (
                "reader with a private overload",
                &[("A.cs", "namespace N; class Reader : Base { private void SetToken(Token t) {} void Go() { SetToken(Kind.None); } } class Base { protected void SetToken(Kind k) {} } class Token {} enum Kind { None }")],
                "SetToken",
                &[],
            ),
            (
                "override with the same parameters",
                &[("A.cs", "namespace N; class D : B { protected override void M(string s) {} void Go() { M(\"\"); } } class B { protected virtual void M(String s) {} }")],
                "M",
                &["N.D:1"],
            ),
            (
                "override of a generic base",
                &[("A.cs", "namespace N; class D : B<Token> { protected override void M(Token t) {} void Go(Token t) { M(t); } } class B<T> { protected virtual void M(T t) {} } class Token {}")],
                "M",
                &["N.D:1"],
            ),
            (
                "typed overload beside a generic base",
                &[("A.cs", "namespace N; class D : B<Token> { public void M(Token t) {} void Go(Token t) { M(t); } } class B<T> { public void M(T t) {} } class Token {}")],
                "M",
                &[],
            ),
            (
                "equal descriptors over different type parameters",
                &[("A.cs", "namespace N; class Rows<T> : Items<Row<T>> { public void Any(Filter<T> f) { Any(x => f(x.Value)); } } class Items<TItem> { public void Any(Filter<TItem> f) {} } class Row<T> {} delegate bool Filter<T>(T item);")],
                "Any",
                &[],
            ),
            (
                "base overload with another count",
                &[("A.cs", "namespace N; class D : B { void M(int a) {} void Go() { M(1); } } class B { protected void M(int a, int b) {} }")],
                "M",
                &["N.D:1"],
            ),
            (
                "nearer overload with another count",
                &[("A.cs", "namespace N; class D : B { void M(int a) {} void Go() { M(1, 2); } } class B { protected void M(int a, int b) {} }")],
                "M",
                &["N.B:1"],
            ),
        ]);
    })
}

#[test]
fn own_member_calls_ac_3_the_methods_of_object_take_part() {
    crate::test_process::run_test(None, || {
        assert_edges(&[
            (
                "own typed Equals",
                &[("A.cs", "namespace N; class C { bool Equals(C c) => true; bool Go(C c) => Equals(c); }")],
                "Equals",
                &[],
            ),
            (
                "own Equals pair",
                &[("A.cs", "namespace N; class C { public override bool Equals(object o) => Equals(o); }")],
                "Equals",
                &["N.C:1"],
            ),
            (
                "outer Equals",
                &[("A.cs", "namespace N; class C { static bool Equals(D a, D b) => true; class D { bool Go(D d) => Equals(d, d); } }")],
                "Equals",
                &[],
            ),
            (
                "own ToString",
                &[("A.cs", "namespace N; class C { public override string ToString() => \"\"; string Go() => ToString(); }")],
                "ToString",
                &["N.C:1"],
            ),
        ]);
    })
}

#[test]
fn own_member_calls_ac_3_an_outer_type_answers_only_past_types_it_can_read() {
    crate::test_process::run_test(None, || {
        assert_edges(&[
            (
                "inner type with an unread base",
                &[("A.cs", "namespace N; class C { static void M() {} class D : Outside { void Go() { M(); } } }")],
                "M",
                &[],
            ),
            (
                "own method beside an unread base",
                &[("A.cs", "namespace N; class C : Outside { void M() {} void Go() { M(); } }")],
                "M",
                &["N.C:1"],
            ),
            (
                "inner base in the graph with an unread interface",
                &[("A.cs", "namespace N; class C { static void M() {} class D : B, IOutside { void Go() { M(); } } } class B {}")],
                "M",
                &["N.C:1"],
            ),
            (
                "inner struct with an unread interface",
                &[("A.cs", "namespace N; class C { static void M() {} struct D : IOutside { void Go() { M(); } } }")],
                "M",
                &["N.C:1"],
            ),
            (
                "no fitting overload on the nearer type",
                &[("A.cs", "namespace N; class C { static void M() {} class D { void M(int a) {} void Go() { M(); } } }")],
                "M",
                &[],
            ),
            (
                "inherited property of the same name",
                &[("A.cs", "namespace N; class C { static void M() {} class D : B { void Go() { M(); } } } class B { protected Action M { get; } }")],
                "M",
                &[],
            ),
            (
                "outer type written with two arities",
                &[("A.cs", "namespace N; class C { static void M() {} } class C<T> { static void M() {} class D { void Go() { M(); } } }")],
                "M",
                &[],
            ),
        ]);
    })
}

#[test]
fn own_member_calls_ac_1_a_this_call_keeps_its_own_lookup() {
    crate::test_process::run_test(None, || {
        assert_edges(&[(
            "this call beside a base overload",
            &[("A.cs", "namespace N; class List : Items { public void Add(Token t) {} void Go(Token t) { this.Add(t); } } class Items { public void Add(object o) {} } class Token {}")],
            "Add",
            &["N.List:1"],
        )]);
    })
}
