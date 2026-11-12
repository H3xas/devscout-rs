use super::*;

fn runner(fields: &str, params: &str, body: &str) -> String {
    format!(
        "namespace App {{ public class Runner {{ {fields} \
         public void Run(Svc s, object o{params}) {{ {body} }} }} }}"
    )
}

fn calls<'a>(e: &'a Extraction, member: &'a str) -> impl Iterator<Item = &'a RefRecord> {
    e.refs
        .iter()
        .filter(move |r| r.kind == "uses-member" && r.member.as_deref() == Some(member))
}

// What one `s.Use(v)` call hands the callee, what a `v.Touch()` call's
// receiver is declared as, and that receiver's own type arguments.
type UseRecords = (Option<String>, Option<String>, Option<Vec<String>>);

fn use_records(source: &str) -> UseRecords {
    let e = extract_src(source);
    let argument = calls(&e, "Use").next().and_then(|r| {
        match r.arg_types.as_ref().and_then(|a| a.first().cloned()) {
            Some(Some(ArgTypeRecord::Known(t))) => Some(t),
            Some(Some(ArgTypeRecord::Member { owner, member, .. })) => {
                Some(format!("{owner}.{member}"))
            }
            _ => None,
        }
    });
    let touch = calls(&e, "Touch").next();
    (
        argument,
        touch.and_then(|r| r.receiver_type.clone()),
        touch.and_then(|r| r.receiver_args.clone()),
    )
}

// The records an ordinary explicitly typed declaration of the same written
// type produces: the recovered loop must agree with them field for field.
fn explicit_control(fields: &str, params: &str, declaration: &str) -> UseRecords {
    use_records(&runner(
        fields,
        params,
        &format!("{declaration} s.Use(v); v.Touch();"),
    ))
}

fn loop_records(fields: &str, params: &str, header: &str) -> UseRecords {
    use_records(&runner(
        fields,
        params,
        &format!("foreach ({header} in boxes) {{ s.Use(v); v.Touch(); }}"),
    ))
}

fn boxed_item() -> UseRecords {
    (
        Some("Box<Item>".to_string()),
        Some("Box".to_string()),
        Some(vec!["Item".to_string()]),
    )
}

#[test]
fn generic_foreach_ac_1_a_misread_header_yields_the_written_type() {
    assert_eq!(loop_records("Widget v;", "", "Box<Item> v"), boxed_item());
    // The ordinary statement is the control the loop has to agree with.
    assert_eq!(
        explicit_control("Widget v;", "", "Box<Item> v = null;"),
        boxed_item()
    );
    // The collection is irrelevant to the declaration: `boxes` is undeclared.
    assert_eq!(
        loop_records("", "", "Box<Item> v"),
        explicit_control("Widget v;", "", "Box<Item> v = null;")
    );
}

#[test]
fn generic_foreach_ac_1_an_error_in_the_body_keeps_the_header_fact() {
    let broken = runner(
        "Widget v;",
        "",
        "foreach (Box<Item> v in boxes) { s.Use(v); v.Touch(); int y = ; }",
    );
    assert_eq!(
        use_records(&broken),
        boxed_item(),
        "an error outside the header is not the candidate's own"
    );
}

#[test]
fn generic_foreach_ac_1_the_header_is_the_comparison_shape_the_rule_reads() {
    let source = runner("", "", "foreach (Box<Item> v in boxes) { }");
    let tree = super::super::text::new_parser()
        .parse(&source, None)
        .expect("parse");
    let mut stack = vec![tree.root_node()];
    let mut header = None;
    let mut cursor = tree.root_node().walk();
    while let Some(node) = stack.pop() {
        if node.kind() == "foreach_statement" {
            header = node.child_by_field_name("left");
            break;
        }
        stack.extend(node.named_children(&mut cursor));
    }
    let header = header.expect("a foreach header");
    assert_eq!(header.kind(), "binary_expression");
    assert!(!header.has_error());
    assert_eq!(
        header.child_by_field_name("operator").map(|o| o.kind()),
        Some(">")
    );
    assert_eq!(
        header
            .child_by_field_name("left")
            .and_then(|inner| inner.child_by_field_name("operator"))
            .map(|o| o.kind()),
        Some("<")
    );
}

