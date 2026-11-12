use std::collections::HashMap;

use crate::graph::{Edge, FragArgType, FragLambdaShape, FragLambdaSlot, Fragment};

use super::super::argument_compatibility::call_admits;
use super::super::argument_types::materialize;
use super::super::arity::{method_arity_admits, method_call_admits, CallArity};
use super::super::bus::{structural_non_dispatch, verb_overloads};
use super::super::bus_vocab::{def_receives_message, resolve_message_identity, MessageIdentity};
use super::super::delegate_shape::delegate_shape;
use super::super::index::{build_def_index, DefIndex};
use super::super::lambda_arity::lambda_arity_admits;
use super::super::members::declares_member_any_visibility;
use super::super::receiver::lambda_slot_receiver_type;
use super::super::scope::{FileContext, FileUsings};
use super::*;

fn contexts_for(files: &[(String, Fragment)]) -> HashMap<String, FileContext> {
    files
        .iter()
        .map(|(file, _)| {
            (
                file.clone(),
                FileContext {
                    usings: FileUsings::default(),
                    aliases: HashMap::new(),
                },
            )
        })
        .collect()
}

fn def_index(index: &DefIndex, name: &str) -> usize {
    index
        .defs
        .iter()
        .position(|d| d.name == name)
        .expect("def present")
}

fn call_ref(member: &str, receiver_type: &str, arg_count: usize) -> crate::graph::FragRef {
    receiver_ref("p", member, "App", receiver_type, Some(arg_count))
}

#[test]
fn explicit_overloads_ac_5_receiver_reads_the_lookup_overload_only() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[(
            "App/Pick.cs",
            "namespace App;\n\
         public class Widget { public void Run() { } }\n\
         public class Gadget { }\n\
         public interface IApply { void Apply(System.Action<Gadget> a); }\n\
         public class Pick : IApply\n\
         {\n\
         \tpublic void Apply(System.Action<Widget> a) { }\n\
         \tvoid IApply.Apply(System.Action<Gadget> a) { }\n\
         }\n",
        )]);
        let index = build_def_index(&files);
        let contexts = contexts_for(&files);
        let pick = def_index(&index, "Pick");
        let slot = FragLambdaSlot {
            owner: "Pick".into(),
            member: "Apply".into(),
            arg_count: 1,
            arg_index: 0,
            arity: 1,
            index: 0,
        };
        let r = call_ref("Apply", "Pick", 1);
        let found =
            lambda_slot_receiver_type(&index, &contexts, "App", &FileUsings::default(), &r, &slot);
        assert_eq!(
            found.map(|t| t.type_name),
            Some("Widget".to_string()),
            "the public overload alone types the lambda parameter"
        );
        assert!(
            index.member_lists[pick].method_params["Apply"][1].explicit,
            "the second overload really is the explicit implementation"
        );
    })
}

#[test]
fn explicit_overloads_ac_5_argument_compatibility_admits_through_the_lookup_view() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[(
            "App/Pick.cs",
            "namespace App;\n\
         public class Widget { }\n\
         public class Gadget { }\n\
         public interface ISend { void Send(Gadget g); }\n\
         public class Base { public void Send(Gadget g) { } }\n\
         public class Pick : Base, ISend\n\
         {\n\
         \tpublic void Send(Widget w) { }\n\
         \tvoid ISend.Send(Gadget g) { }\n\
         }\n",
        )]);
        let index = build_def_index(&files);
        let contexts = contexts_for(&files);
        let pick = def_index(&index, "Pick");
        let mut r = call_ref("Send", "Pick", 1);
        r.arg_types = Some(vec![Some(FragArgType::Known("Gadget".to_string()))]);
        assert!(
            !call_admits(&index, &contexts, pick, &r, "App/Pick.cs"),
            "the explicit Send(Gadget) does not admit a call on the class"
        );
    })
}

