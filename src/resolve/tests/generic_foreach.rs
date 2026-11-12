use super::*;

// Two bases the receiver's base chain reaches, each declaring `Use` for one
// `Box` type argument. The argument's own type argument is the only thing
// that separates them, so a recovered fact picks one and an unknown argument
// falls to whichever base comes first -- and the incompatible one is written
// first, which is what makes the pair tell the two answers apart.
const DOMAIN: &str = "namespace App { \
     public class Box<T> { public void Ping() {} } \
     public class Item {} public class Gadget {} \
     public interface IItemUser { void Use(Box<Item> value); } \
     public interface IGadgetUser { void Use(Box<Gadget> value); } \
     public interface ICombined : IGadgetUser, IItemUser {} }";

fn edges(run: &str, member: &str) -> Vec<(String, bool)> {
    let graph = resolve_graph(
        &no_git_root(),
        &fragments_for(&[("Domain/Types.cs", DOMAIN), ("Use/Run.cs", run)]),
    );
    graph
        .edges
        .iter()
        .filter_map(|edge| match edge {
            Edge::UsesMember {
                from_file,
                to,
                heuristic,
                member: m,
                ..
            } if from_file == "Use/Run.cs" && m.as_deref() == Some(member) => {
                Some((to.clone(), *heuristic))
            }
            _ => None,
        })
        .collect()
}

fn runner(body: &str) -> String {
    format!("namespace App {{ public class Runner {{ {body} }} }}")
}

const PARAMS: &str = "ICombined receiver, System.Collections.Generic.List<Box<Item>> boxes";

#[test]
fn generic_foreach_ac_2_the_recovered_argument_binds_the_compatible_owner() {
    crate::test_process::run_test(None, || {
        let run = runner(&format!(
            "public void Run({PARAMS}) {{ foreach (Box<Item> x in boxes) {{ receiver.Use(x); }} }}"
        ));
        assert_eq!(
            edges(&run, "Use"),
            vec![("App.IItemUser".to_string(), false)],
            "the recovered `Box<Item>` selects the owner that accepts it, though \
         the incompatible owner is reached first"
        );
    })
}

#[test]
fn generic_foreach_ac_2_receiver_calls_keep_the_declared_generic_receiver() {
    crate::test_process::run_test(None, || {
        let run = runner(&format!(
            "public void Run({PARAMS}) {{ foreach (Box<Item> x in boxes) {{ x.Ping(); }} }}"
        ));
        assert_eq!(edges(&run, "Ping"), vec![("App.Box".to_string(), false)]);
    })
}

#[test]
fn generic_foreach_ac_3_outside_the_loop_the_construct_withholds() {
    crate::test_process::run_test(None, || {
        let run = runner(&format!(
            "public void Run({PARAMS}) {{ \
         foreach (Box<Item> x in boxes) {{ receiver.Use(x); }} \
         receiver.Use(x); }}"
        ));
        assert_eq!(
            edges(&run, "Use"),
            vec![
                ("App.IItemUser".to_string(), false),
                ("App.IGadgetUser".to_string(), false),
            ],
            "inside the loop the recovered type decides; outside every declaring \
         construct nothing does, so the first base answers"
        );
    })
}

#[test]
fn generic_foreach_ac_3_agreeing_loops_keep_the_recovered_type() {
    crate::test_process::run_test(None, || {
        let run = runner(&format!(
            "public void Run({PARAMS}) {{ \
         foreach (Box<Item> x in boxes) {{ }} \
         foreach (Box<Item> x in boxes) {{ receiver.Use(x); }} }}"
        ));
        assert_eq!(
            edges(&run, "Use"),
            vec![("App.IItemUser".to_string(), false)]
        );
    })
}

#[test]
fn generic_foreach_ac_3_a_conflicting_declaration_leaves_the_argument_fail_open() {
    crate::test_process::run_test(None, || {
        for body in [
        "Box<Gadget> x = null; foreach (Box<Item> x in boxes) { receiver.Use(x); }",
        "foreach (Box<Item> x in boxes) { receiver.Use(x); } Box<Gadget> x = null;",
        "foreach (Box<Item> x in boxes) { } foreach (Box<Gadget> x in gadgets) { receiver.Use(x); }",
    ] {
        let run = runner(&format!("public void Run({PARAMS}) {{ {body} }}"));
        let got = edges(&run, "Use");
        assert!(
            !got.iter().any(|(to, h)| to == "App.IItemUser" && !h),
            "{body}: two different facts collapse, so nothing selects this owner: {got:?}"
        );
    }
    })
}

