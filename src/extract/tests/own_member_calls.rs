use super::*;

fn recorded(src: &str) -> Vec<(String, String, usize, Option<usize>)> {
    extract_src(src)
        .refs
        .into_iter()
        .filter(|r| r.unqualified_call)
        .map(|r| (r.name, r.member.unwrap(), r.line, r.arg_count))
        .collect()
}

fn names(src: &str) -> Vec<String> {
    recorded(src).into_iter().map(|(_, m, ..)| m).collect()
}

fn row(
    owner: &str,
    member: &str,
    line: usize,
    args: usize,
) -> (String, String, usize, Option<usize>) {
    (owner.into(), member.into(), line, Some(args))
}

#[test]
fn own_member_calls_ac_1_a_call_without_a_receiver_records_its_enclosing_type() {
    let src = "namespace N;\nclass Outer<T> {\n  int _a = Seed();\n  void Go() {\n    Plain(1, 2);\n    Typed<int>();\n    Run(() => Inside());\n  }\n  class Inner { void Go() => Deep(); }\n}\n";
    assert_eq!(
        recorded(src),
        vec![
            row("Outer", "Seed", 3, 0),
            row("Outer", "Plain", 5, 2),
            row("Outer", "Typed", 6, 0),
            row("Outer", "Run", 7, 1),
            row("Outer", "Inside", 7, 0),
            row("Inner", "Deep", 9, 0),
        ]
    );
}

#[test]
fn own_member_calls_ac_1_the_reference_carries_the_facts_of_a_this_call() {
    let bare = extract_src("class Box<T> { void Go(int n) { Put<int>(n, x => x); } }");
    let this = extract_src("class Box<T> { void Go(int n) { this.Put<int>(n, x => x); } }");
    let fact = |e: &Extraction| {
        let r = e
            .refs
            .iter()
            .find(|r| r.member.as_deref() == Some("Put"))
            .expect("a member reference");
        format!(
            "{:?}",
            (
                &r.name,
                &r.receiver_type,
                &r.receiver_args,
                r.method_type_arg_count,
                &r.lambda_arg_arity,
                &r.arg_types,
                &r.outer_types,
            )
        )
    };
    assert_eq!(fact(&bare), fact(&this));
    assert!(this.refs.iter().all(|r| !r.unqualified_call));
}

#[test]
fn own_member_calls_ac_2_a_name_bound_in_the_member_records_nothing() {
    for body in [
        "void Go() { void Step() {} Step(); }",
        "void Go() { Step(); void Step() {} }",
        "void Go(Action Step) { Step(); }",
        "void Go() { Action Step = null; Step(); }",
        "void Go() { Use((Step, n) => Step(n)); }",
        "void Go() { Use(Step => Step()); }",
        "void Go(object o) { if (o is Action Step) Step(); }",
        "void Go() { Find(out var Step); Step(); }",
        "void Go() { foreach (var Step in All) Step(); }",
        "void Go() { void Run(Action Step) { Step(); } }",
        "void Go() { if (o is N.Box<Item> Step) Step(); }",
        "void Go() { if (o is not var (Step, n)) return; Step(); }",
        "void Go() { a?.B = 1; Step(); }",
    ] {
        let found = names(&format!("class C {{ {body} }}"));
        assert!(!found.contains(&"Step".to_string()), "{body}: {found:?}");
    }
}

#[test]
fn own_member_calls_ac_2_a_delegate_member_or_nameof_records_nothing() {
    for source in [
        "class C { Action Step; void Go() { Step(); } }",
        "class C { event Action Step; void Go() { Step(); } }",
        "class C { event Action Step { add {} remove {} } void Go() { Step(); } }",
        "class C(Action Step) { void Go() { Step(); } }",
        "class C { void Step() {} string Go() => nameof(Step); }",
        "class C { Action A { set { value(); } } }",
        "class C { event Action A { add { value(); } remove {} } }",
        "Step();",
    ] {
        assert_eq!(names(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn own_member_calls_ac_2_a_name_bound_in_another_member_or_type_does_not_withhold() {
    let src =
        "class C { void Other(Action Step) {} void Go() { Step(); } class D { Action Step; } }";
    assert_eq!(names(src), vec!["Step".to_string()]);
}

#[test]
fn own_member_calls_ac_1_a_bare_publish_call_keeps_its_publish_record() {
    let e = extract_src("class C { void Go() { PublishAsync<Paid>(default); } }");
    assert_eq!(e.publishes.len(), 1);
    assert_eq!(e.publishes[0].verb, "PublishAsync");
}

#[test]
fn own_member_calls_ac_1_a_name_bound_in_a_sibling_scope_does_not_withhold() {
    for body in [
        "void Go() { Step(); Action<int> a = Step => Use(Step); }",
        "void Go() { Action<int> a = delegate(int Step) { }; Step(); }",
        "void Go() { { Action Step = null; } Step(); }",
        "void Go() { { void Step() {} } Step(); }",
        "void Go() { foreach (var Step in a) {} Step(); }",
        "void Go() { for (var Step = 0;;) {} Step(); }",
        "void Go() { try {} catch (E Step) {} Step(); }",
        "void Go() { void Run(Action Step) {} Step(); }",
        "Action<int> _a = Step => Use(Step); void Go() { Step(); }",
    ] {
        let found = names(&format!("class C {{ {body} }}"));
        assert_eq!(
            found.iter().filter(|n| *n == "Step").count(),
            1,
            "{body}: {found:?}"
        );
    }
}

#[test]
fn own_member_calls_ac_2_a_verbatim_name_is_the_same_name() {
    for body in [
        "void Go(Action @Step) { Step(); }",
        "void Go(Action St\\u0065p) { Step(); }",
        "void Go(Action Step) { @Step(); }",
        "void Go() { Action @Step = null; Step(); }",
        "event Action @Step; void Go() { Step(); }",
        "Action @Step; void Go() { Step(); }",
    ] {
        let found = names(&format!("class C {{ {body} }}"));
        assert!(
            !found.iter().any(|n| n.ends_with("Step")),
            "{body}: {found:?}"
        );
    }
}