#[test]
fn explicit_overloads_ac_5_lambda_arity_admits_through_the_lookup_view() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[(
            "App/Pick.cs",
            "namespace App;\n\
         public interface IRun { void Run(System.Action<int> a); }\n\
         public class Base { public void Run(System.Action<int> a) { } }\n\
         public class Pick : Base, IRun\n\
         {\n\
         \tpublic void Run(System.Action a) { }\n\
         \tvoid IRun.Run(System.Action<int> a) { }\n\
         }\n",
        )]);
        let index = build_def_index(&files);
        let contexts = contexts_for(&files);
        let pick = def_index(&index, "Pick");
        let mut r = call_ref("Run", "Pick", 1);
        r.lambda_arg_arity = Some(vec![Some(1)]);
        r.lambda_arg_shape = Some(vec![Some(FragLambdaShape {
            value_only: false,
            implicitly_typed: true,
        })]);
        assert!(
            !lambda_arity_admits(&index, &contexts, pick, Some("Run"), &r),
            "the public Run(Action) cannot take a one-parameter lambda"
        );
    })
}

#[test]
fn explicit_overloads_ac_5_delegate_shape_reads_the_delegate_def_alone() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[(
            "App/Pick.cs",
            "namespace App;\n\
         public delegate void Handler(Widget w);\n\
         public class Widget { }\n\
         public class Gadget { }\n\
         public interface IInvoke { void Invoke(Gadget g); }\n\
         public class Pick : IInvoke\n\
         {\n\
         \tpublic void Invoke(Widget w) { }\n\
         \tvoid IInvoke.Invoke(Gadget g) { }\n\
         \tpublic void Take(Handler h) { }\n\
         }\n",
        )]);
        let index = build_def_index(&files);
        let contexts = contexts_for(&files);
        let pick = def_index(&index, "Pick");
        let shape = delegate_shape("Handler", &index, &contexts, pick, "App/Pick.cs")
            .expect("the in-graph delegate is readable");
        assert_eq!(
        shape.params,
        vec!["Widget".to_string()],
        "the delegate def declares the parameter list, so the class's explicit Invoke cannot change it"
    );
    })
}

#[test]
fn explicit_overloads_ac_5_bus_refuses_a_site_only_through_the_lookup_view() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[
        (
            "Bus/Types.cs",
            "namespace App.Bus { public class Widget { } public class Gadget { } }",
        ),
        (
            "Bus/Helper.cs",
            "namespace App.Bus { public class Helper { public void Publish(Widget w) { } void External.IPublisher.Publish(Gadget g) { } } }",
        ),
    ]);
        let index = build_def_index(&files);
        let contexts = contexts_for(&files);
        let helper_ctx = contexts.get("Bus/Helper.cs").expect("helper context");
        let message =
            resolve_message_identity("Widget", "App.Bus", &[], helper_ctx, &index, &contexts)
                .expect("Widget resolves");
        assert!(
            structural_non_dispatch(
                "Publish",
                1,
                message,
                "App.Bus",
                &[],
                helper_ctx,
                &index,
                &contexts,
            ),
            "the public overload alone takes the message, so the site is refused as non-dispatch"
        );
    })
}

#[test]
fn explicit_overloads_ac_5_bus_verb_overloads_skips_the_explicit_overload() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[(
        "Bus/Verbs.cs",
        "namespace App.Bus { public class Helper { public void Setup(System.Linq.Expressions.Expression<System.Func<Widget>> e) { } void External.ISetup.Setup(Widget w) { } } public class Widget { } }",
    )]);
        let index = build_def_index(&files);
        let overloads = verb_overloads(&files, &index);
        assert_eq!(
            overloads.get("Setup").map(Vec::len),
            Some(1),
            "only the public overload joins the verb pool"
        );
    })
}

#[test]
fn explicit_overloads_ac_5_bus_vocab_counts_the_explicit_implementation() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[(
            "Bus/Consumer.cs",
            "namespace App;\n\
         public class OrderPlaced { }\n\
         public class Other { }\n\
         public class Consumer : IConsumer<OrderPlaced>\n\
         {\n\
         \tpublic void Consume(Other o) { }\n\
         \tvoid IConsumer<OrderPlaced>.Consume(ConsumeContext<OrderPlaced> c) { }\n\
         }\n",
        )]);
        let index = build_def_index(&files);
        let contexts = contexts_for(&files);
        let consumer = def_index(&index, "Consumer");
        let order = def_index(&index, "OrderPlaced");
        assert!(
            def_receives_message(consumer, MessageIdentity::plain(order), &index, &contexts),
            "the pairing reader keeps the explicit Consume and finds the message"
        );
    })
}