#[test]
fn generic_foreach_ac_1_a_type_parameter_argument_takes_the_wildcard_descriptor() {
    let class_param = "namespace App { public class Runner<TItem> { public void Run(Svc s) { \
                       foreach (Box<TItem> v in boxes) { s.Use(v); v.Touch(); } } } }";
    let control = "namespace App { public class Runner<TItem> { public void Run(Svc s) { \
                   Box<TItem> v = null; s.Use(v); v.Touch(); } } }";
    assert_eq!(use_records(class_param), use_records(control));
    assert_eq!(
        use_records(class_param),
        (
            Some("Box<*>".to_string()),
            Some("Box".to_string()),
            Some(vec!["*".to_string()])
        )
    );

    let method_param = "namespace App { public class Runner { public void Run<TItem>(Svc s) { \
                        foreach (Box<TItem> v in boxes) { s.Use(v); v.Touch(); } } } }";
    let method_control = "namespace App { public class Runner { public void Run<TItem>(Svc s) { \
                          Box<TItem> v = null; s.Use(v); v.Touch(); } } }";
    assert_eq!(use_records(method_param), use_records(method_control));
    assert_eq!(use_records(method_param), use_records(class_param));
}

#[test]
fn generic_foreach_ac_1_declaration_trivia_does_not_change_the_result() {
    for header in [
        "Box < Item > v",
        "Box/*a*/<Item> /*b*/ v",
        "Box<Item> /*c*/ v",
    ] {
        assert_eq!(loop_records("", "", header), boxed_item(), "{header}");
    }
}

#[test]
fn generic_foreach_ac_3_a_loop_alone_outside_its_construct_withholds() {
    let source = runner(
        "Widget v;",
        "",
        "foreach (Box<Item> v in boxes) { } s.Use(v); v.Touch();",
    );
    assert_eq!(
        use_records(&source),
        (None, None, None),
        "a use outside the loop reads as taken-but-unknown, never as the field"
    );
}

#[test]
fn generic_foreach_ac_3_agreeing_typed_declarations_keep_their_fact() {
    let before = "Box<Item> v = null; foreach (Box<Item> v in boxes) { s.Use(v); v.Touch(); }";
    let after = "foreach (Box<Item> v in boxes) { } Box<Item> v = null; s.Use(v); v.Touch();";
    let two_loops = "foreach (Box<Item> v in boxes) { } \
                     foreach (Box<Item> v in others) { s.Use(v); v.Touch(); }";
    for body in [before, after, two_loops] {
        assert_eq!(
            use_records(&runner("Widget v;", "", body)),
            boxed_item(),
            "{body}"
        );
    }
}

#[test]
fn generic_foreach_ac_3_conflicting_declarations_collapse_in_any_order() {
    let bodies = [
        "Gadget v = null; foreach (Box<Item> v in boxes) { s.Use(v); v.Touch(); }",
        "foreach (Box<Item> v in boxes) { } Gadget v = null; s.Use(v); v.Touch();",
        "foreach (Box<Item> v in boxes) { } foreach (Gadget v in gadgets) { s.Use(v); v.Touch(); }",
        "foreach (Gadget v in gadgets) { } foreach (Box<Item> v in boxes) { s.Use(v); v.Touch(); }",
    ];
    for body in bodies {
        assert_eq!(
            use_records(&runner("Widget v;", "", body)),
            (None, None, None),
            "{body}"
        );
    }
}

#[test]
fn generic_foreach_ac_3_an_existing_unknown_collapses_the_recovered_fact() {
    let bodies = [
        "Make(out var v); foreach (Box<Item> v in boxes) { s.Use(v); v.Touch(); }",
        "foreach (Box<Item> v in boxes) { s.Use(v); v.Touch(); } var (v, other) = pair;",
    ];
    for body in bodies {
        assert_eq!(
            use_records(&runner("Widget v;", "", body)),
            (None, None, None),
            "{body}"
        );
    }
}

#[test]
fn generic_foreach_ac_3_a_typed_sibling_no_longer_lends_the_loop_its_type() {
    // The loop writes `Box<Gadget>`; the sibling declaration writes `Gadget`.
    // They are two different facts, so the loop reads as taken-but-unknown
    // instead of borrowing the sibling's type.
    let body = "{ if (Take(out Gadget v)) { } } \
                foreach (Box<Gadget> v in boxes) { s.Use(v); v.Touch(); } \
                s.Use(v); v.Touch();";
    assert_eq!(
        use_records(&runner("Widget v;", "", body)),
        (None, None, None)
    );
}

#[test]
fn generic_foreach_ac_4_comparison_expressions_elsewhere_are_not_recovered() {
    let source = runner(
        "Gadget a; Item b; Widget c;",
        "",
        "int r = a < b > c ? 1 : 0; s.Use(a); a.Touch();",
    );
    assert_eq!(
        use_records(&source),
        (Some("Gadget".to_string()), Some("Gadget".to_string()), None),
        "an ordinary comparison leaves every name's fact exactly as it was"
    );
}

