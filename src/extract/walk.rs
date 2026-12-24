use std::collections::HashSet;

use tree_sitter::Node;

use super::argument_types::stamp_arg_types;
use super::bus::{array_message_bases, nested_base_type_args, publish_fact};
use super::bus_vocab::{handler_registration_fact, property_message_args};
use super::depth::{self, TooDeep};
use super::lambda_shape::stamp_lambda_arg_shape;
use super::point::Point;
use super::qualifiers::{
    member_name_text, resolve_call_chain_tail, resolve_member_qualifier, Scope, MEMBER_SCOPE_NODES,
};
use super::receivers::type_fact;
use super::refs::{
    invocation_arg_count, invocation_lambda_arg_arity, push_ctor_param_ref, push_member_ref,
    record_base_list, record_single_type, registration_fact, type_parameter_names,
};
use super::text::{
    declared_name, format_segments, namespace_level_types, new_parser, path_text,
    semantic_named_children as named_children, type_kind_label, type_segment_parts, SegmentParts,
};
use super::type_arity_facts::stamp_written_type_args;
use super::type_defs::{record_enum_members, record_type_def, record_using};
use super::types::{Extraction, Fact};

// walk_list mutates its local `ns` mid-iteration for a FILE-SCOPED
// namespace (`namespace X;`): tree-sitter parses its declared name as the
// node's only child, and every member that follows is a SIBLING of that
// node under the same parent, not a descendant of it. So the namespace
// switch happens while iterating a sibling list, updating ns for the
// remaining siblings in that same list -- a per-node match arm can't
// express that, hence walk_list and walk staying separate functions.
fn walk_list<'a>(
    nodes: Vec<Node<'a>>,
    mut ns: String,
    type_stack: &[String],
    src: &[u8],
    out: &mut Extraction,
    scope: &Scope<'a>,
    root: Node<'a>,
) {
    for node in nodes {
        if node.kind() == "file_scoped_namespace_declaration" {
            let name = node
                .child_by_field_name("name")
                .map(|n| path_text(n, src))
                .unwrap_or_default();
            ns = if ns.is_empty() {
                name
            } else {
                format!("{ns}.{name}")
            };
            continue;
        }
        walk(node, &ns, type_stack, src, out, scope, root);
    }
}

// A member access reads its receiver, never the null-forgiving operator on
// it: `R!.M()` binds exactly as `R.M()` does, because `!` changes only the
// nullable state. Only the `!` operator is removed; `R++` and `R--` keep
// their postfix node, which no receiver arm reads anyway.
fn strip_null_forgiving(receiver: Node) -> Node {
    if receiver.kind() != "postfix_unary_expression" {
        return receiver;
    }
    let has_bang = {
        let found = super::text::semantic_children(receiver, super::text::ChildMode::All)
            .into_iter()
            .any(|c| !c.is_named() && c.kind() == "!");
        found
    };
    if !has_bang {
        return receiver;
    }
    named_children(receiver)
        .into_iter()
        .next()
        .unwrap_or(receiver)
}

// One publish-site check shared by the three callee arms, so the invocation
// gate and the push live in one place rather than once per callee shape.
fn record_publish<'a>(
    function: Node<'a>,
    ns: &str,
    type_stack: &[String],
    src: &[u8],
    scope: &Scope<'a>,
    out: &mut Extraction,
) {
    if invocation_arg_count(function).is_none() {
        return;
    }
    if let Some(publish) = publish_fact(function, ns, type_stack, src, scope) {
        out.publishes.push(publish);
    }
}

