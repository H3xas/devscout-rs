use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::argument_types::stamp_arg_types;
use super::lambda_shape::stamp_lambda_arg_shape;
use super::member_scope::{
    misparsed_generic_variable, misparsed_var_pattern_names, query_binding_names,
};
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
    if member == "nameof" || scope.binds_call_name(&member, callee.start_byte(), src) {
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

/// The names one declaration binds for the uses inside it, collected in one
/// pass on first use, each with the source range it can be read in. A range is
/// never too small; where C# draws it tighter, a use in the rest is withheld.
pub(super) struct BoundNames<'a> {
    root: Option<Node<'a>>,
    names: OnceCell<Names>,
}

type Span = (usize, usize);

const EVERYWHERE: Span = (0, usize::MAX);

#[derive(Default)]
struct Names {
    /// The declarators of the type's own field declarations.
    fields: HashSet<String>,
    others: HashMap<String, Vec<Span>>,
}

impl Names {
    fn bind(&mut self, name: &str, span: Span) {
        self.others
            .entry(plain_name(name).to_string())
            .or_default()
            .push(span);
    }

    fn binds_at(&self, name: &str, at: usize) -> bool {
        self.others
            .get(plain_name(name).as_ref())
            .is_some_and(|spans| spans.iter().any(|&(start, end)| start <= at && at < end))
    }
}

/// The one spelling of an identifier: `@name` and an escaped letter are `name`.
pub(crate) fn plain_name(name: &str) -> Cow<'_, str> {
    let name = name.trim_start_matches('@');
    if !name.contains('\\') {
        return Cow::Borrowed(name);
    }
    let mut plain = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(at) = rest.find('\\') {
        plain.push_str(&rest[..at]);
        let digits = if rest[at..].starts_with("\\U") { 8 } else { 4 };
        let letter = rest
            .get(at + 2..at + 2 + digits)
            .and_then(|code| char::from_u32(u32::from_str_radix(code, 16).ok()?));
        let Some(letter) = letter else {
            break;
        };
        plain.push(letter);
        rest = &rest[at + 2 + digits..];
    }
    plain.push_str(rest);
    Cow::Owned(plain)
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

    pub(super) fn is_field(&self, name: &str, src: &[u8]) -> bool {
        self.names(src).fields.contains(plain_name(name).as_ref())
    }

    pub(super) fn binds_at(&self, name: &str, at: usize, src: &[u8]) -> bool {
        self.names(src).binds_at(name, at)
    }

    /// Whether the name is bound anywhere in the declaration.
    pub(super) fn knows(&self, name: &str, src: &[u8]) -> bool {
        self.names(src)
            .others
            .contains_key(plain_name(name).as_ref())
    }

    fn names(&self, src: &[u8]) -> &Names {
        self.names.get_or_init(|| {
            self.root
                .map_or_else(Names::default, |root| bound_in(root, src))
        })
    }
}

// A construct whose end is the end of every name declared directly in it.
const NAME_SCOPES: [&str; 13] = [
    "anonymous_method_expression",
    "arrow_expression_clause",
    "block",
    "catch_clause",
    "field_declaration",
    "fixed_statement",
    "for_statement",
    "foreach_statement",
    "lambda_expression",
    "local_function_statement",
    "switch_body",
    "switch_expression_arm",
    "using_statement",
];

const FUNCTION_SCOPES: [&str; 3] = [
    "anonymous_method_expression",
    "lambda_expression",
    "local_function_statement",
];

// Every name a declaration under `root` binds. A type declaration's
// declarators are its fields and events, and whatever a lambda in one of their
// initializers declares. Its members and nested types stay out, because each
// of them opens a scope of its own.
fn bound_in(root: Node, src: &[u8]) -> Names {
    let of_type = type_kind_label(root.kind()).is_some();
    let mut names = Names::default();
    let mut open: Vec<(usize, Node)> = Vec::new();
    let mut depth = 0;
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        let kind = node.kind();
        while open.last().is_some_and(|&(at, _)| at >= depth) {
            open.pop();
        }
        let stays_out = of_type
            && node.is_named()
            && node.id() != root.id()
            && (MEMBER_SCOPE_NODES.contains(&kind) || type_kind_label(kind).is_some());
        if node.is_named() && !stays_out {
            if kind == "variable_declarator" && of_type && declares_field(node) {
                let fields = bound_names(node, src);
                names
                    .fields
                    .extend(fields.iter().map(|name| plain_name(name).to_string()));
            } else {
                bind_names(node, &open, src, &mut names);
            }
            if NAME_SCOPES.contains(&kind) || kind == "query_expression" {
                open.push((depth, node));
            }
        }
        if !stays_out && cursor.goto_first_child() {
            depth += 1;
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return names;
            }
            depth -= 1;
        }
    }
}

// Binds what `node` itself declares. `open` holds the constructs around it.
fn bind_names(node: Node, open: &[(usize, Node)], src: &[u8], names: &mut Names) {
    let innermost = |holds: &dyn Fn(&str) -> bool| {
        open.iter()
            .rev()
            .find(|(_, scope)| holds(scope.kind()))
            .map_or(EVERYWHERE, |(_, scope)| span(*scope))
    };
    let (found, range) = match node.kind() {
        "parameter" | "type_parameter" => (
            bound_names(node, src),
            innermost(&|kind| FUNCTION_SCOPES.contains(&kind)),
        ),
        "implicit_parameter" => (
            vec![text(node, src)],
            innermost(&|kind| FUNCTION_SCOPES.contains(&kind)),
        ),
        // The loop variable is not in scope in the collection it runs over.
        "foreach_statement" => {
            let Some(left) = node.child_by_field_name("left") else {
                return;
            };
            let name = misparsed_generic_variable(left, src).unwrap_or_else(|| text(left, src));
            let body = node.child_by_field_name("body").unwrap_or(node);
            (vec![name], span(body))
        }
        // A range variable starts after the clause that names it.
        "from_clause" | "let_clause" => {
            let (_, end) = innermost(&|kind| kind == "query_expression");
            (query_binding_names(node, src), (node.end_byte(), end))
        }
        "join_clause" | "join_into_clause" => (
            query_binding_names(node, src),
            innermost(&|kind| kind == "query_expression"),
        ),
        "query_expression" => (query_binding_names(node, src), span(node)),
        "local_function_statement"
        | "variable_declarator"
        | "event_declaration"
        | "catch_declaration"
        | "declaration_expression"
        | "declaration_pattern"
        | "list_pattern"
        | "parenthesized_variable_designation"
        | "recursive_pattern"
        | "tuple_pattern"
        | "var_pattern" => (
            bound_names(node, src),
            innermost(&|kind| NAME_SCOPES.contains(&kind)),
        ),
        "invocation_expression" => (
            misparsed_var_pattern_names(node, src),
            innermost(&|kind| NAME_SCOPES.contains(&kind)),
        ),
        _ => return,
    };
    for name in found {
        names.bind(&name, range);
    }
}

fn span(node: Node) -> Span {
    (node.start_byte(), node.end_byte())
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