#[test]
fn generic_foreach_ac_4_an_unreadable_candidate_keeps_the_unknown_fallback() {
    for header in ["@Box<Item> v", "Box< @Item > v", "A.Box<Item> v"] {
        assert_eq!(
            loop_records("Gadget v;", "", header),
            (None, None, None),
            "{header}: no recovered type, and the typed field never lends one"
        );
    }
}

#[test]
fn generic_foreach_ac_4_ordinary_foreach_forms_keep_their_behavior() {
    let gs = ", System.Collections.Generic.List<Gadget> gs";
    assert_eq!(
        loop_records("", gs, "Gadget v"),
        (Some("Gadget".to_string()), Some("Gadget".to_string()), None)
    );
    let var_loop = runner("", gs, "foreach (var v in gs) { s.Use(v); v.Touch(); }");
    assert_eq!(
        use_records(&var_loop),
        (Some("Gadget".to_string()), Some("Gadget".to_string()), None)
    );

    let pair = runner(
        "Widget k;",
        ", (Gadget, Gadget)[] pairs",
        "foreach (var (k, v) in pairs) { s.Use(k); k.Touch(); }",
    );
    assert_eq!(use_records(&pair), (None, None, None));

    // Two type arguments parse as an ordinary declaration, so the loop keeps
    // the ordinary path rather than the recovery rule.
    let parsed = runner(
        "Widget v;",
        "",
        "foreach (Box<Item, Other> v in boxes) { s.Use(v); v.Touch(); }",
    );
    assert_eq!(
        use_records(&parsed),
        (
            Some("Box<Item, Other>".to_string()),
            Some("Box".to_string()),
            Some(vec!["Item".to_string(), "Other".to_string()])
        )
    );
}

fn assert_unknown_consumers(body: &str, count: usize) {
    let e = extract_src(&runner("Box<Item> v;", "", body));
    let uses: Vec<_> = calls(&e, "Use").collect();
    let touches: Vec<_> = calls(&e, "Touch").collect();
    assert_eq!(uses.len(), count, "{body}");
    assert_eq!(touches.len(), count, "{body}");
    for call in uses {
        assert!(matches!(call.arg_types.as_deref(), Some([None])), "{body}");
    }
    for call in touches {
        assert_eq!(call.receiver_type, None, "{body}");
        assert_eq!(call.receiver_args, None, "{body}");
        assert_eq!(call.receiver_type_qualified, None, "{body}");
        assert_eq!(call.receiver_call_owner, None, "{body}");
        assert!(call.receiver_local, "{body}");
    }
}

#[test]
fn foreach_settlement_ac_1_recovered_and_unrecovered_siblings_are_unknown_in_both_orders() {
    let known = "foreach (Box<Item> v in boxes) { s.Use(v); v.Touch(); }";
    let unknown = "foreach (@Box<Other> v in others) { s.Use(v); v.Touch(); }";
    for body in [format!("{known}\n{unknown}"), format!("{unknown}\n{known}")] {
        assert_unknown_consumers(&body, 2);
    }
}

#[test]
fn foreach_settlement_ac_2_unrecovered_siblings_defeat_ordinary_local_and_loop_facts() {
    let unknown = "foreach (@Box<Other> v in others) { s.Use(v); v.Touch(); }";
    for ordinary in [
        "{ Gadget v = null; s.Use(v); v.Touch(); }",
        "foreach (Gadget v in gadgets) { s.Use(v); v.Touch(); }",
    ] {
        for body in [
            format!("{ordinary}\n{unknown}"),
            format!("{unknown}\n{ordinary}"),
        ] {
            assert_unknown_consumers(&body, 2);
        }
    }
}

#[test]
fn foreach_settlement_ac_3_three_sibling_loops_are_unknown_in_all_six_orders() {
    let loops = [
        "foreach (Box<Item> v in boxes) { s.Use(v); v.Touch(); }",
        "foreach (Box<Gadget> v in gadgets) { s.Use(v); v.Touch(); }",
        "foreach (@Box<Other> v in others) { s.Use(v); v.Touch(); }",
    ];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        assert_unknown_consumers(&order.map(|i| loops[i]).join("\n"), 3);
    }
}

#[test]
fn generic_foreach_ac_3_mixed_siblings_also_withhold_outside_their_constructs() {
    assert_unknown_consumers(
        "foreach (Box<Item> v in boxes) { s.Use(v); v.Touch(); }\n\
         foreach (@Box<Other> v in others) { s.Use(v); v.Touch(); }\n\
         s.Use(v); v.Touch();",
        3,
    );
}
