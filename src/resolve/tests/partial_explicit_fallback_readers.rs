use super::super::argument_compatibility::call_admits;
use super::super::argument_types::materialize;
use super::super::arity::{method_arity_admits, method_call_admits, CallArity};
use super::super::bus::{structural_non_dispatch, verb_overloads};
use super::super::bus_vocab::{def_receives_message, resolve_message_identity, MessageIdentity};
use super::super::delegate_shape::delegate_shape;
use super::super::index::build_def_index;
use super::super::lambda_arity::lambda_arity_admits;
use super::super::members::declares_member_any_visibility;
use super::super::receiver::lambda_slot_receiver_type;
use super::super::scope::FileUsings;
use super::partial_explicit_fallback_cases::*;
use super::*;
use crate::graph::{FragArgType, FragLambdaShape, FragLambdaSlot};

fn reader_files(first: &str, second: &str) -> Files {
    let mut files = partial_files(first, second);
    files.extend(fragments_for(&[("App/Types.cs", "namespace App; public class Widget { } public class Gadget { } public class OrderPlaced { } public delegate void Handler(Widget w);")]));
    files
}

fn reader_parity<T: std::fmt::Debug + PartialEq>(mut files: Files, read: impl Fn(&Files) -> T) {
    damage(&mut files, "Send");
    both_orders(files, |files, unmarked| {
        assert_eq!(read(files), read(unmarked))
    });
}

fn call(arg_count: usize) -> FragRef {
    receiver_ref("p", "Send", "App", "Pick", Some(arg_count))
}

#[test]
fn partial_explicit_fallback_ac_3_receiver_ambiguous_lambda_parameter() {
    crate::test_process::run_test(None, || {
        reader_parity(
            reader_files(
                "public void Send(System.Action<Widget> a) { }",
                "void I.Send(System.Action<Gadget> a) { }",
            ),
            |files| {
                let index = build_def_index(files);
                let contexts = contexts_for(files);
                let slot = FragLambdaSlot {
                    owner: "Pick".into(),
                    member: "Send".into(),
                    arg_count: 1,
                    arg_index: 0,
                    arity: 1,
                    index: 0,
                };
                let answer = lambda_slot_receiver_type(
                    &index,
                    &contexts,
                    "App",
                    &FileUsings::default(),
                    &call(1),
                    &slot,
                )
                .map(|t| t.type_name);
                assert_eq!(answer, None);
                answer
            },
        );
    })
}

#[test]
fn partial_explicit_fallback_ac_3_argument_compatibility_keeps_the_sibling() {
    crate::test_process::run_test(None, || {
        reader_parity(
            reader_files(
                "public void Send(Widget w) { }",
                "void I.Send(Gadget g) { }",
            ),
            |files| {
                let index = build_def_index(files);
                let mut r = call(1);
                r.arg_types = Some(vec![Some(FragArgType::Known("Gadget".into()))]);
                let answer = call_admits(
                    &index,
                    &contexts_for(files),
                    def_index(&index, "App.Pick"),
                    &r,
                    "App/First.cs",
                );
                assert!(answer);
                answer
            },
        );
    })
}

#[test]
fn partial_explicit_fallback_ac_3_lambda_arity_keeps_the_sibling() {
    crate::test_process::run_test(None, || {
        reader_parity(
            reader_files(
                "public void Send(System.Action a) { }",
                "void I.Send(System.Action<int> a) { }",
            ),
            |files| {
                let index = build_def_index(files);
                let mut r = call(1);
                r.lambda_arg_arity = Some(vec![Some(1)]);
                r.lambda_arg_shape = Some(vec![Some(FragLambdaShape {
                    value_only: false,
                    implicitly_typed: true,
                })]);
                let answer = lambda_arity_admits(
                    &index,
                    &contexts_for(files),
                    def_index(&index, "App.Pick"),
                    Some("Send"),
                    &r,
                );
                assert!(answer);
                answer
            },
        );
    })
}

#[test]
fn partial_explicit_fallback_ac_3_delegate_shape_preserves_the_delegate() {
    crate::test_process::run_test(None, || {
        reader_parity(
            reader_files(
                "public void Send(Widget w) { }",
                "void I.Send(Gadget g) { }",
            ),
            |files| {
                let index = build_def_index(files);
                let shape = delegate_shape(
                    "Handler",
                    &index,
                    &contexts_for(files),
                    def_index(&index, "App.Pick"),
                    "App/First.cs",
                )
                .unwrap();
                assert_eq!(shape.params, ["Widget"]);
                shape.params
            },
        );
    })
}

