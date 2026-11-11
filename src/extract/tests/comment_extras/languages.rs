use std::collections::BTreeMap;

use super::super::super::*;
use super::insertion::compare;

fn invariant(source: &str, suffix: &str) {
    let mut coverage = BTreeMap::new();
    compare(source, suffix, "focused language source", &mut coverage);
    assert!(
        coverage
            .get(&format!("accepted-{suffix}"))
            .copied()
            .unwrap_or_default()
            > 0
    );
}

#[test]
fn extractor_comment_extras_ac_2_registration_lambda_publish() {
    let source = r#"class Order {} class Host {
        Registrar reg; Bus bus;
        void M(Order msg) {
            services.AddSingleton<IService,Service>();
            bus.Publish(msg); bus.Publish<Order>(msg); bus.Publish(new Order());
            reg.Route("x", (o,e) => { e.Bind(); bus.Publish(msg); });
        }
    }"#;
    let facts = extract(source);
    assert_eq!(facts.registrations.len(), 1);
    assert_eq!(facts.registrations[0].service, "IService");
    assert_eq!(facts.registrations[0].implementation, "Service");
    assert_eq!(facts.publishes.len(), 5);
    assert_eq!(
        facts
            .publishes
            .iter()
            .map(|p| p.message.as_str())
            .collect::<Vec<_>>(),
        ["IService", "Order", "Order", "Order", "Order"]
    );
    let bind = facts
        .refs
        .iter()
        .find(|r| r.member.as_deref() == Some("Bind"))
        .unwrap();
    let slot = bind.receiver_lambda.as_ref().unwrap();
    assert_eq!(
        (slot.arg_count, slot.arg_index, slot.arity, slot.index),
        (2, 1, 2, 1)
    );
    assert!(facts.publishes.iter().any(|p| p.enclosing_call.is_some()));
    invariant(source, "cs");
}

#[test]
fn extractor_comment_extras_ac_2_local_function_delegate_argument() {
    let source = "class C { void M() { void Local(int x) {} this.Use(Local); } }";
    let facts = extract(source);
    let call = facts
        .refs
        .iter()
        .find(|r| r.member.as_deref() == Some("Use"))
        .unwrap();
    assert_eq!(call.lambda_arg_arity, Some(vec![Some(1)]));
    invariant(source, "cs");
}

#[test]
fn extractor_comment_extras_ac_3_member_types_and_field_indices() {
    let source="static class Extensions { public static void Use<T>(this Box<T> b, params T[] rest) {} } class C { void M(Expression<Func<T,bool>> e, Widget w) { this.Use((1)); (w as Gadget).Touch(); } }";
    let facts = extract(source);
    let ext = &facts.defs[0].extension_methods[0];
    assert_eq!(
        (&*ext.name, &*ext.this_type, ext.arity_max),
        ("Use", "Box", -1)
    );
    assert_eq!(
        facts.defs[0].method_params[0].1[0],
        vec!["this Box<*>", "*[]"]
    );
    assert!(facts.defs[1]
        .method_params
        .iter()
        .any(|(_, p)| p[0].contains(&"Expression<Func<T, bool>>".into())));
    invariant(source, "cs");
}

#[test]
fn extractor_comment_extras_ac_4_open_generic_comment_commas() {
    for generic in [
        "Dictionary<,>",
        "Dictionary</* ,,, */ ,>",
        "Dictionary<// ,,,\n,>",
        "Dictionary</*a,*//*b,*/ ,>",
        "Dictionary<int,string>",
    ] {
        let source = format!("class C {{ void M() {{ var t=typeof({generic}); }} }}");
        let facts = extract(&source);
        let reference = facts.refs.iter().find(|r| r.name == "Dictionary").unwrap();
        assert_eq!(reference.type_arg_count, Some(2), "{generic}");
    }
}

#[test]
fn extractor_comment_extras_ac_10_qualified_message_descriptor() {
    let source = "class C { Bus bus; void M() { bus.Publish(new Outer<Left,Right>.Message()); } }";
    assert_eq!(
        extract(source).publishes[0].message,
        "Outer<Left, Right>.Message"
    );
    invariant(source, "cs");
}

#[test]
fn extractor_comment_extras_ac_5_require_iife_patterns() {
    let source="const lib=require('./x'); (function(){class Inner{}; Inner;})(); const run=(function(){class Assigned{}; Assigned;})(); export const {a,...rest}=lib;";
    for suffix in ["ts", "tsx", "js", "jsx", "mts", "cts", "mjs", "cjs"] {
        let grammar = crate::parse::ts_grammar_for(&format!("x.{suffix}")).unwrap();
        let facts = extract_ts_file(source, grammar).unwrap();
        assert!(facts
            .fragment
            .imports
            .iter()
            .any(|i| i.require && i.spec == "./x"));
        assert!(!facts.fragment.defs.iter().any(|d| d.name == "lib"));
        for name in ["Inner", "Assigned", "a", "rest"] {
            assert!(
                facts.fragment.defs.iter().any(|d| d.name == name),
                "{suffix}: {name}"
            );
        }
        invariant(source, suffix);
    }
    invariant("class C{}; export = C;", "ts");
}

#[test]
fn extractor_comment_extras_ac_6_attributes_uses_macro_tokens() {
    for source in [
        "use crate::{a::target,b::*}; #[test] fn f(){wrap!(target());}",
        "use crate::{a::target,b::*}; #[cfg_attr(test,test)] fn f(){wrap!(target());}",
    ] {
        let facts = extract_rs_file(source);
        assert!(facts.fragment.tests.iter().any(|n| n == "f"));
        assert!(facts
            .fragment
            .sites
            .iter()
            .any(|s| s.path == "target" && s.mac));
        assert_eq!(facts.fragment.uses.len(), 2);
        invariant(source, "rs");
    }
    for source in [
        "//! Keep this purpose\nfn f(){}",
        "/* Keep this purpose */\nfn f(){}",
    ] {
        assert!(extract_rs_file(source)
            .purpose
            .unwrap()
            .starts_with("Keep this purpose"));
    }
}

#[test]
fn extractor_comment_extras_ac_10_truncation_and_protected_atoms() {
    for (bases, expected) in [
        ("Base< T >", "Base<T>"),
        ("Base(x+1)", "Base(x + 1)"),
        ("Base(\"a  b\")", "Base(\"a  b\")"),
    ] {
        let source = format!("class C : {bases} {{}}");
        assert_eq!(
            extract(&source).purpose,
            Some(format!("class C : {expected}"))
        );
        invariant(&source, "cs");
    }
    let source = format!("class C : Base<{}>, Other {{}}", "LongName".repeat(30));
    let purpose = extract(&source).purpose.unwrap();
    assert_eq!(purpose.encode_utf16().count(), 200);
    assert!(purpose.ends_with("..."));
    invariant(&source, "cs");
}
