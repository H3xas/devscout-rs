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
