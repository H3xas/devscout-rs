use super::*;

/// Every member edge of `member` from `A.cs`, precise or not, as
/// (target, line), with the guessed ones marked. One project owns every file.
pub(super) fn edges_of(files: &[(&str, &str)], member: &str) -> Vec<String> {
    let model = model_of(vec![unit("All.csproj", &[], false)]);
    edges_under(Some(&model), files, member)
}

fn edges_under(
    model: Option<&crate::project::ProjectModel>,
    files: &[(&str, &str)],
    member: &str,
) -> Vec<String> {
    resolve_graph_with_model(&no_git_root(), &fragments_for(files), &[], model, None)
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

/// A label, the files as (path, source), the member, and its edges.
type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str, &'a [&'a str]);

pub(super) fn assert_edges(cases: &[Case]) {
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

#[test]
fn own_member_calls_ac_2_an_event_of_another_part_or_a_base_withholds() {
    crate::test_process::run_test(None, || {
        const B: (&str, &str) = ("B.cs", "namespace N; class B { protected void M() {} }");
        assert_edges(&[
            (
                "event of another part",
                &[
                    ("A.cs", "namespace N; partial class D { void Go() => M(); }"),
                    ("D.cs", "namespace N; partial class D : B { public new event Action M; }"),
                    B,
                ],
                "M",
                &[],
            ),
            (
                "event with accessors",
                &[
                    ("A.cs", "namespace N; partial class D { void Go() => M(); }"),
                    ("D.cs", "namespace N; partial class D : B { public new event Action M { add {} remove {} } }"),
                    B,
                ],
                "M",
                &[],
            ),
            (
                "read of an event of another part",
                &[
                    ("A.cs", "namespace N; partial class D { object Go() => X; }"),
                    ("D.cs", "namespace N; partial class D : R { public new event Action X; }"),
                    ("R.cs", "namespace N; class R { protected int X; }"),
                ],
                "X",
                &[],
            ),
        ]);
    })
}

#[test]
fn own_member_calls_ac_3_a_type_two_projects_declare_has_no_owner() {
    crate::test_process::run_test(None, || {
        const PLAIN: &str =
            "namespace N; class Same { int X; void M() {} void Go() { M(); _ = X; } }";
        const PART: &str = "namespace N; partial class Same { void M() {} void Go() { M(); } }";
        const OTHER: &str = "namespace N; partial class Same { int X; int Do() => X; }";
        let count = |projects: Option<&[&str]>, files: &[(&str, &str)]| {
            let units = |ids: &[&str]| ids.iter().map(|id| unit(id, &[], false)).collect();
            let model = projects.map(|ids| model_of(units(ids)));
            resolve_graph_with_model(
                &no_git_root(),
                &fragments_for(files),
                &[],
                model.as_ref(),
                None,
            )
            .edges
            .iter()
            .filter(|e| matches!(e, Edge::UsesMember { .. }))
            .count()
        };
        let plain = [
            ("src/A/Same.cs", PLAIN),
            ("src/B/Same.cs", PLAIN),
            (
                "src/B/Heir.cs",
                "namespace N; class Heir : Same { void Go() { M(); } }",
            ),
        ];
        let parts = [("src/A/Same.cs", PART), ("src/A/Same.X.cs", OTHER)];
        for (label, projects, files, expected) in [
            (
                "two folders",
                Some(&["src/A/A.csproj", "src/B/B.csproj"][..]),
                &plain[..],
                0,
            ),
            (
                "two projects in one folder",
                Some(&["src/A.csproj", "src/B.csproj"]),
                &plain,
                0,
            ),
            (
                "two projects in one folder below a third",
                Some(&["All.csproj", "src/A.csproj", "src/B.csproj"]),
                &plain,
                0,
            ),
            ("one project, not partial", Some(&["All.csproj"]), &plain, 0),
            ("parts in one project", Some(&["src/A/A.csproj"]), &parts, 2),
            ("parts with no project", None, &parts, 0),
            (
                "parts in an unknown project",
                Some(&["src/A/A.csproj", "src/A/B.csproj"]),
                &parts,
                0,
            ),
            ("one declaration, no project", None, &plain[..1], 2),
        ] {
            assert_eq!(count(projects, files), expected, "{label}");
        }
    })
}

#[test]
fn own_member_calls_ac_1_a_base_is_read_where_its_part_writes_it() {
    crate::test_process::run_test(None, || {
        const BASES: (&str, &str) = (
            "B.cs",
            "namespace N; class Wrong { protected void M() {} protected int X; } class Right { protected void M() {} protected int X; }",
        );
        const PART: (&str, &str) = (
            "C.cs",
            "using AliasBase = N.Right; namespace N; partial class C : AliasBase {}",
        );
        assert_edges(&[
            (
                "call",
                &[
                    ("A.cs", "using AliasBase = N.Wrong; namespace N; partial class C { void Go() => M(); }"),
                    PART,
                    BASES,
                ],
                "M",
                &["N.Right:1"],
            ),
            (
                "read",
                &[
                    ("A.cs", "using AliasBase = N.Wrong; namespace N; partial class C { int Go() => X; }"),
                    PART,
                    BASES,
                ],
                "X",
                &["N.Right:1"],
            ),
            (
                "base namespace imported by the other part only",
                &[
                    ("A.cs", "namespace N; partial class C { void Go() => M(); }"),
                    ("C.cs", "using Far; namespace N; partial class C : Base {}"),
                    ("F.cs", "namespace Far; class Base { protected void M() {} }"),
                ],
                "M",
                &["Far.Base:1"],
            ),
        ]);
    })
}

#[test]
fn own_member_calls_ac_3_an_overload_by_reference_hides_no_overload_by_value() {
    crate::test_process::run_test(None, || {
        const BASE: (&str, &str) = (
            "B.cs",
            "namespace N; class A { protected void M(int i) {} }",
        );
        assert_edges(&[
            (
                "ref beside value",
                &[("A.cs", "namespace N; class B : A { void M(ref int i) {} void Go() => M(0); }"), BASE],
                "M",
                &[],
            ),
            (
                "out in the base",
                &[
                    ("A.cs", "namespace N; class B : A { void M(int i) {} void Go() => M(0); }"),
                    ("B.cs", "namespace N; class A { protected void M(out int i) { i = 0; } }"),
                ],
                "M",
                &[],
            ),
            (
                "override by reference",
                &[
                    ("A.cs", "namespace N; class B : A { protected override void M(ref int i) {} void Go() => M(ref _x); }"),
                    ("B.cs", "namespace N; class A { protected virtual void M(ref int i) {} }"),
                ],
                "M",
                &[],
            ),
            (
                "by value in both",
                &[("A.cs", "namespace N; class B : A { new void M(int i) {} void Go() => M(0); }"), BASE],
                "M",
                &[],
            ),
        ]);
    })
}

#[test]
fn own_member_calls_ac_3_an_overload_by_reference_contests_beside_any_override() {
    crate::test_process::run_test(None, || {
        assert_edges(&[
            (
                "ref beside an unrelated override",
                &[("A.cs", "namespace N; class D : B { void M(ref int i) {} protected override void M(string s) {} void Go() => M(0); } class B { protected void M(int i) {} protected virtual void M(string s) {} }")],
                "M",
                &[],
            ),
            (
                "out without a competitor",
                &[("A.cs", "namespace N; class D : B { bool Get(string s, out int i) => true; bool Go() => Get(\"\", out var i); } class B {}")],
                "Get",
                &["N.D:1"],
            ),
        ]);
    })
}

#[test]
fn own_member_calls_ac_3_a_name_in_two_spellings_withholds() {
    crate::test_process::run_test(None, || {
        const BASE: (&str, &str) = (
            "B.cs",
            "namespace N; class B { protected void M() {} protected int X; }",
        );
        for (label, source) in [
            ("escaped declarations", "namespace N; class D : B { protected new void @M() {} protected new int @X; void F() { M(); Use(X); } }"),
            ("escaped uses", "namespace N; class D : B { void F() { @M(); Use(@X); } }"),
            ("escaped type", "namespace N; class @D : B { void F() { M(); Use(X); } }"),
            ("part of the type in another spelling", "namespace N; partial class D : B { void F() { M(); Use(X); } } partial class @D { void M() {} int X; }"),
            ("base in another spelling", "namespace N; class D : @B { void F() { M(); Use(X); } }"),
            ("escaped type before the base", "namespace N.Inner { class \\u0042 { protected void M() {} protected int X; } class D : B { void F() { M(); Use(X); } } }"),
            ("base in an escaped namespace", "namespace N.@Inner { class B { protected void M() {} protected int X; } } namespace N.Inner { class D : B { void F() { M(); Use(X); } } }"),
            ("type in an escaped namespace", "namespace @N { class D : B { void F() { M(); Use(X); } } }"),
            ("base nested in an escaped type", "namespace N; class @O { protected class B { protected void M() {} protected int X; } } class P : O { class D : B { void F() { M(); Use(X); } } }"),
            ("escaped import", "using @Far; namespace N { class D : B { void F() { M(); Use(X); } } }"),
            ("alias of an escaped name", "namespace N { using Q = @Far.B; class D : B { void F() { M(); Use(X); } } }"),
            ("absolute base name", "namespace N { class D : global::B { void F() { M(); Use(X); } } }"),
            ("base name from an extern alias", "namespace N { class D : Lib::B { void F() { M(); Use(X); } } }"),
            ("absolute qualified base name", "namespace N { using N = Far; class D : global::N.B { void F() { M(); Use(X); } } }"),
        ] {
            for member in ["M", "@M", "X", "@X"] {
                assert_edges(&[(label, &[("A.cs", source), BASE], member, &[])]);
            }
        }
    })
}

#[test]
fn own_member_calls_ac_3_an_absolute_type_argument_leaves_the_base_certain() {
    crate::test_process::run_test(None, || {
        assert_edges(&[(
            "absolute type argument",
            &[("A.cs", "namespace N; class B<T> { protected void M() {} } class D : B<global::System.Int32> { void F() => M(); }")],
            "M",
            &["N.B:1"],
        )]);
    })
}

#[test]
fn own_member_calls_ac_3_two_equal_signatures_can_differ_for_the_call() {
    crate::test_process::run_test(None, || {
        for (label, near, far, call) in [
            (
                "parameter name",
                "void M(string other) {}",
                "protected void M(string arg) {}",
                "M(arg: \"\")",
            ),
            (
                "constraint",
                "void M<T>(string s) where T : struct {}",
                "protected void M<T>(string s) {}",
                "M<string>(\"\")",
            ),
            (
                "static context",
                "new void M(string s) {}",
                "protected static void M(string s) {}",
                "M(\"\")",
            ),
            (
                "name of an argument of Equals",
                "bool Equals(object other) => true;",
                "",
                "Equals(obj: this)",
            ),
            (
                "names of two arguments of Equals",
                "static bool Equals(object a, object b) => true;",
                "",
                "Equals(objA: this, objB: this)",
            ),
        ] {
            let text = format!("namespace N; class D : B {{ {near} static void Go() => {call}; }} class B {{ {far} }}");
            let member = if near.contains("Equals") {
                "Equals"
            } else {
                "M"
            };
            assert_edges(&[(label, &[("A.cs", &text)], member, &[])]);
        }
    })
}

#[test]
fn own_member_calls_ac_3_a_base_name_that_can_mean_two_types_has_no_owner() {
    crate::test_process::run_test(None, || {
        const M: &str = "{ protected void M() {} }";
        let outer = |outer: &str, rest: &str| {
            format!("namespace N; class B {M} class Outer{outer} {{ {rest} class D : B {{ void F() => M(); }} }}")
        };
        let source = |body: &str| format!("namespace N; {body} class D : B {{ void F() => M(); }}");
        for (label, text, expected) in [
            (
                "nested type before a top-level one",
                outer("", &format!("class B {M}")),
                &["N.Outer+B:1"][..],
            ),
            ("top-level type alone", outer("", ""), &["N.B:1"]),
            (
                "nested type of a base of the outer type",
                outer(" : Root", "") + &format!(" class Root {{ class B {M} }}"),
                &[],
            ),
            (
                "outer type with an unread base",
                outer(" : Outside", ""),
                &[],
            ),
            (
                "qualified name of a type outside the index",
                source(&format!("class B {M}")).replace(": B", ": Lib.B"),
                &[],
            ),
            (
                "unique name in a namespace the file does not import",
                source("").replace(
                    "namespace N;",
                    &format!("namespace Far {{ class B {M} }} namespace N {{"),
                ) + " }",
                &[],
            ),
            (
                "generic base outside the index",
                source(&format!("class B {M}")).replace(": B", ": B<int>"),
                &[],
            ),
            (
                "two base classes in two branches",
                source(&format!("class B {M} class C {M}")).replace(": B", ": B, C"),
                &[],
            ),
        ] {
            assert_edges(&[(label, &[("A.cs", &text)], "M", expected)]);
        }
    })
}

#[test]
fn own_member_calls_ac_3_a_member_the_index_may_not_hold_withholds_a_farther_one() {
    crate::test_process::run_test(None, || {
        const BASE: (&str, &str) = (
            "B.cs",
            "namespace N; class B { protected void M() {} protected int X; }",
        );
        for (label, source, expected) in [
            ("one part of a partial type", "namespace N; partial class D : B { void F() { M(); Use(X); } }", 0),
            ("every part of a partial type", "namespace N; partial class D : B { void F() { M(); Use(X); } } partial class D {}", 1),
            ("part with a primary constructor", "namespace N; partial class D : B { void F() { M(); Use(X); } } partial class D(int X, Action M) {}", 0),
            ("base record with positional members", "namespace N; class O { static void M() {} static int X; record D : R { void F() { M(); Use(X); } } } record R(int X, Action M);", 0),
            ("declaration with a parse error", "namespace N; class D : B { void F() { M(); Use(X); } int Z = ; }", 0),
        ] {
            for member in ["M", "X"] {
                let edges = edges_of(&[("A.cs", source), BASE], member);
                assert_eq!(edges.len(), expected, "{label}: {member} {edges:?}");
            }
        }
    })
}

#[test]
fn own_member_calls_ac_3_a_base_member_the_type_may_not_see_withholds() {
    crate::test_process::run_test(None, || {
        for (access, expected) in [
            ("protected", 1),
            ("public", 1),
            ("protected internal", 1),
            ("internal", 0),
            ("private", 0),
            ("private protected", 0),
            ("", 0),
        ] {
            let text = format!("namespace N; class O {{ static void M() {{}} static int X; class D : B {{ void F() {{ M(); Use(X); }} }} }} class B {{ {access} void M() {{}} {access} int X; }}");
            for member in ["M", "X"] {
                let edges = edges_of(&[("A.cs", &text)], member);
                assert_eq!(edges.len(), expected, "{access}: {member} {edges:?}");
            }
        }
    })
}

#[test]
fn own_member_calls_ac_3_only_an_override_hides_a_base_overload() {
    crate::test_process::run_test(None, || {
        let source = |near: &str, far: &str| {
            format!("namespace N; class D : B {{ {near} void Go() => M(x); }} class B {{ {far} }}")
        };
        const VIRTUAL: &str = "protected virtual void M(Token t) {}";
        for (label, near, far, expected) in [
            (
                "same text type in both",
                "new void M(string s) {}",
                "protected void M(string s) {}",
                0,
            ),
            (
                "nullable value type",
                "new void M(int i) {}",
                "protected void M(int? i) {}",
                0,
            ),
            (
                "same simple name",
                "new void M(Token t) {}",
                "protected void M(Token t) {}",
                0,
            ),
            (
                "single override",
                "protected override void M(Token t) {}",
                VIRTUAL,
                1,
            ),
            (
                "override beside an overload",
                "protected override void M(Token t) {} void M(Kind k) {}",
                VIRTUAL,
                0,
            ),
            (
                "override beside a base overload",
                "protected override void M(Token t) {}",
                "protected virtual void M(Token t) {} protected void M(Kind k) {}",
                0,
            ),
        ] {
            let text = source(near, far);
            let edges = edges_of(&[("A.cs", &text)], "M");
            assert_eq!(edges.len(), expected, "{label}: {edges:?}");
        }
    })
}

#[test]
fn own_member_calls_ac_3_a_base_outside_the_index_can_take_a_call_with_arguments() {
    crate::test_process::run_test(None, || {
        for (label, method, call, expected) in [
            ("no arguments", "void M() {}", "M()", 1),
            ("an argument", "void M(int i) {}", "M(1)", 0),
            ("a default value", "void M(int i = 0) {}", "M()", 0),
            ("a type argument", "void M<T>() {}", "M<int>()", 0),
        ] {
            for (base, outside) in [(" : Outside", true), ("", false)] {
                let text =
                    format!("namespace N; class D{base} {{ {method} void Go() => {call}; }}");
                let edges = edges_of(&[("A.cs", &text)], "M");
                let expected = if outside { expected } else { 1 };
                assert_eq!(edges.len(), expected, "{label}{base}: {edges:?}");
            }
        }
    })
}

#[test]
fn own_member_calls_ac_3_a_part_the_index_does_not_hold_can_take_a_call_with_arguments() {
    crate::test_process::run_test(None, || {
        const FAR: &str = "protected void Other() {}";
        for (label, own, base, expected) in [
            (
                "complete types",
                "class D : B",
                format!("class B {{ {FAR} }}"),
                1,
            ),
            (
                "one part of the base",
                "class D : B",
                format!("partial class B {{ {FAR} }}"),
                0,
            ),
            (
                "a base with a parse error",
                "class D : B",
                format!("class B {{ {FAR} int Z = ; }}"),
                0,
            ),
            (
                "one part of the type itself",
                "partial class D",
                String::new(),
                0,
            ),
        ] {
            for (method, call, certain) in [
                ("void M(int i) {}", "M(x)", false),
                ("void M() {}", "M()", true),
            ] {
                let text = format!("namespace N; {own} {{ {method} void Go() => {call}; }} {base}");
                let edges = edges_of(&[("A.cs", &text)], "M");
                let expected = if certain { 1 } else { expected };
                assert_eq!(edges.len(), expected, "{label}: {call} {edges:?}");
            }
        }
    })
}