#[test]
fn generic_foreach_ac_4_a_failed_recovery_leaves_the_loop_fail_open() {
    crate::test_process::run_test(None, || {
        let run = runner(&format!(
            "Box<Gadget> x; public void Run({PARAMS}) {{ \
         foreach (@Box<Item> x in boxes) {{ receiver.Use(x); }} }}"
        ));
        assert_eq!(
            edges(&run, "Use"),
            vec![("App.IGadgetUser".to_string(), false)],
            "an unreadable candidate recovers no type, so the argument stays \
         unvetoed and the first base answers -- never the same-name field's \
         own type, which would have selected the same owner here"
        );
        assert!(
            !edges(&run, "Use")
                .iter()
                .any(|(to, h)| to == "App.IItemUser" && !h),
            "and the loop's own written header never decides"
        );
    })
}

fn settlement_edges(body: &str) -> Vec<Edge> {
    let run = runner(&format!(
        "Box<Item> x; public void Run({PARAMS}) {{\n{body}\n}}"
    ));
    resolve_graph(
        &no_git_root(),
        &fragments_for(&[("Domain/Types.cs", DOMAIN), ("Use/Run.cs", &run)]),
    )
    .edges
    .iter()
    .filter(|edge| {
        matches!(edge, Edge::UsesMember { from_file, member: Some(m), .. }
            if from_file == "Use/Run.cs" && (m == "Use" || m == "Ping"))
    })
    .cloned()
    .collect()
}

fn assert_unknown_edges(constructs: &[&str]) {
    let control = settlement_edges("{ Make(out var x); receiver.Use(x); x.Ping(); }");
    assert_eq!(control.len(), 2);
    assert!(control.iter().any(|edge| matches!(edge,
        Edge::UsesMember { to, member: Some(m), heuristic: false, .. }
        if m == "Use" && to == "App.IGadgetUser")));
    assert!(control.iter().any(|edge| matches!(edge,
        Edge::UsesMember { to, member: Some(m), heuristic: true, .. }
        if m == "Ping" && to == "App.Box")));
    let expected: Vec<_> = (0..constructs.len())
        .flat_map(|i| {
            control.iter().cloned().map(move |mut edge| {
                if let Edge::UsesMember { from_line, .. } = &mut edge {
                    *from_line += i;
                }
                edge
            })
        })
        .collect();
    assert_eq!(settlement_edges(&constructs.join("\n")), expected);
}

#[test]
fn foreach_settlement_ac_4_two_loop_orders_match_unknown_argument_and_receiver_controls() {
    crate::test_process::run_test(None, || {
        let known = "foreach (Box<Item> x in boxes) { receiver.Use(x); x.Ping(); }";
        let unknown = "foreach (@Box<Other> x in others) { receiver.Use(x); x.Ping(); }";
        assert_unknown_edges(&[known, unknown]);
        assert_unknown_edges(&[unknown, known]);
    })
}

#[test]
fn foreach_settlement_ac_4_ordinary_siblings_match_unknown_controls_in_both_orders() {
    crate::test_process::run_test(None, || {
        let unknown = "foreach (@Box<Other> x in others) { receiver.Use(x); x.Ping(); }";
        for ordinary in [
            "{ Gadget x = null; receiver.Use(x); x.Ping(); }",
            "foreach (Gadget x in gadgets) { receiver.Use(x); x.Ping(); }",
        ] {
            assert_unknown_edges(&[ordinary, unknown]);
            assert_unknown_edges(&[unknown, ordinary]);
        }
    })
}

#[test]
fn foreach_settlement_ac_4_six_three_loop_orders_match_complete_unknown_edge_records() {
    crate::test_process::run_test(None, || {
        let loops = [
            "foreach (Box<Item> x in boxes) { receiver.Use(x); x.Ping(); }",
            "foreach (Box<Gadget> x in gadgets) { receiver.Use(x); x.Ping(); }",
            "foreach (@Box<Other> x in others) { receiver.Use(x); x.Ping(); }",
        ];
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            assert_unknown_edges(&order.map(|i| loops[i]));
        }
    })
}
