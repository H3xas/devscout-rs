use super::*;

/// The four receiver fields a member ref carries, as one comparable value.
fn receiver(
    e: &Extraction,
    member: &str,
) -> (Option<String>, Option<String>, Option<Vec<String>>, bool) {
    let r = e
        .refs
        .iter()
        .find(|r| r.member.as_deref() == Some(member))
        .unwrap_or_else(|| panic!("no member ref '{member}'"));
    (
        r.receiver_type.clone(),
        r.receiver_type_qualified.clone(),
        r.receiver_args.clone(),
        r.receiver_nullable,
    )
}

fn ref_without_line(r: &RefRecord) -> String {
    [
        format!("{:?}", r.kind),
        format!("{:?}", r.name),
        format!("{:?}", r.qualified),
        format!("{:?}", r.member),
        format!("{:?}", r.namespace),
        format!("{:?}", r.type_arg_count),
        format!("{:?}", r.generic),
        format!("{:?}", r.receiver_type),
        format!("{:?}", r.receiver_type_qualified),
        format!("{:?}", r.arg_count),
        format!("{:?}", r.receiver_args),
        format!("{:?}", r.outer_types),
        format!("{:?}", r.args),
        format!("{:?}", r.receiver_property_owner),
        format!("{:?}", r.receiver_call_owner),
        format!("{:?}", r.receiver_call_member),
        format!("{:?}", r.receiver_base),
        format!("{:?}", r.receiver_awaited),
        format!("{:?}", r.receiver_local),
        format!("{:?}", r.receiver_lambda),
        format!("{:?}", r.receiver_nullable),
        format!("{:?}", r.lambda_arg_arity),
        format!("{:?}", r.method_type_arg_count),
        format!("{:?}", r.lambda_arg_shape),
        format!("{:?}", r.arg_types),
    ]
    .join("\n")
}

fn ref_for<'a>(e: &'a Extraction, member: &str) -> &'a RefRecord {
    e.refs
        .iter()
        .find(|r| r.member.as_deref() == Some(member))
        .unwrap_or_else(|| panic!("no member ref '{member}'"))
}

#[test]
fn as_cast_receiver_ac_2_as_types_a_var_like_the_cast_for_every_spelling() {
    for (ty, member) in [
        ("Widget", "BareGo"),
        ("Outer.Inner", "QualifiedGo"),
        ("Box<int>", "GenericGo"),
        ("IReadable", "InterfaceGo"),
    ] {
        let as_src = format!(
            "namespace App.T; class Host {{ void Run(object any) {{ var x = any as {ty}; x.{member}(); }} }}"
        );
        let cast_src = format!(
            "namespace App.T; class Host {{ void Run(object any) {{ var x = ({ty})any; x.{member}(); }} }}"
        );
        let from_as = extract(&as_src);
        let from_cast = extract(&cast_src);
        assert_eq!(
            receiver(&from_as, member),
            receiver(&from_cast, member),
            "{ty}: an `as` initializer must type the local exactly as the cast does"
        );
        assert!(
            receiver(&from_as, member).0.is_some(),
            "{ty}: the local must carry a receiver fact"
        );
    }
}

#[test]
fn as_cast_receiver_ac_2_the_operand_can_be_a_field_a_member_access_or_a_call() {
    let e = extract(
        r#"
namespace App.T;

class Host
{
  private object _any;
  private Holder holder;

  public void Run()
  {
    var a = _any as Widget;
    a.FieldGo();
    var b = holder.Any as Widget;
    b.MemberGo();
    var c = Make() as Widget;
    c.CallGo();
  }
}
"#,
    );
    for member in ["FieldGo", "MemberGo", "CallGo"] {
        assert_eq!(
            receiver(&e, member).0.as_deref(),
            Some("Widget"),
            "{member}: any operand expression must still type the local from `as`"
        );
    }
}

#[test]
fn as_cast_receiver_ac_2_a_nullable_type_operand_matches_the_nullable_cast() {
    let from_as = extract(
        "namespace App.T; class Host { void Run(object any) { var x = any as Widget?; x.Go(); } }",
    );
    let from_cast = extract(
        "namespace App.T; class Host { void Run(object any) { var x = (Widget?)any; x.Go(); } }",
    );
    assert_eq!(
        receiver(&from_as, "Go"),
        receiver(&from_cast, "Go"),
        "`as Widget?` carries the nullable bit the same cast carries"
    );
    assert!(
        receiver(&from_as, "Go").3,
        "the fact says the local is nullable-typed"
    );
}

#[test]
fn as_cast_receiver_ac_2_a_declared_type_keeps_the_declared_fact() {
    let e = extract(
        "namespace App.T; class Host { void Run(object any) { Widget x = any as Gadget; x.Go(); } }",
    );
    assert_eq!(
        receiver(&e, "Go").0.as_deref(),
        Some("Widget"),
        "an explicitly typed local is answered by its declaration, never by the as-operand"
    );
}

#[test]
fn as_cast_receiver_ac_3_a_bang_suffix_on_a_receiver_changes_no_binding() {
    for (plain, banged, member) in [
        ("w.IdentGo();", "w!.IdentGo();", "IdentGo"),
        ("w.Inner.MemberGo();", "w.Inner!.MemberGo();", "MemberGo"),
        ("this.holder.ThisGo();", "this.holder!.ThisGo();", "ThisGo"),
        ("w.Make().CallGo();", "w.Make()!.CallGo();", "CallGo"),
    ] {
        let plain_src = format!(
            "namespace App.T; class Host {{ private Holder holder; public void Run(Widget w) {{ {plain} }} }}"
        );
        let banged_src = format!(
            "namespace App.T; class Host {{ private Holder holder; public void Run(Widget w) {{ {banged} }} }}"
        );
        assert_eq!(
            ref_without_line(ref_for(&extract(&plain_src), member)),
            ref_without_line(ref_for(&extract(&banged_src), member)),
            "{banged} must record the ref {plain} records, apart from its source position"
        );
    }
}

#[test]
fn as_cast_receiver_ac_3_a_bang_suffix_on_a_property_read_changes_no_binding() {
    let plain =
        extract("namespace App.T; class Host { public void Run(Widget w) { _ = w.Count; } }");
    let banged =
        extract("namespace App.T; class Host { public void Run(Widget w) { _ = w!.Count; } }");
    assert_eq!(
        ref_without_line(ref_for(&plain, "Count")),
        ref_without_line(ref_for(&banged, "Count")),
        "a property read through `!` binds as the same read without it"
    );
}
