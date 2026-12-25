use super::*;

fn targets(sources: &[(&str, &str)], file: &str, member: &str) -> Vec<String> {
    let g = resolve_graph(&no_git_root(), &fragments_for(sources));
    g.edges
        .iter()
        .filter_map(|e| match e {
            Edge::UsesMember {
                from_file,
                to,
                member: Some(m),
                heuristic: false,
                ..
            } if from_file == file && m == member => Some(to.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn private_member_access_ac_3_outside_receiver_shapes() {
    crate::test_process::run_test(None, || {
        let types = r#"namespace App;
class Box<T> { private int P { get; } private int code; int hidden;
    private static int Count; private const int Limit = 1; }
class Box { private int P { get; } private int code; int hidden;
    private static int Count; private const int Limit = 1; }
struct Value { int code; }
class Holder { public Box Box { get; } }
class Derived : Box { int Read() => this.hidden + base.hidden; }
"#;
        for expr in [
            "x.P",
            "x.code",
            "x.hidden",
            "v.code",
            "Box.Count",
            "App.Box.Count",
            "Box<int>.Count",
            "App.Box<int>.Limit",
            "Box.Limit",
            "holder.Box.P",
        ] {
            let reader = format!("namespace App; class Reader {{ Box field; int Read(Box x, Value v, Holder holder) => {expr}; }}");
            let member = expr.rsplit('.').next().unwrap();
            assert!(
                targets(
                    &[("Types.cs", types), ("Read.cs", &reader)],
                    "Read.cs",
                    member
                )
                .is_empty(),
                "{expr}"
            );
        }
        for body in ["var x = new Box(); return x.code;", "return field.code;"] {
            let reader =
                format!("namespace App; class Reader {{ Box field; int Read() {{ {body} }} }}");
            assert!(targets(
                &[("Types.cs", types), ("Read.cs", &reader)],
                "Read.cs",
                "code"
            )
            .is_empty());
        }
        assert!(targets(&[("Types.cs", types)], "Types.cs", "hidden").is_empty());
    })
}

#[test]
fn private_member_access_ac_3_same_name_other_namespace_and_namespace_site() {
    crate::test_process::run_test(None, || {
        let sources = [
            (
                "Box.cs",
                "namespace One; class Box { private static int Count; private int code; }",
            ),
            (
                "Read.cs",
                "namespace Two; class Box { int Read(One.Box x) => x.code; }",
            ),
        ];
        assert!(targets(&sources, "Read.cs", "code").is_empty());
        assert!(targets(
            &[
                ("Box.cs", sources[0].1),
                ("Read.cs", "var n = One.Box.Count;")
            ],
            "Read.cs",
            "Count"
        )
        .is_empty());
    })
}

#[test]
fn private_member_access_ac_4_private_hides_nothing_outside() {
    crate::test_process::run_test(None, || {
        for declaration in [
            "private new int P;",
            "private new int P { get; }",
            "private new static int P;",
        ] {
            for expr in ["x.P", "Derived.P", "App.Derived.P", "Derived<int>.P"] {
                let types = format!("namespace App; class Root {{ public static int P; }} class Derived : Root {{ {declaration} }} class Derived<T> : Root {{ {declaration} }}");
                let reader =
                    format!("namespace App; class Reader {{ int Read(Derived x) => {expr}; }}");
                assert_eq!(
                    targets(
                        &[("Types.cs", &types), ("Read.cs", &reader)],
                        "Read.cs",
                        "P"
                    ),
                    ["App.Root"],
                    "{declaration} {expr}"
                );
            }
        }
    })
}

#[test]
fn private_member_access_ac_3_qualifier_fallback_skips_private_bases() {
    crate::test_process::run_test(None, || {
        let types = "namespace App; class Root { private static int P; } class Derived : Root {} class Derived<T> : Root {}";
        for expr in ["App.Derived.P", "Derived<int>.P"] {
            let reader = format!("namespace App; class Reader {{ int Read() => {expr}; }}");
            assert!(
                targets(&[("Types.cs", types), ("Read.cs", &reader)], "Read.cs", "P").is_empty(),
                "{expr}"
            );
        }
    })
}

#[test]
fn private_member_access_ac_5_inside_nested_generic_and_partial() {
    crate::test_process::run_test(None, || {
        let types = r#"namespace App;
partial class Box {
    private int code;
    int Read(Box other) => other.code;
    class Inner { int Read(Box other) => other.code;
        class Deep { int Read(Box other) => other.code; } }
}
class Generic<T> { private int code; int Read(Generic<T> other) => other.code;
    class Inner { int Read(Generic<T> other) => other.code; } }
"#;
        assert_eq!(
            targets(&[("Types.cs", types)], "Types.cs", "code"),
            [
                "App.Box",
                "App.Box",
                "App.Box",
                "App.Generic",
                "App.Generic"
            ]
        );
        let partial =
            "namespace App; partial class Box { int ReadAgain(Box other) => other.code; }";
        for sources in [
            [("Types.cs", types), ("Other.cs", partial)],
            [("Other.cs", partial), ("Types.cs", types)],
        ] {
            assert_eq!(targets(&sources, "Other.cs", "code"), ["App.Box"]);
        }
    })
}

#[test]
fn private_member_access_ac_5_unchanged_accessibilities_and_methods() {
    crate::test_process::run_test(None, || {
        let types = "namespace App; interface IFace { int P { get; } } class Box { public int P; internal int I; protected int F; private void M() {} void Run() => this.M(); } class Derived : Box { int Read() => this.F; }";
        let reader = "namespace App; class Reader { int Read(Box x, IFace f) => x.P + x.I + f.P; }";
        let sources = [("Types.cs", types), ("Read.cs", reader)];
        assert_eq!(targets(&sources, "Read.cs", "P"), ["App.Box", "App.IFace"]);
        assert_eq!(targets(&sources, "Read.cs", "I"), ["App.Box"]);
        assert_eq!(targets(&sources, "Types.cs", "F"), ["App.Box"]);
        assert_eq!(targets(&sources, "Types.cs", "M"), ["App.Box"]);
    })
}

#[test]
fn private_member_access_ac_4_property_hop_skips_private_hider() {
    crate::test_process::run_test(None, || {
        let types = "namespace App; class Root { public int P; } class Box : Root { private new int P; } class Holder { public Box Box { get; } }";
        let reader = "namespace App; class Reader { int Read(Holder h) => h.Box.P; }";
        assert_eq!(
            targets(&[("Types.cs", types), ("Read.cs", reader)], "Read.cs", "P"),
            ["App.Root"]
        );
    })
}

#[test]
fn private_member_access_ac_5_global_and_unicode_nested_sites() {
    crate::test_process::run_test(None, || {
        for ns in ["", "namespace Żółć; "] {
            let source = format!(
            "{ns}class Box {{ private int code; class Inner {{ int Read(Box x) => x.code; }} }}"
        );
            let expected = if ns.is_empty() { "Box" } else { "Żółć.Box" };
            assert_eq!(
                targets(&[("Types.cs", &source)], "Types.cs", "code"),
                [expected]
            );
        }
    })
}

#[test]
fn private_member_access_ac_2_partial_private_names_block_outside_reads() {
    crate::test_process::run_test(None, || {
        let sources = [
            (
                "A.cs",
                "namespace App; partial class Box { public int Open; }",
            ),
            (
                "B.cs",
                "namespace App; partial class Box { private int code; private int P { get; } }",
            ),
            (
                "Read.cs",
                "namespace App; class Reader { int Read(Box x) => x.code + x.P; }",
            ),
        ];
        for member in ["code", "P"] {
            assert!(targets(&sources, "Read.cs", member).is_empty());
        }
    })
}

#[test]
fn private_member_access_ac_5_private_member_of_type_nested_in_generic() {
    crate::test_process::run_test(None, || {
        let source = "namespace App; class Outer<T> { class Inner { private int code; int Read(Inner other) => other.code; } }";
        assert_eq!(
            targets(&[("Types.cs", source)], "Types.cs", "code"),
            ["App.Outer+Inner"]
        );
    })
}