// type_stack (see type_id) also doubles as the "am I inside a type" signal
// for nothing else -- ref extraction runs at every depth regardless of
// nesting.
#[allow(
    clippy::too_many_lines,
    reason = "one recursive descent over every node kind the extractor cares about, sharing the same ns/type_stack/scope state at each depth"
)]
fn walk<'a>(
    node: Node<'a>,
    ns: &str,
    type_stack: &[String],
    src: &[u8],
    out: &mut Extraction,
    scope: &Scope<'a>,
    root: Node<'a>,
) {
    // Entering a member declaration installs a fresh (lazily built)
    // local/param table over the enclosing type's field table, for this
    // subtree only.
    let member_scope;
    let scope: &Scope<'a> = if MEMBER_SCOPE_NODES.contains(&node.kind()) {
        member_scope = scope.for_member(node);
        &member_scope
    } else {
        scope
    };
    match node.kind() {
        "namespace_declaration" => {
            let name = node
                .child_by_field_name("name")
                .map(|n| path_text(n, src))
                .unwrap_or_default();
            let new_ns = if ns.is_empty() {
                name
            } else {
                format!("{ns}.{name}")
            };
            walk_list(
                named_children(node),
                new_ns,
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        "using_directive" => {
            record_using(node, ns, src, &mut out.usings, &mut out.refs);
        }
        "class_declaration"
        | "interface_declaration"
        | "struct_declaration"
        | "record_declaration" => {
            let kind = type_kind_label(node.kind()).expect("matched TYPE_KINDS arm");
            // Computed before record_type_def (Scope::for_type
            // below recomputes its own copy for the type-facts table; cheap
            // and kept separate rather than threading one instance through
            // both call sites).
            let type_params = type_parameter_names(node, src);
            record_type_def(
                node,
                ns,
                kind,
                type_stack,
                src,
                &mut out.defs,
                &mut out.names,
                &type_params,
            );
            record_base_list(node, ns, type_stack, src, &mut out.refs, root);
            // The nested sibling of `base_generic_args` (see bus.rs), set on
            // the def `record_type_def` just pushed: a base's inner
            // type-argument descriptor needs the same base_list walk
            // `record_base_list` already ran, so it is computed once here
            // rather than re-derived from the pushed def's own flattened
            // fields.
            if let Some(last) = out.defs.last_mut() {
                last.base_type_args = nested_base_type_args(node, src, &type_params);
                last.property_message_args = property_message_args(node, src, &type_params);
                last.array_message_bases = array_message_bases(node, src, &type_params);
            }
            let name = declared_name(node, src);
            let new_stack: Vec<String> = if name.is_empty() {
                type_stack.to_vec()
            } else {
                let mut s = type_stack.to_vec();
                s.push(name);
                s
            };
            // A type declaration opens a new field/primary-ctor table and
            // closes any enclosing member scope (`node: None` -- a type body
            // is not a member body).
            let type_scope = Scope::for_type(node, src);
            walk_list(
                named_children(node),
                ns.to_string(),
                &new_stack,
                src,
                out,
                &type_scope,
                root,
            );
        }
        "enum_declaration" => {
            record_type_def(
                node,
                ns,
                "enum",
                type_stack,
                src,
                &mut out.defs,
                &mut out.names,
                &HashSet::new(),
            );
            record_enum_members(node, ns, type_stack, src, &mut out.defs);
            // No recursion into the enum body: enum member initializer
            // expressions are not walked.
        }
        "delegate_declaration" => {
            record_type_def(
                node,
                ns,
                "delegate",
                type_stack,
                src,
                &mut out.defs,
                &mut out.names,
                &HashSet::new(),
            );
            record_single_type(
                node.child_by_field_name("type"),
                "uses-type",
                ns,
                type_stack,
                src,
                &mut out.refs,
                root,
            );
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        "field_declaration" => {
            let vd = named_children(node)
                .into_iter()
                .find(|c| c.kind() == "variable_declaration");
            record_single_type(
                vd.and_then(|v| v.child_by_field_name("type")),
                "uses-type",
                ns,
                type_stack,
                src,
                &mut out.refs,
                root,
            );
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        "property_declaration" => {
            record_single_type(
                node.child_by_field_name("type"),
                "uses-type",
                ns,
                type_stack,
                src,
                &mut out.refs,
                root,
            );
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        "parameter" => {
            record_single_type(
                node.child_by_field_name("type"),
                "uses-type",
                ns,
                type_stack,
                src,
                &mut out.refs,
                root,
            );
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        // One 'ctor-param' fact per constructor parameter,
        // ALONGSIDE (never instead of) the plain 'uses-type' ref the
        // "parameter" arm above still emits as walk_list recurses into this
        // node's own parameter_list below. Uses the same type_fact helper
        // stage-2 field/local receiver facts use, so a parameter's generic
        // arguments survive as descriptors instead of being stripped to a
        // bare name the way the general 'uses-type' ladder strips them.
        // scope.type_params is already the enclosing TYPE's own parameters
        // here (MEMBER_SCOPE_NODES swapped in a member scope above with the
        // SAME type_params -- a C# constructor cannot declare type
        // parameters of its own).
        "constructor_declaration" => {
            if let Some(params) = node.child_by_field_name("parameters") {
                for p in named_children(params) {
                    if p.kind() != "parameter" {
                        continue;
                    }
                    let type_node = p.child_by_field_name("type");
                    // Argument typing retains predefined facts in scope, but
                    // constructor DI has never emitted them as service refs.
                    if super::refs::base_type_identifier(type_node, src, false).is_none() {
                        continue;
                    }
                    if let Some(fact) = type_fact(type_node, src, &scope.type_params) {
                        push_ctor_param_ref(
                            &mut out.refs,
                            fact.type_name,
                            type_node.map(Point::start_of),
                            ns.to_string(),
                            fact.args,
                            type_stack,
                        );
                    }
                }
            }
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        // `Method(out SomeEnum x)` / `obj is SomeEnum x` inline-declaration
        // sites -- a `type` + `name` pair, same shape as `parameter`, just in
        // expression position instead of a parameter list. Same
        // record_single_type pipeline, so it goes through the normal ladder
        // including ambiguous marking, exactly like an ordinary type usage.
        "declaration_expression" => {
            record_single_type(
                node.child_by_field_name("type"),
                "uses-type",
                ns,
                type_stack,
                src,
                &mut out.refs,
                root,
            );
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        "method_declaration" => {
            record_single_type(
                node.child_by_field_name("returns"),
                "uses-type",
                ns,
                type_stack,
                src,
                &mut out.refs,
                root,
            );
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        "object_creation_expression" => {
            record_single_type(
                node.child_by_field_name("type"),
                "uses-type",
                ns,
                type_stack,
                src,
                &mut out.refs,
                root,
            );
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        "typeof_expression" => {
            record_single_type(
                node.child_by_field_name("type"),
                "uses-type",
                ns,
                type_stack,
                src,
                &mut out.refs,
                root,
            );
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        // Covers every position a member access can appear in -- cast-to-int
        // values over a work-type enum, argument lists, switch/pattern arms,
        // initializers -- because none of those container node types are
        // special-cased above, so they all reach here via the default walk.
        "member_access_expression" => {
            // A registration fact needs only that this access is
            // actually invoked -- the shape rule itself (name pattern, exactly
            // two type arguments) lives in `registration_fact`. Independent of
            // the uses-member candidate built below: the same call keeps
            // recording its ordinary uses-member/uses-type refs unchanged.
            if invocation_arg_count(node).is_some() {
                if let Some(reg) = registration_fact(node, ns, src) {
                    out.registrations.push(reg);
                }
                if let Some(publish) = publish_fact(node, ns, type_stack, src, scope) {
                    out.publishes.push(publish);
                }
                if let Some(handler) = handler_registration_fact(node, ns, src, scope) {
                    out.handler_registrations.push(handler);
                }
            }
            let expr_field = node
                .child_by_field_name("expression")
                .map(strip_null_forgiving);
            // The member itself can be a generic_name too ("Foo.Bar<T>(...)"):
            // normalize to the bare method name so the resolver's method-list
            // membership check sees the name the def actually recorded.
            let member = member_name_text(node.child_by_field_name("name"), src);
            let qualifier = resolve_member_qualifier(expr_field, src, type_stack, scope);
            if let (Some(q), Some(m)) = (&qualifier, &member) {
                if !m.is_empty() {
                    push_member_ref(
                        &mut out.refs,
                        &q.text,
                        m.clone(),
                        Point::start_of(node),
                        ns.to_string(),
                        q.generic,
                        q.receiver.clone(),
                        // Asked of THIS node, so a chain window answers for its
                        // own call and never for the one wrapping it.
                        invocation_arg_count(node),
                        type_stack,
                        q.property_owner.clone(),
                        q.receiver_base,
                        q.receiver_local,
                        invocation_lambda_arg_arity(node, src),
                        q.arity,
                    );
                    stamp_written_type_args(&mut out.refs, node.child_by_field_name("name"));
                    stamp_lambda_arg_shape(&mut out.refs, node);
                    stamp_arg_types(&mut out.refs, node, src, scope, type_stack);
                }
            } else if let (Some(qn), Some(m)) = (expr_field, &member) {
                // Unit C, chain tail: `resolve_member_qualifier` structurally
                // NEVER succeeds here (`member_qualifier_info` has no arm
                // for `invocation_expression`), so this is a true fallback,
                // never a double emission for the same window.
                if !m.is_empty() {
                    if let Some((owner, inner_member, head_is_base)) =
                        resolve_call_chain_tail(qn, src, type_stack, scope)
                    {
                        push_member_ref(
                            &mut out.refs,
                            // The closing ')' keeps the canonical invocation
                            // and its last-dot suffix from binding as a type;
                            // the structural call fact supplies the return hop.
                            &super::semantic_text::canonical_call_surrogate(qn, src),
                            m.clone(),
                            Point::start_of(node),
                            ns.to_string(),
                            false,
                            Some(Fact {
                                type_name: owner,
                                qualified_type: None,
                                descriptor: None,
                                receiver_admissible: true,
                                args: None,
                                call: Some(inner_member),
                                awaited: false,
                                is_array: false,
                                nullable: false,
                                lambda: None,
                            }),
                            invocation_arg_count(node),
                            type_stack,
                            None,
                            // `base.Make().Validate()`: the hop must read
                            // Make's return type off the BASE that declares
                            // it, never off an enclosing type that hides
                            // Make with its own.
                            head_is_base,
                            false,
                            invocation_lambda_arg_arity(node, src),
                            // The qualifier's OWN source text is an
                            // invocation's own source, never a type name a
                            // type-argument list could sit on.
                            None,
                        );
                        stamp_written_type_args(&mut out.refs, node.child_by_field_name("name"));
                        stamp_lambda_arg_shape(&mut out.refs, node);
                        stamp_arg_types(&mut out.refs, node, src, scope, type_stack);
                    }
                }
            }
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        // A callee written without a receiver: `M(…)` or `M<T>(…)`. It names
        // its own method, so the publish rule reads the same name node a
        // member access's `name` field supplies. Only an invocation's own
        // `function` qualifies, which is what keeps an ordinary identifier
        // used as a value or a type argument out of this arm's publish path.
        "identifier" | "generic_name" => {
            record_publish(node, ns, type_stack, src, scope, out);
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        // `a?.B` / `a?.B(...)` -- a conditional-access window emits the
        // SAME uses-member ref an unconditional `a.B` would, through the
        // identical qualifier resolution (`resolve_member_qualifier`); only
        // the line (this node's own start row) and the arg-count/binding
        // shapes differ structurally. `member_binding_expression` is a
        // CHILD of this node, not a field (confirmed against the shipped
        // grammar's node-types), so it is found by kind rather than
        // `child_by_field_name`. `element_binding_expression` (`a?[i]`) is
        // the conditional_access_expression's other possible child and is
        // not a member access at all -- no ref for it here.
        "conditional_access_expression" => {
            let condition = node.child_by_field_name("condition");
            let binding = named_children(node)
                .into_iter()
                .find(|c| c.kind() == "member_binding_expression");
            if let Some(binding) = binding {
                // `a?.M(…)` is a publish site on the same terms as `a.M(…)`:
                // the invoked name is the binding's own `name` field, and an
                // element binding (`a?[i]`) never reaches this arm.
                record_publish(node, ns, type_stack, src, scope, out);
                let member = member_name_text(binding.child_by_field_name("name"), src);
                let qualifier = resolve_member_qualifier(condition, src, type_stack, scope);
                if let (Some(q), Some(m)) = (&qualifier, &member) {
                    if !m.is_empty() {
                        push_member_ref(
                            &mut out.refs,
                            &q.text,
                            m.clone(),
                            Point::start_of(node),
                            ns.to_string(),
                            q.generic,
                            q.receiver.clone(),
                            // Asked of the conditional_access_expression
                            // itself -- that is the node an enclosing
                            // `invocation_expression`'s `function` field
                            // names when the binding is invoked
                            // (`a?.B()`), never the inner binding.
                            invocation_arg_count(node),
                            type_stack,
                            q.property_owner.clone(),
                            q.receiver_base,
                            q.receiver_local,
                            invocation_lambda_arg_arity(node, src),
                            q.arity,
                        );
                        stamp_written_type_args(&mut out.refs, binding.child_by_field_name("name"));
                        stamp_lambda_arg_shape(&mut out.refs, node);
                        stamp_arg_types(&mut out.refs, node, src, scope, type_stack);
                    }
                }
            }
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        "type_argument_list" => {
            for arg in named_children(node) {
                record_single_type(
                    Some(arg),
                    "uses-type",
                    ns,
                    type_stack,
                    src,
                    &mut out.refs,
                    root,
                );
            }
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
        _ => {
            walk_list(
                named_children(node),
                ns.to_string(),
                type_stack,
                src,
                out,
                scope,
                root,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Entry points.
// ---------------------------------------------------------------------------

/// Extract both outputs from one parse of C# `source`: the file's purpose
/// signature and its graph fragment (defs, usings, refs, names).
///
/// The source is first stripped of inactive conditional-compilation arms,
/// so only the arm that would actually compile is indexed.
///
/// # Panics
///
/// When the syntax tree is deeper than the passes accept. `map` skips such a
/// file instead.
pub fn extract(source: &str) -> Extraction {
    try_extract(source).unwrap_or_else(|too_deep| panic!("C# source is {too_deep}"))
}

/// [`extract`], or a refusal before the first recursive pass.
pub(crate) fn try_extract(source: &str) -> Result<Extraction, TooDeep> {
    let mut parser = new_parser();
    // At most one arm of every `#if` group reaches the parser (see `preproc`).
    let source = crate::preproc::try_strip(source, &[])?;
    let source = source.as_ref();
    let units = crate::parse::utf16_units(source);
    let utf16 = crate::parse::utf16_bytes(&units);
    let tree = parser
        .parse_utf16_le(&units, None)
        .expect("parse returned no tree");
    let root = tree.root_node();
    depth::check(root)?;
    let src = &utf16[..];

    let purpose_parts: Vec<SegmentParts> = namespace_level_types(root)
        .into_iter()
        .filter_map(|n| type_segment_parts(n, src))
        .collect();

    let mut out = Extraction {
        purpose: None,
        defs: Vec::new(),
        usings: Vec::new(),
        refs: Vec::new(),
        names: Vec::new(),
        registrations: Vec::new(),
        publishes: Vec::new(),
        handler_registrations: Vec::new(),
        transport: Vec::new(),
    };
    walk_list(
        named_children(root),
        String::new(),
        &[],
        src,
        &mut out,
        &Scope::root(),
        root,
    );

    out.purpose = format_segments(purpose_parts);
    out.transport = crate::transport::sites(source, root, src);

    Ok(out)
}
