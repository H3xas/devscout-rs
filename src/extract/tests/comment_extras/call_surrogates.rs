use super::super::super::*;
use super::coordinates::{difference, Coordinates};
use super::snapshot::C;

#[test]
fn extractor_comment_extras_ac_10_call_surrogate_whole_selection_fallback() {
    use super::super::super::semantic_text::canonical_call_surrogate;
    use super::super::super::text::text;
    for source in [
        "base.MakeRoot(",
        "base.MakeRoot(1 + )",
        "base.MakeRoot(\"unclosed)",
    ] {
        let tree = super::insertion::parsed(source, "cs");
        assert!(tree.root_node().has_error());
        let src = crate::parse::utf16_bytes(&crate::parse::utf16_units(source));
        assert_eq!(
            canonical_call_surrogate(tree.root_node(), &src),
            text(tree.root_node(), &src)
        );
    }
}

#[test]
fn extractor_comment_extras_ac_10_call_surrogate_exact_values_and_copies() {
    for (qualifier, qualified, name) in [
        ("base.MakeRoot()", "base.MakeRoot()", "MakeRoot()"),
        ("base . MakeRoot ( )", "base.MakeRoot()", "MakeRoot()"),
        ("base./* , */MakeRoot()", "base.MakeRoot()", "MakeRoot()"),
        ("base.// ,\nMakeRoot()", "base.MakeRoot()", "MakeRoot()"),
        ("base.\nMakeRoot()", "base.MakeRoot()", "MakeRoot()"),
        (
            "base./* x.y , */MakeRoot()",
            "base.MakeRoot()",
            "MakeRoot()",
        ),
        (
            "base.MakeRoot(Foo.Bar())",
            "base.MakeRoot(Foo.Bar())",
            "Bar())",
        ),
        (
            "base.MakeRoot(\"a.b/* , */\")",
            "base.MakeRoot(\"a.b/* , */\")",
            "b/* , */\")",
        ),
        (
            "base . MakeRoot < Outer < A , B > > ( F ( 1 , 2 ) )",
            "base.MakeRoot<Outer<A, B>>(F(1, 2))",
            "MakeRoot<Outer<A, B>>(F(1, 2))",
        ),
        (
            "base.MakeRoot(1+2, \"x . y\")",
            "base.MakeRoot(1 + 2, \"x . y\")",
            " y\")",
        ),
    ] {
        let source = format!("class C : Parent {{ void Run() {{ {qualifier}.Touch(); }} }}");
        assert!(!super::insertion::parsed(&source, "cs")
            .root_node()
            .has_error());
        let facts = extract(&source);
        let reference = facts
            .refs
            .iter()
            .find(|r| r.member.as_deref() == Some("Touch"))
            .unwrap();
        assert_eq!(reference.name, name, "{source}");
        assert_eq!(reference.qualified.as_deref(), Some(qualified), "{source}");
        assert_eq!(reference.receiver_call_owner.as_deref(), Some("C"));
        assert_eq!(reference.receiver_call_member.as_deref(), Some("MakeRoot"));
        assert!(reference.receiver_base);
        assert!(reference.receiver_type.is_none());
        assert!(reference.name.ends_with(')'));
        let fragment = crate::graph::fragment_from_extraction(&facts);
        let copied = fragment
            .refs
            .iter()
            .find(|r| r.member.as_deref() == Some("Touch"))
            .unwrap();
        assert_eq!(copied.name, reference.name);
        assert_eq!(copied.qualified, reference.qualified);
    }
}

#[test]
fn extractor_comment_extras_ac_7_call_surrogate_complete_fact_invariance() {
    for source in [
        "class C : Parent { void Run() { base.MakeRoot().Touch(); } }",
        "class C : Parent { void Run() { base.\nMakeRoot().Touch(); } }",
    ] {
        for marker in ["/* , *//* x.y */", "// ,\n", " "] {
            let at = source.find("MakeRoot").unwrap();
            let (written, map) = Coordinates::insert(source, &[(at, marker)]);
            let expected = extract(source).c();
            let mut actual = extract(&written).c();
            map.facts(&mut actual);
            assert_eq!(difference(&expected, &actual, "$"), None, "{written}");
        }
    }
    let source = include_str!("../../../../fixtures/csharp-direction/src/Shapes/Driver2.cs");
    let (written, map) = Coordinates::insert(source, &[(593, "/* , *//* , */")]);
    let mut actual = extract(&written).c();
    map.facts(&mut actual);
    assert_eq!(difference(&extract(source).c(), &actual, "$"), None);
}
