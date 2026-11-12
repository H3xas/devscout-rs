use super::*;

fn precise_targets(source: &[(&str, &str)], member: &str) -> Vec<String> {
    let graph = resolve_graph(&no_git_root(), &fragments_for(source));
    graph
        .edges
        .iter()
        .filter_map(|edge| match edge {
            Edge::UsesMember {
                from_file,
                member: name,
                to,
                heuristic,
                ..
            } if from_file == "Use/Run.cs" && name.as_deref() == Some(member) && !heuristic => {
                Some(to.clone())
            }
            _ => None,
        })
        .collect()
}

const CROSSED: &str = "namespace App { public class Picker { public void Choose(int left, double right) {} public void Choose(double left, int right) {} } }";
const INCOMPATIBLE: &str = "namespace App { public class Sender { public void Deliver(string body) {} public void Deliver(byte[] body) {} } }";

#[test]
fn overload_abstention_ac_2_crossed_numeric_group_abstains_for_two_known_int_arguments() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", CROSSED),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Picker picker) { picker.Choose(1, 1); } } }",
        ),
    ];
        assert!(precise_targets(&files, "Choose").is_empty());
    })
}

#[test]
fn overload_abstention_ac_2_crossed_numeric_group_abstains_under_renaming_and_reversed_declarations(
) {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Types.cs",
            "namespace App { public class Selector { public void Pick(double left, int right) {} public void Pick(int left, double right) {} } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Renamed { public void Run(Selector selector) { selector.Pick(7, 3); } } }",
        ),
    ];
        let graph = resolve_graph(&no_git_root(), &fragments_for(&files));
        let targets: Vec<&str> = graph
            .edges
            .iter()
            .filter_map(|edge| match edge {
                Edge::UsesMember {
                    from_file,
                    member: Some(name),
                    to,
                    heuristic,
                    ..
                } if from_file == "Use/Run.cs" && name == "Pick" && !heuristic => Some(to.as_str()),
                _ => None,
            })
            .collect();
        assert!(targets.is_empty());
    })
}

#[test]
fn overload_abstention_ac_2_crossed_numeric_group_abstains_for_a_local_and_a_this_receiver() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", CROSSED),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run() { var picker = new Picker(); picker.Choose(1, 2); } } }",
        ),
        (
            "Self/Inner.cs",
            "namespace App { public class Inner { public void Choose(int left, double right) {} public void Choose(double left, int right) {} public void Go() { this.Choose(3, 4); } } }",
        ),
    ];
        let graph = resolve_graph(&no_git_root(), &fragments_for(&files));
        let targets: Vec<&str> = graph
            .edges
            .iter()
            .filter_map(|edge| match edge {
                Edge::UsesMember {
                    from_file,
                    member: Some(name),
                    to,
                    heuristic,
                    ..
                } if name == "Choose"
                    && !heuristic
                    && (from_file == "Use/Run.cs" || from_file == "Self/Inner.cs") =>
                {
                    Some(to.as_str())
                }
                _ => None,
            })
            .collect();
        assert!(targets.is_empty());
    })
}

#[test]
fn overload_abstention_ac_2_crossed_numeric_group_abstains_for_a_qualified_static_call() {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Types.cs",
            "namespace App { public static class Calculator { public static void Choose(int left, double right) {} public static void Choose(double left, int right) {} } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run() { App.Calculator.Choose(1, 1); } } }",
        ),
    ];
        assert!(precise_targets(&files, "Choose").is_empty());
    })
}

#[test]
fn overload_abstention_ac_3_an_incompatible_bool_argument_abstains_for_the_string_and_byte_array_group(
) {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", INCOMPATIBLE),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Sender sender) { sender.Deliver(true); } } }",
        ),
    ];
        assert!(precise_targets(&files, "Deliver").is_empty());
    })
}

#[test]
fn overload_abstention_ac_3_an_incompatible_declared_bool_parameter_abstains_under_renaming_and_reordering(
) {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Types.cs",
            "namespace App { public class Deliverer { public void Send(byte[] body) {} public void Send(string body) {} } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Renamed { public void Run(Deliverer deliverer, bool accepted) { deliverer.Send(accepted); } } }",
        ),
    ];
        let graph = resolve_graph(&no_git_root(), &fragments_for(&files));
        let targets: Vec<&str> = graph
            .edges
            .iter()
            .filter_map(|edge| match edge {
                Edge::UsesMember {
                    from_file,
                    member: Some(name),
                    to,
                    heuristic,
                    ..
                } if from_file == "Use/Run.cs" && name == "Send" && !heuristic => Some(to.as_str()),
                _ => None,
            })
            .collect();
        assert!(targets.is_empty());
    })
}