#[test]
fn partial_explicit_fallback_ac_3_bus_dispatch_keeps_the_non_message_overload() {
    crate::test_process::run_test(None, || {
        reader_parity(
            reader_files(
                "public void Send(Widget w) { }",
                "void I.Send(Gadget g) { }",
            ),
            |files| {
                let index = build_def_index(files);
                let contexts = contexts_for(files);
                let context = &contexts["App/First.cs"];
                let message =
                    resolve_message_identity("Widget", "App", &[], context, &index, &contexts)
                        .unwrap();
                let answer = structural_non_dispatch(
                    "Send",
                    1,
                    message,
                    "App",
                    &[],
                    context,
                    &index,
                    &contexts,
                );
                assert!(!answer);
                answer
            },
        );
    })
}

#[test]
fn partial_explicit_fallback_ac_3_bus_verbs_keep_each_fragments_ranges() {
    crate::test_process::run_test(None, || {
        reader_parity(reader_files("public void Send(int n = 0) { }", "public void Send(System.Linq.Expressions.Expression<System.Func<Widget>> e) { } void I.Send(Widget w, int n = 0) { }"), |files| {
            let index = build_def_index(files);
            let mut pool = verb_overloads(files, &index);
            let overloads = pool.remove("Send").unwrap();
            assert_eq!(overloads.len(), 3);
            overloads
        });
    })
}

#[test]
fn partial_explicit_fallback_ac_3_bus_vocab_preserves_explicit_pairing() {
    crate::test_process::run_test(None, || {
        let mut files = reader_files(
            "public void Send(Gadget g) { }",
            "void I.Send(ConsumeContext<OrderPlaced> c) { }",
        );
        files[0] = fragments_for(&[("App/First.cs", "namespace App; public partial class Pick : IConsumer<OrderPlaced> { public void Send(Gadget g) { } }")]).remove(0);
        reader_parity(files, |files| {
            let index = build_def_index(files);
            let answer = def_receives_message(
                def_index(&index, "App.Pick"),
                MessageIdentity::plain(def_index(&index, "App.OrderPlaced")),
                &index,
                &contexts_for(files),
            );
            assert!(answer);
            answer
        });
    })
}

#[test]
fn partial_explicit_fallback_ac_3_argument_types_preserve_ordered_return_facts() {
    crate::test_process::run_test(None, || {
        reader_parity(
            reader_files(
                "public Widget Send() { return null; }",
                "Gadget I.Send() { return null; }",
            ),
            |files| {
                let index = build_def_index(files);
                let fact = FragArgType::Member {
                    owner: "Pick".into(),
                    member: "Send".into(),
                    receiver_args: None,
                    call: true,
                };
                let answer = materialize(
                    &fact,
                    "App/First.cs",
                    &call(0),
                    &index,
                    &contexts_for(files),
                );
                assert!(answer.is_some());
                answer
            },
        );
    })
}

#[test]
fn partial_explicit_fallback_ac_3_arity_member_vouching_and_receiver_edges() {
    crate::test_process::run_test(None, || {
        let mut files = reader_files(
            "public void Send(int a) { this.Send(1, 2); }",
            "void I.Send(int a, int b) { }",
        );
        files.extend(fragments_for(&[(
            "Use/Run.cs",
            "namespace App; public class Runner { public void Run(Pick p) { p.Send(1, 2); } }",
        )]));
        reader_parity(files, |files| {
            let index = build_def_index(files);
            let pick = def_index(&index, "App.Pick");
            let arity = CallArity {
                values: 2,
                type_args: None,
            };
            let answer = (
                method_arity_admits(&index, pick, "Send", 2),
                method_call_admits(&index, pick, "Send", arity),
                declares_member_any_visibility(&index, pick, Some("Send"), Some(arity)),
                precise_targets(files, "Use/Run.cs", "Send"),
                precise_targets(files, "App/First.cs", "Send"),
            );
            assert_eq!(
                answer,
                (
                    true,
                    true,
                    true,
                    vec!["App.Pick".into()],
                    vec!["App.Pick".into()]
                )
            );
            answer
        });
    })
}
