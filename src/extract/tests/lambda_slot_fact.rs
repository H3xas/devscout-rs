use super::*;

// --- LambdaSlot: the site-side untyped-lambda callee slot ---------------

#[test]
fn stage4_untyped_lambda_argument_carries_its_callee_slot() {
    let e = extract_src(
        r#"
namespace App.LambdaSlots;

public class Host
{
    private Registrar reg;

    public void RunOne()
    {
        reg.Register(x => x.Configure());
    }

    public void RunTwo()
    {
        Register2(x => { x.Configure(); });
    }

    public void RunThree()
    {
        this.Register3(x => x.Configure());
    }
}
"#,
    );
    let slots: Vec<_> = e
        .refs
        .iter()
        .filter(|r| r.kind == "uses-member" && r.member.as_deref() == Some("Configure"))
        .collect();
    assert_eq!(slots.len(), 3, "one Configure ref per call site");
    let expected = [
        LambdaSlot {
            owner: "Registrar".to_string(),
            member: "Register".to_string(),
            arg_count: 1,
            arg_index: 0,
            arity: 1,
            index: 0,
        },
        LambdaSlot {
            owner: "Host".to_string(),
            member: "Register2".to_string(),
            arg_count: 1,
            arg_index: 0,
            arity: 1,
            index: 0,
        },
        LambdaSlot {
            owner: "Host".to_string(),
            member: "Register3".to_string(),
            arg_count: 1,
            arg_index: 0,
            arity: 1,
            index: 0,
        },
    ];
    for (r, want) in slots.iter().zip(expected.iter()) {
        assert_eq!(r.receiver_lambda.as_ref(), Some(want));
        assert_eq!(r.receiver_type, None);
        assert!(r.receiver_local, "the parameter is a member-scoped name");
    }
}

#[test]
fn stage4_lambda_slot_records_the_position_of_a_two_parameter_lambda() {
    let e = extract_src(
        r#"
namespace App.LambdaSlots2;

public class Host
{
    public void Run()
    {
        Bus.Configure("q", (ctx, cfg) => cfg.Bind());
    }
}
"#,
    );
    let bind = e
        .refs
        .iter()
        .find(|r| r.kind == "uses-member" && r.member.as_deref() == Some("Bind"))
        .expect("cfg.Bind() still earns an ordinary ref");
    assert_eq!(
        bind.receiver_lambda,
        Some(LambdaSlot {
            owner: "Bus".to_string(),
            member: "Configure".to_string(),
            arg_count: 2,
            arg_index: 1,
            arity: 2,
            index: 1,
        })
    );
}

#[test]
fn stage4_lambda_slot_yields_to_the_collection_element_rule() {
    let e = extract_src(
        r#"
namespace App.LambdaSlots3;

public class Host
{
    private List<Order> orders;

    public void Run()
    {
        orders.Where(o => o.Validate());
    }
}
"#,
    );
    let validate = e
        .refs
        .iter()
        .find(|r| r.kind == "uses-member" && r.member.as_deref() == Some("Validate"))
        .expect("o.Validate() still earns an ordinary ref");
    assert_eq!(validate.receiver_type.as_deref(), Some("Order"));
    assert_eq!(validate.receiver_lambda, None);
}

#[test]
fn stage4_lambda_slot_is_refused_for_named_chained_and_generic_callees() {
    let e = extract_src(
        r#"
namespace App.LambdaSlots4;

public class Host
{
    private Registrar reg;

    public void Run()
    {
        reg.Register(configure: x => x.A());
        reg.Build().Register(x => x.B());
        reg.Register<Options>(x => x.C());
    }
}
"#,
    );
    for member in ["A", "B", "C"] {
        let r = e
            .refs
            .iter()
            .find(|r| r.kind == "uses-member" && r.member.as_deref() == Some(member))
            .unwrap_or_else(|| panic!("{member} ref present"));
        assert_eq!(r.receiver_lambda, None, "{member} carries no slot");
        assert_eq!(
            r.receiver_type, None,
            "{member} carries no receiver type either"
        );
    }
}

#[test]
fn stage4_two_lambdas_with_different_callees_and_one_name_conflict_to_no_slot() {
    let e = extract_src(
        r#"
namespace App.LambdaSlots5;

public class Host
{
    private Registrar reg;
    private Widget other;

    public void Run()
    {
        reg.Register(x => x.A());
        other.Attach(x => x.B());
    }
}
"#,
    );
    for member in ["A", "B"] {
        let r = e
            .refs
            .iter()
            .find(|r| r.kind == "uses-member" && r.member.as_deref() == Some(member))
            .unwrap_or_else(|| panic!("{member} ref present"));
        assert_eq!(
            r.receiver_lambda, None,
            "{member}'s parameter name conflicts across two different callees"
        );
    }
}

