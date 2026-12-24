use super::*;

fn facts(src: &str) -> LookupFacts {
    extract_src(src).defs.remove(0).lookup
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_string()).collect()
}

#[test]
fn a_type_records_only_the_members_a_derived_type_may_not_see() {
    let class = "class C { int A, B; private int P { get; } internal void M() {} void N() {} \
                 private protected int Q; public int R; protected int S; \
                 protected internal void T() {} void I.E() {} }";
    assert_eq!(
        facts(class).not_inherited,
        names(&["A", "B", "P", "M", "N", "Q"])
    );
    assert!(facts("interface I { void M(); int P { get; } }").is_empty());
}

#[test]
fn a_type_records_methods_with_a_parameter_by_reference() {
    let class = "class C { public void A(ref int i) {} public void B(int i, out int j) { j = i; } \
                 public void B(in int i) {} public void V(int i) {} public int F(params int[] i) => 0; }";
    assert_eq!(facts(class).by_ref_methods, names(&["A", "B"]));
}

#[test]
fn a_type_records_its_primary_parameters_and_marks() {
    assert_eq!(
        facts("record R(int X, params int[] Rest);").parameters,
        names(&["X", "Rest"])
    );
    assert!(facts("delegate void D(int x);").is_empty());
    let part = facts("partial class C { }");
    assert!(part.partial && !part.unread);
    let broken = facts("class C { int Z = ; }");
    assert!(broken.unread && !broken.partial);
}

#[test]
fn a_type_records_a_base_whose_name_lost_a_part_of_its_text() {
    for (base, expected) in [
        ("global::B", true),
        ("Lib::N.B", true),
        ("@B", true),
        ("N.@B", true),
        ("@N.B<int>", true),
        ("\\u0042", true),
        ("I, global::J", true),
        ("N.B", false),
        ("B<global::N.X>", false),
        ("B<A<@X>, Y>", false),
    ] {
        let class = format!("class C : {base} {{ }}");
        assert_eq!(facts(&class).respelled_base, expected, "{base}");
    }
    assert!(facts("record R(int X) : global::B(X);").respelled_base);
}

#[test]
fn lookup_facts_come_last_in_the_order_the_fragment_writes() {
    let e = extract_src("partial class C(int x) : @B { void M(ref int i) {} int Z = ; int Y; }");
    let dump: String = extraction_to_json(&e).split_whitespace().collect();
    let facts = serde_json::to_string(&e.defs[0].lookup).unwrap();
    assert_eq!(
        facts,
        r#"{"byRefMethods":["M"],"notInherited":["M","Z","Y"],"parameters":["x"],"misplaced":["Y"],"partial":true,"unread":true,"respelledBase":true}"#
    );
    assert!(
        dump.contains(&format!("\"lookupFacts\":{facts}}}")),
        "{dump}"
    );
    let read: LookupFacts = serde_json::from_str(&facts).unwrap();
    assert_eq!(read, e.defs[0].lookup);
    let plain = extraction_to_json(&extract_src("public class P { public int X; }"));
    assert!(!plain.contains("lookupFacts"));
}
