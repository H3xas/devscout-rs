use std::fs;
use std::path::Path;

use crate::extract;

use super::call_shape_types::{FragDelegateSignature, FragLambdaShape};
use super::explicit_overloads::ExplicitMark;
use super::fragment_types::{
    FragArgType, FragDef, FragEnclosingCall, FragExtensionMethod, FragFact,
    FragHandlerRegistration, FragLambdaSlot, FragName, FragPublish, FragRef, FragRegistration,
    FragUsing, Fragment,
};
use super::ordered::OrderedMap;

/// Build a graph fragment from this crate's extractor output.
/// `Extraction.purpose` has no fragment
/// counterpart -- the fragment is graph-only.
#[allow(
    clippy::too_many_lines,
    reason = "one ordered field-by-field translation from Extraction into Fragment; splitting it would separate fields that must stay mapped consistently"
)]
pub fn fragment_from_extraction(e: &extract::Extraction) -> Fragment {
    Fragment {
        defs: e
            .defs
            .iter()
            .map(|d| FragDef {
                id: d.id.clone(),
                name: d.name.clone(),
                namespace: d.namespace.clone(),
                kind: d.kind.clone(),
                line: d.line,
                methods: d.methods.clone(),
                properties: d.properties.clone(),
                fields: d.fields.clone(),
                private_members: d.private_members.clone(),
                method_returns: {
                    let mut m = OrderedMap::new();
                    for (name, returns) in &d.method_returns {
                        m.insert(name.clone(), returns.clone());
                    }
                    m
                },
                extension_methods: d
                    .extension_methods
                    .iter()
                    .map(|e| FragExtensionMethod {
                        name: e.name.clone(),
                        this_type: e.this_type.clone(),
                        arity_min: e.arity_min,
                        arity_max: e.arity_max,
                        this_args: e.this_args.clone(),
                        type_param_count: Some(e.type_param_count),
                    })
                    .collect(),
                bases: d.bases.clone(),
                type_params: d.type_params.clone(),
                base_generic_args: {
                    let mut m = OrderedMap::new();
                    for (name, args) in &d.base_generic_args {
                        m.insert(name.clone(), args.clone());
                    }
                    m
                },
                test_methods: d.test_methods.clone(),
                property_types: {
                    let mut m = OrderedMap::new();
                    for (name, fact) in &d.property_types {
                        m.insert(
                            name.clone(),
                            FragFact {
                                type_name: fact.type_name.clone(),
                                args: fact.args.clone(),
                                qualified_type: fact.qualified_type.clone(),
                            },
                        );
                    }
                    m
                },
                field_types: {
                    let mut m = OrderedMap::new();
                    for (name, fact) in &d.field_types {
                        m.insert(
                            name.clone(),
                            FragFact {
                                type_name: fact.type_name.clone(),
                                args: fact.args.clone(),
                                qualified_type: fact.qualified_type.clone(),
                            },
                        );
                    }
                    m
                },
                method_return_args: {
                    let mut m = OrderedMap::new();
                    for (name, args) in &d.method_return_args {
                        m.insert(name.clone(), args.clone());
                    }
                    m
                },
                non_public_methods: d.non_public_methods.clone(),
                method_arities: {
                    let mut m = OrderedMap::new();
                    for (name, ranges) in &d.method_arities {
                        m.insert(name.clone(), ranges.clone());
                    }
                    m
                },
                method_type_arities: {
                    let mut m = OrderedMap::new();
                    for (name, counts) in &d.method_type_arities {
                        m.insert(name.clone(), counts.clone());
                    }
                    m
                },
                method_type_param_sites: {
                    let mut m = OrderedMap::new();
                    for (name, overloads) in &d.method_type_param_sites {
                        m.insert(name.clone(), overloads.clone());
                    }
                    m
                },
                method_params: {
                    let mut m = OrderedMap::new();
                    for (name, overloads) in &d.method_params {
                        m.insert(name.clone(), overloads.clone());
                    }
                    m
                },
                override_methods: d.override_methods.clone(),
                base_type_args: {
                    let mut m = OrderedMap::new();
                    for (name, args) in &d.base_type_args {
                        m.insert(name.clone(), args.clone());
                    }
                    m
                },
                property_message_args: d.property_message_args.clone(),
                array_message_bases: d.array_message_bases.clone(),
                delegate_signature: d
                    .delegate_signature
                    .as_ref()
                    .map(|s| FragDelegateSignature {
                        returns: s.returns.clone(),
                        type_params: s.type_params.clone(),
                    }),
                end_line: d.end_line,
                start_at: Some(d.extent.start),
                end_at: Some(d.extent.end),
                explicit_overloads: {
                    let mut m = OrderedMap::new();
                    for (name, positions) in &d.explicit_overloads {
                        m.insert(name.clone(), ExplicitMark::Positions(positions.clone()));
                    }
                    m
                },
                lookup: d.lookup.clone(),
            })
            .collect(),
        usings: e
            .usings
            .iter()
            .map(|u| match u {
                extract::UsingRecord::Alias {
                    alias,
                    target,
                    global,
                    namespace,
                } => FragUsing::Alias {
                    alias: alias.clone(),
                    target: target.clone(),
                    global: *global,
                    namespace: namespace.clone(),
                },
                extract::UsingRecord::Plain {
                    text,
                    global,
                    namespace,
                } => FragUsing::Plain {
                    text: text.clone(),
                    global: *global,
                    namespace: namespace.clone(),
                },
            })
            .collect(),
        refs: e
            .refs
            .iter()
            .map(|r| FragRef {
                kind: r.kind.clone(),
                name: r.name.clone(),
                qualified: r.qualified.clone(),
                member: r.member.clone(),
                line: r.line,
                namespace: r.namespace.clone(),
                type_arg_count: r.type_arg_count,
                generic: r.generic,
                receiver_type: r.receiver_type.clone(),
                receiver_type_qualified: r.receiver_type_qualified.clone(),
                arg_count: r.arg_count,
                receiver_args: r.receiver_args.clone(),
                outer_types: r.outer_types.clone(),
                args: r.args.clone(),
                receiver_property_owner: r.receiver_property_owner.clone(),
                receiver_call_owner: r.receiver_call_owner.clone(),
                receiver_call_member: r.receiver_call_member.clone(),
                receiver_base: r.receiver_base,
                receiver_awaited: r.receiver_awaited,
                receiver_local: r.receiver_local,
                receiver_lambda: r.receiver_lambda.as_ref().map(|s| FragLambdaSlot {
                    owner: s.owner.clone(),
                    member: s.member.clone(),
                    arg_count: s.arg_count,
                    arg_index: s.arg_index,
                    arity: s.arity,
                    index: s.index,
                }),
                receiver_nullable: r.receiver_nullable,
                lambda_arg_arity: r.lambda_arg_arity.clone(),
                method_type_arg_count: r.method_type_arg_count,
                lambda_arg_shape: r.lambda_arg_shape.as_ref().map(|shapes| {
                    shapes
                        .iter()
                        .map(|s| {
                            s.map(|s| FragLambdaShape {
                                value_only: s.value_only,
                                implicitly_typed: s.implicitly_typed,
                            })
                        })
                        .collect()
                }),
                type_parameter: r.type_parameter,
                unqualified_call: r.unqualified_call,
                unqualified_read: r.unqualified_read,
                read_as_qualifier: r.read_as_qualifier,
                arg_types: r.arg_types.as_ref().map(|types| {
                    types
                        .iter()
                        .map(|value| {
                            value.as_ref().map(|value| match value {
                                extract::ArgTypeRecord::Known(name) => {
                                    FragArgType::Known(name.clone())
                                }
                                extract::ArgTypeRecord::Member {
                                    owner,
                                    member,
                                    receiver_args,
                                    call,
                                } => FragArgType::Member {
                                    owner: owner.clone(),
                                    member: member.clone(),
                                    receiver_args: receiver_args.clone(),
                                    call: *call,
                                },
                            })
                        })
                        .collect()
                }),
                at: r.at,
            })
            .collect(),
        names: e
            .names
            .iter()
            .map(|n| FragName {
                name: n.name.clone(),
                kind: n.kind.clone(),
                line: n.line,
                owner: n.owner.clone(),
            })
            .collect(),
        registrations: e
            .registrations
            .iter()
            .map(|r| FragRegistration {
                service: r.service.clone(),
                implementation: r.implementation.clone(),
                namespace: r.namespace.clone(),
                line: r.line,
            })
            .collect(),
        publishes: e
            .publishes
            .iter()
            .map(|p| FragPublish {
                verb: p.verb.clone(),
                message: p.message.clone(),
                namespace: p.namespace.clone(),
                line: p.line,
                outer_types: p.outer_types.clone(),
                enclosing_method: p.enclosing_method.clone(),
                arg_count: p.arg_count,
                enclosing_call: p.enclosing_call.as_ref().map(|c| FragEnclosingCall {
                    verb: c.verb.clone(),
                    arg_position: c.arg_position,
                    arg_count: c.arg_count,
                }),
            })
            .collect(),
        handler_registrations: e
            .handler_registrations
            .iter()
            .map(|r| FragHandlerRegistration {
                handler: r.handler.clone(),
                namespace: r.namespace.clone(),
                line: r.line,
            })
            .collect(),
        transport: e.transport.clone(),
    }
}