#[test]
fn lossy_call_arguments_ac_3_lambda_slots_ignore_error_siblings_and_keep_ownership() {
    for (body, member, count, index) in [
        ("reg.Register(�x => x.Configure());", "Register", 1, 0),
        (
            "reg.Register(�1, �x => x.Configure(), �2);",
            "Register",
            3,
            1,
        ),
        (
            "reg.Outer(�reg.Register(�x => x.Configure()), �2);",
            "Register",
            1,
            0,
        ),
    ] {
        let source = format!("class Host {{ Registrar reg; void Run() {{ {body} }} }}");
        let get = |source: &str| {
            extract_src(source)
                .refs
                .into_iter()
                .find(|r| r.member.as_deref() == Some("Configure"))
                .unwrap()
        };
        let clean = get(&source.replace('�', ""));
        let damaged = get(&source);
        let expected = clean.receiver_lambda.as_ref().unwrap();
        assert_eq!(
            (&*expected.member, expected.arg_count, expected.arg_index),
            (member, count, index)
        );
        assert_eq!(damaged.receiver_lambda, clean.receiver_lambda);
    }
}

#[test]
fn lossy_call_arguments_ac_3_first_lambda_keeps_the_collection_receiver() {
    let source =
        "class Host { List<Order> orders; void Run() { orders.Where(�o => o.Validate()); } }";
    let get = |source: &str| {
        extract_src(source)
            .refs
            .into_iter()
            .find(|r| r.member.as_deref() == Some("Validate"))
            .unwrap()
    };
    let clean = get(&source.replace('�', ""));
    let damaged = get(source);
    assert_eq!(clean.receiver_type.as_deref(), Some("Order"));
    assert_eq!(damaged.receiver_type, clean.receiver_type);
    assert_eq!(damaged.receiver_lambda, None);
}

#[test]
fn lossy_call_arguments_ac_3_unsupported_lambda_callees_still_abstain() {
    for call in [
        "reg.Register(�configure: x => x.A())",
        "reg.Build().Register(�x => x.A())",
        "reg.Register<Options>(�x => x.A())",
    ] {
        let source = format!("class Host {{ Registrar reg; void Run() {{ {call}; }} }}");
        for source in [source.replace('�', ""), source] {
            let e = extract_src(&source);
            let r = e
                .refs
                .iter()
                .find(|r| r.member.as_deref() == Some("A"))
                .unwrap();
            assert_eq!(r.receiver_lambda, None, "{source}");
            assert_eq!(r.receiver_type, None, "{source}");
        }
    }
}

#[test]
fn lossy_call_arguments_ac_3_comments_and_error_siblings_keep_counts_and_slots() {
    let source = String::from_utf8_lossy(b"class Host { Registrar reg; void Run() { reg.Register(\xff /* a */ 1, \xfe /* b */ x => x.Configure(), \xff /* c */ 2); } }");
    let clean = extract_src(&source.replace('\u{fffd}', ""));
    let damaged = extract_src(&source);
    let clean_register = clean
        .refs
        .iter()
        .find(|r| r.member.as_deref() == Some("Register"))
        .unwrap();
    let damaged_register = damaged
        .refs
        .iter()
        .find(|r| r.member.as_deref() == Some("Register"))
        .unwrap();
    assert_eq!(clean_register.arg_count, Some(3));
    assert_eq!(clean_register.arg_types.as_ref().unwrap().len(), 3);
    assert_eq!(
        clean_register.lambda_arg_arity,
        Some(vec![None, Some(1), None])
    );
    assert_eq!(damaged_register.arg_count, clean_register.arg_count);
    assert_eq!(damaged_register.arg_types, clean_register.arg_types);
    assert_eq!(
        damaged_register.lambda_arg_arity,
        clean_register.lambda_arg_arity
    );
    assert_eq!(
        damaged_register.lambda_arg_shape,
        clean_register.lambda_arg_shape
    );
    let clean_configure = clean
        .refs
        .iter()
        .find(|r| r.member.as_deref() == Some("Configure"))
        .unwrap();
    let damaged_configure = damaged
        .refs
        .iter()
        .find(|r| r.member.as_deref() == Some("Configure"))
        .unwrap();
    let slot = clean_configure.receiver_lambda.as_ref().unwrap();
    assert_eq!((slot.arg_count, slot.arg_index), (3, 1));
    assert_eq!(
        damaged_configure.receiver_lambda,
        clean_configure.receiver_lambda
    );
}