#[test]
fn explicit_overloads_ac_5_argument_types_materializes_a_single_lookup_overload() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[(
            "App/Pick.cs",
            "namespace App;\n\
         public class Widget { }\n\
         public class Gadget { }\n\
         public interface IMake { Gadget Make(); }\n\
         public class Pick : IMake\n\
         {\n\
         \tpublic Widget Make() { return null; }\n\
         \tGadget IMake.Make() { return null; }\n\
         }\n",
        )]);
        let index = build_def_index(&files);
        let contexts = contexts_for(&files);
        let r = call_ref("Make", "Pick", 0);
        let fact = FragArgType::Member {
            owner: "Pick".into(),
            member: "Make".into(),
            receiver_args: None,
            call: true,
        };
        assert_eq!(
            materialize(&fact, "App/Pick.cs", &r, &index, &contexts),
            Some("Widget".to_string()),
            "one lookup overload settles the argument's type"
        );
    })
}

#[test]
fn explicit_overloads_ac_5_arity_vouching_reads_the_lookup_overload_only() {
    crate::test_process::run_test(None, || {
        let files = fragments_for(&[
            (
                "App/Pick.cs",
                "namespace App;\n\
             public class Base { public void Go(int a, int b) { } }\n\
             public interface IGo { void Go(int a, int b); }\n\
             public class Pick : Base, IGo\n\
             {\n\
             \tpublic void Go(int a) { }\n\
             \tvoid IGo.Go(int a, int b) { }\n\
             }\n",
            ),
            (
                "Use/Run.cs",
                "namespace App { public class Runner { public void Run(Pick p) { p.Go(1, 2); } } }",
            ),
        ]);
        let index = build_def_index(&files);
        let pick = def_index(&index, "Pick");
        let call = CallArity {
            values: 2,
            type_args: None,
        };
        assert!(
            !method_arity_admits(&index, pick, "Go", 2),
            "the explicit two-argument overload does not admit a class-typed call"
        );
        assert!(!method_call_admits(&index, pick, "Go", call));
        assert!(!declares_member_any_visibility(
            &index,
            pick,
            Some("Go"),
            Some(call)
        ));

        let graph = resolve_graph(&no_git_root(), &files);
        let targets: Vec<&str> = graph
            .edges
            .iter()
            .filter_map(|edge| match edge {
                Edge::UsesMember {
                    from_file,
                    member: Some(name),
                    to,
                    heuristic: false,
                    ..
                } if from_file == "Use/Run.cs" && name == "Go" => Some(to.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            targets,
            vec!["App.Base"],
            "the base overload the call really binds earns the precise edge"
        );
    })
}

#[test]
fn explicit_overloads_ac_5_arity_vouching_keeps_the_base_edge_for_a_this_receiver() {
    crate::test_process::run_test(None, || {
        let files = [(
            "App/Pick.cs",
            "namespace App;\n\
         public class Base { public void Go(int a, int b) { } }\n\
         public interface IGo { void Go(int a, int b); }\n\
         public class Pick : Base, IGo\n\
         {\n\
         \tpublic void Go(int a) { this.Go(1, 2); }\n\
         \tvoid IGo.Go(int a, int b) { }\n\
         }\n",
        )];
        let graph = resolve_graph(&no_git_root(), &fragments_for(&files));
        let targets: Vec<&str> = graph
            .edges
            .iter()
            .filter_map(|edge| match edge {
                Edge::UsesMember {
                    from_file,
                    member: Some(name),
                    to,
                    heuristic: false,
                    ..
                } if from_file == "App/Pick.cs" && name == "Go" => Some(to.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            targets,
            vec!["App.Base"],
            "the this-shaped call reaches the base overload"
        );
    })
}