/// Markup and resource files never reach the extractor: a
/// line scan reads them instead (see markup.rs). They still get a fragment even
/// when they declare nothing, because the fragments index is what tells `map`
/// whether the graph's input set changed, and a file missing from it reads as a
/// permanent mismatch. `usings` is always empty: XAML has no using-directive
/// equivalent, and the `xmlns:` prefix declarations that stand in for one are
/// already resolved into fully-qualified ref names by the scan.
pub fn markup_fragment(root: &Path, rel: &str) -> Option<Fragment> {
    // Lossy read: an invalid byte becomes U+FFFD rather than dropping the
    // file.
    let text = String::from_utf8_lossy(
        &crate::repo_path::source_path(root, rel)
            .and_then(fs::read)
            .ok()?,
    )
    .into_owned();
    Some(markup_fragment_text(rel, &text))
}

/// [`markup_fragment`] over text the caller already read, so a `map` that
/// hashes a file derives its markup fragment from the very bytes the digest
/// describes rather than reading the file again.
#[must_use]
pub fn markup_fragment_text(rel: &str, text: &str) -> Fragment {
    let facts = crate::markup::markup_facts(rel, text);
    Fragment {
        defs: facts
            .defs
            .into_iter()
            .map(|d| FragDef {
                id: d.id,
                name: d.name,
                namespace: d.namespace,
                kind: d.kind,
                line: d.line,
                methods: Vec::new(),
                properties: Vec::new(),
                fields: Vec::new(),
                private_members: Vec::new(),
                method_returns: OrderedMap::new(),
                extension_methods: Vec::new(),
                bases: Vec::new(),
                type_params: Vec::new(),
                base_generic_args: OrderedMap::new(),
                test_methods: Vec::new(),
                property_types: OrderedMap::new(),
                field_types: OrderedMap::new(),
                method_return_args: OrderedMap::new(),
                non_public_methods: Vec::new(),
                method_arities: OrderedMap::new(),
                method_type_arities: OrderedMap::new(),
                method_type_param_sites: OrderedMap::new(),
                method_params: OrderedMap::new(),
                override_methods: Vec::new(),
                base_type_args: OrderedMap::new(),
                property_message_args: Vec::new(),
                array_message_bases: Vec::new(),
                delegate_signature: None,
                end_line: d.line,
                start_at: None,
                end_at: None,
                explicit_overloads: OrderedMap::new(),
                lookup: Default::default(),
            })
            .collect(),
        usings: Vec::new(),
        refs: facts
            .refs
            .into_iter()
            .map(|r| FragRef {
                kind: r.kind,
                name: r.name,
                qualified: r.qualified,
                member: r.member,
                line: r.line,
                // A markup ref site has no enclosing namespace of its own, and
                // the empty string is what a C# ref at file scope carries too --
                // never `None`, which is the 'imports' spelling.
                namespace: Some(String::new()),
                type_arg_count: Some(0),
                generic: false,
                receiver_type: None,
                arg_count: None,
                receiver_args: None,
                outer_types: Vec::new(),
                args: None,
                receiver_property_owner: None,
                receiver_call_owner: None,
                receiver_call_member: None,
                receiver_base: false,
                receiver_awaited: false,
                receiver_local: false,
                receiver_lambda: None,
                receiver_nullable: false,
                lambda_arg_arity: None,
                method_type_arg_count: None,
                lambda_arg_shape: None,
                receiver_type_qualified: None,
                arg_types: None,
                type_parameter: None,
                unqualified_call: false,
                unqualified_read: false,
                read_as_qualifier: false,
                at: None,
            })
            .collect(),
        names: facts
            .names
            .into_iter()
            .map(|n| FragName {
                name: n.name,
                kind: n.kind,
                line: n.line,
                owner: n.owner,
            })
            .collect(),
        registrations: Vec::new(),
        publishes: Vec::new(),
        handler_registrations: Vec::new(),
        transport: Vec::new(),
    }
}
