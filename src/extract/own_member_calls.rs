use std::cell::OnceCell;
use std::collections::HashSet;

use tree_sitter::Node;

use super::argument_types::stamp_arg_types;
use super::lambda_shape::stamp_lambda_arg_shape;
use super::member_scope::query_binding_names;
use super::point::Point;
use super::qualifiers::{member_name_text, Scope, MEMBER_SCOPE_NODES};
use super::refs::{invocation_lambda_arg_arity, push_member_ref};
use super::text::{text, type_kind_label};
use super::type_arity_facts::stamp_written_type_args;
use super::types::Extraction;

// Records `M(…)` or `M<T>(…)` as a member reference on the enclosing type.
//
// The reference carries the receiver fact a `this.` qualifier gets, plus the
// flag that tells the resolver the receiver was not written: only then may
// the lookup leave the type for the types around it. A name the file binds to
// something other than a method of a type records nothing, because C# finds
// the nearer binding first. `nameof(…)` is an operator, not a call.
pub(super) fn record_own_member_call(
    callee: Node,
    arg_count: usize,
    ns: &str,
    type_stack: &[String],
    src: &[u8],
    scope: &Scope,
    out: &mut Extraction,
) {
    let Some(owner) = type_stack.last() else {
        return;
    };
    let Some(member) = member_name_text(Some(callee), src).filter(|m| !m.is_empty()) else {
        return;
    };
    if member == "nameof" || scope.binds_call_name(&member, src) {
        return;
    }
    push_member_ref(
        &mut out.refs,
        owner,
        member,
        Point::start_of(callee),
        ns.to_string(),
        false,
        Some(scope.enclosing_type_fact(owner)),
        Some(arg_count),
        type_stack,
        None,
        false,
        false,
        invocation_lambda_arg_arity(callee, src),
        None,
    );
    if let Some(last) = out.refs.last_mut() {
        last.unqualified_call = true;
    }
    stamp_written_type_args(&mut out.refs, Some(callee));
    stamp_lambda_arg_shape(&mut out.refs, callee);
    stamp_arg_types(&mut out.refs, callee, src, scope, type_stack);
}

/// The names one declaration binds for the calls inside it, collected in one
/// pass on first use. The set is flat: a name bound anywhere in the
/// declaration withholds every call of that name in it.
pub(super) struct BoundNames<'a> {
    root: Option<Node<'a>>,
    names: OnceCell<Names>,
}

#[derive(Default)]
struct Names {
    /// The declarators of the type's own field declarations.
    fields: HashSet<String>,
    others: HashSet<String>,
}

impl<'a> BoundNames<'a> {
    pub(super) fn of(root: Option<Node<'a>>) -> Self {
        BoundNames {
            root,
            names: OnceCell::new(),
        }
    }

    /// The nodes from the declaration down to the parent of `node`, outermost
    /// first; empty when the declaration does not hold it. One descent, where
    /// each `Node::parent` call starts again at the root of the file.
    pub(super) fn path_to(&self, node: Node<'a>) -> Vec<Node<'a>> {
        let next = |at: &Node<'a>| {
            at.child_with_descendant(node)
                .filter(|n| n.id() != node.id())
        };
        std::iter::successors(self.root, next).collect()
    }

    pub(super) fn contains(&self, name: &str, src: &[u8]) -> bool {
        let names = self.names(src);
        names.fields.contains(name) || names.others.contains(name)
    }

    pub(super) fn binds_beside_fields(&self, name: &str, src: &[u8]) -> bool {
        self.names(src).others.contains(name)
    }

    fn names(&self, src: &[u8]) -> &Names {
        self.names.get_or_init(|| {
            self.root
                .map_or_else(Names::default, |root| bound_in(root, src))
        })
    }
}

// Every name a declaration under `root` binds. A type declaration's
// declarators are its fields and events, and whatever a lambda in one of their
// initializers declares. Its members and nested types stay out, because each
// of them opens a scope of its own.
fn bound_in(root: Node, src: &[u8]) -> Names {
    let of_type = type_kind_label(root.kind()).is_some();
    let mut names = Names::default();
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        let kind = node.kind();
        let named = node.is_named();
        let stays_out = of_type
            && named
            && node.id() != root.id()
            && (MEMBER_SCOPE_NODES.contains(&kind) || type_kind_label(kind).is_some());
        match kind {
            _ if stays_out || !named => {}
            "implicit_parameter" => {
                names.others.insert(text(node, src));
            }
            "variable_declarator" if of_type && declares_field(node) => {
                names.fields.extend(bound_names(node, src));
            }
            "foreach_statement" => {
                if let Some(left) = node.child_by_field_name("left") {
                    names.others.insert(text(left, src));
                }
            }
            "parameter"
            | "local_function_statement"
            | "variable_declarator"
            | "event_declaration"
            | "catch_declaration"
            | "declaration_expression"
            | "declaration_pattern"
            | "list_pattern"
            | "parenthesized_variable_designation"
            | "recursive_pattern"
            | "tuple_pattern"
            | "var_pattern" => names.others.extend(bound_names(node, src)),
            _ => names.others.extend(query_binding_names(node, src)),
        }
        if stays_out || !cursor.goto_first_child() {
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return names;
                }
            }
        }
    }
}

fn bound_names(declaration: Node, src: &[u8]) -> Vec<String> {
    let mut cursor = declaration.walk();
    let names = declaration
        .children_by_field_name("name", &mut cursor)
        .filter(Node::is_named)
        .map(|name| text(name, src))
        .collect();
    names
}

fn declares_field(declarator: Node) -> bool {
    declarator
        .parent()
        .and_then(|declaration| declaration.parent())
        .is_some_and(|owner| owner.kind() == "field_declaration")
}