#[test]
fn overload_abstention_ac_3_an_incompatible_bool_argument_abstains_for_a_qualified_static_call() {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Types.cs",
            "namespace App { public static class Mailer { public static void Send(string body) {} public static void Send(byte[] body) {} } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run() { App.Mailer.Send(true); } } }",
        ),
    ];
        assert!(precise_targets(&files, "Send").is_empty());
    })
}

#[test]
fn overload_abstention_ac_4_each_valid_argument_pair_of_the_crossed_group_still_binds() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", CROSSED),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Picker picker) { picker.Choose(1, 2.0); picker.Choose(2.0, 1); } } }",
        ),
    ];
        assert_eq!(
            precise_targets(&files, "Choose"),
            vec!["App.Picker", "App.Picker"]
        );
    })
}

#[test]
fn overload_abstention_ac_4_an_exact_overload_dominates_the_crossed_group() {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Types.cs",
            "namespace App { public class Picker { public void Choose(int left, double right) {} public void Choose(double left, int right) {} public void Choose(int left, int right) {} } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Picker picker) { picker.Choose(1, 1); } } }",
        ),
    ];
        assert_eq!(precise_targets(&files, "Choose"), vec!["App.Picker"]);
    })
}

#[test]
fn overload_abstention_ac_4_the_string_and_byte_array_group_binds_each_accepted_argument() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", INCOMPATIBLE),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Sender sender, byte[] bytes) { sender.Deliver(\"text\"); sender.Deliver(bytes); } } }",
        ),
    ];
        assert_eq!(
            precise_targets(&files, "Deliver"),
            vec!["App.Sender", "App.Sender"]
        );
    })
}

#[test]
fn overload_abstention_ac_4_a_bool_overload_makes_the_bool_call_precise() {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Types.cs",
            "namespace App { public class Sender { public void Deliver(string body) {} public void Deliver(byte[] body) {} public void Deliver(bool accepted) {} } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Sender sender) { sender.Deliver(true); } } }",
        ),
    ];
        assert_eq!(precise_targets(&files, "Deliver"), vec!["App.Sender"]);
    })
}

#[test]
fn overload_abstention_ac_4_more_than_one_matching_overload_alone_is_not_ambiguity() {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Types.cs",
            "namespace App { public class Receiver { public void Apply(int count, double ratio) {} public void Apply(string label) {} } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Receiver receiver) { receiver.Apply(1, 2.0); } } }",
        ),
    ];
        assert_eq!(precise_targets(&files, "Apply"), vec!["App.Receiver"]);
    })
}

#[test]
fn overload_abstention_ac_4_unknown_null_object_params_and_generic_shapes_do_not_trigger_the_veto()
{
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", CROSSED),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Picker picker) { picker.Choose(missing, null); } } }",
        ),
        (
            "Loose/Types.cs",
            "namespace Loose { public class Wide { public void Mix(object left, double right) {} public void Mix(int left, double right) {} public void Pack(params int[] values) {} } }",
        ),
        (
            "Loose/Use.cs",
            "namespace Loose { public class Other { public void Go(Wide wide) { wide.Mix(1, 2); wide.Pack(1, 2, 3); } } }",
        ),
    ];
        let graph = resolve_graph(&no_git_root(), &fragments_for(&files));
        let mut targets: Vec<(&str, &str)> = graph
            .edges
            .iter()
            .filter_map(|edge| match edge {
                Edge::UsesMember {
                    from_file,
                    member: Some(name),
                    to,
                    heuristic,
                    ..
                } if !heuristic && (name == "Choose" || name == "Mix" || name == "Pack") => {
                    Some((from_file.as_str(), to.as_str()))
                }
                _ => None,
            })
            .collect();
        targets.sort();
        assert_eq!(
            targets,
            vec![
                ("Loose/Use.cs", "Loose.Wide"),
                ("Loose/Use.cs", "Loose.Wide"),
                ("Use/Run.cs", "App.Picker"),
            ]
        );
    })
}

#[test]
fn overload_abstention_ac_4_identical_parameter_descriptors_do_not_establish_the_veto() {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Types.cs",
            "namespace App { public class Receiver { public void Set(int value) {} public void Set(ref int value) {} } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Receiver receiver) { receiver.Set(1); } } }",
        ),
    ];
        assert_eq!(precise_targets(&files, "Set"), vec!["App.Receiver"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_4_a_string_argument_keeps_the_precise_edge() {
    crate::test_process::run_test(None, || {
        let files = [
        (
            "Domain/Types.cs",
            "namespace App { public class ÄString {} public class Sender { public void Deliver(string body) {} public void Deliver(ÄString body) {} } }",
        ),
        (
            "Use/Run.cs",
            "namespace App { public class Runner { public void Run(Sender sender, string body) { sender.Deliver(body); } } }",
        ),
    ];
        assert_eq!(precise_targets(&files, "Deliver"), vec!["App.Sender"]);
    })
}
