use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::argument_types::stamp_arg_types;
use super::lambda_shape::stamp_lambda_arg_shape;
use super::lookup_facts::declared_names;
use super::member_scope::{argument_identifiers, misparsed_generic_variable, query_binding_names};
use super::own_member_reads::in_member_code;
use super::point::Point;
use super::qualifiers::{member_name_text, Scope, MEMBER_SCOPE_NODES};
use super::refs::{invocation_lambda_arg_arity, push_member_ref};
use super::text::{semantic_named_children as named_children, text, type_kind_label};
use super::type_arity_facts::stamp_written_type_args;
use super::types::Extraction;

// Records `M(…)` or `M<T>(…)` as a member reference on the enclosing type.
//
// The reference carries the receiver fact a `this.` qualifier gets, plus the
// flag that tells the resolver the receiver was not written: only then may
// the lookup leave the type for the types around it. A name the file binds to
// something other than a method of a type records nothing, because C# finds
// the nearer binding first. `nameof(…)` is an operator, not a call.
pub(super) fn record_own_member_call<'a>(
    callee: Node<'a>,
    arg_count: usize,
    ns: &str,
    type_stack: &[String],
    src: &[u8],
    scope: &Scope<'a>,
    out: &mut Extraction,
) {
    let Some(owner) = type_stack.last() else {
        return;
    };
    let Some(member) = member_name_text(Some(callee), src).filter(|m| !m.is_empty()) else {
        return;
    };
    if member == "nameof"
        || scope.binds_call_name(&member, callee.start_byte(), src)
        || scope.is_misread(callee, &member, src)
        || (["value", "field"].contains(&member.as_str())
            && !in_member_code(&scope.path_in_type(callee), &member, src))
    {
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
    tear: OnceCell<Tear>,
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
            tear: OnceCell::new(),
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

    /// Whether the parser failed so that the names bound at `node` are not
    /// known. `member` is the member of the type that holds it, if it has a
    /// scope of its own.
    pub(super) fn is_misread(
        &self,
        node: Node<'a>,
        name: &str,
        member: Option<Node>,
        src: &[u8],
    ) -> bool {
        let at = node.start_byte();
        let Some(root) = self.root.filter(|root| root.byte_range().contains(&at)) else {
            return true;
        };
        if !root.has_error() {
            return false;
        }
        let tear = self.tear.get_or_init(|| Tear::of(root, src));
        at >= tear.from
            || tear.moved.contains(plain_name(name).as_ref())
            || member.map_or_else(
                || self.path_to(node).get(2).is_none_or(Node::has_error),
                |member| member.has_error(),
            )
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

/// Where a type declaration loses the end of a member, if it does.
struct Tear {
    /// See `torn_from`.
    from: usize,
    /// The names that only the members after that one declare. Each may be a local,
    /// or a member of another type.
    moved: HashSet<String>,
}

impl Tear {
    fn of(root: Node, src: &[u8]) -> Self {
        let from = torn_from(root, src);
        let members = root.child_by_field_name("body").map(named_children);
        let (behind, before): (Vec<_>, Vec<_>) = members
            .into_iter()
            .flatten()
            .partition(|member| member.start_byte() > from);
        let names = |members: Vec<Node>| -> HashSet<String> {
            let names = members.into_iter().flat_map(|m| declared_names(m, src));
            names.map(|name| plain_name(&name).into_owned()).collect()
        };
        let moved = &names(behind) - &names(before);
        Tear { from, moved }
    }
}

/// Whether a type around `node` lost its end or a member's end before `node`,
/// so that `node` may stand in another type than the syntax tree says.
pub(super) fn is_behind_a_tear(node: Node, src: &[u8]) -> bool {
    std::iter::successors(node.parent(), Node::parent)
        .filter(|around| type_kind_label(around.kind()).is_some())
        .any(|outer| outer.has_error() && torn_from(outer, src) <= node.start_byte())
}

// Where the first member starts whose end the parser missed. The grammar has no
// `a?.B = c` and no `extension` block. It can end the member or the head of the
// type there and read the rest as members of the type. A nested type then ends
// too early, and its last members stand in the type around it.
fn torn_from(root: Node, src: &[u8]) -> usize {
    let is_torn = |part: &Node| {
        part.has_error()
            && match part.kind() {
                "ERROR" | "field_declaration" => true,
                "constructor_declaration" if bound_names(*part, src) == ["extension"] => true,
                "declaration_list" => false,
                _ => has_open_brace(*part),
            }
    };
    let first_in = |parent: Node| {
        let mut cursor = parent.walk();
        let found = parent.children(&mut cursor).find(is_torn);
        found.map(|part| part.start_byte())
    };
    first_in(root)
        .or_else(|| root.child_by_field_name("body").and_then(first_in))
        .unwrap_or(usize::MAX)
}

// Whether `node` has another number of `{` than of `}`, so that a brace of it
// closed something else.
fn has_open_brace(node: Node) -> bool {
    let mut open = 0_i32;
    let mut cursor = node.walk();
    loop {
        match cursor.node().kind() {
            "{" if !cursor.node().is_missing() => open += 1,
            "}" if !cursor.node().is_missing() => open -= 1,
            _ => {}
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return open != 0;
            }
        }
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
        // A `params` parameter has no node: its name is a field of the list.
        "parameter_list" | "bracketed_parameter_list" => (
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
            let found = loop_names(left, src);
            for name in &found {
                names.bind(name, span(left));
            }
            (
                found,
                span(node.child_by_field_name("body").unwrap_or(node)),
            )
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
        // `is A.B<T> x` read as comparisons. The variable of a `foreach` has its
        // own range above.
        "binary_expression" if !is_loop_variable(node, open) => (
            misparsed_pattern_variable(node, src).into_iter().collect(),
            innermost(&|kind| NAME_SCOPES.contains(&kind)),
        ),
        "invocation_expression" => (
            deconstructed_names(node, src),
            innermost(&|kind| NAME_SCOPES.contains(&kind)),
        ),
        _ => return,
    };
    for name in found {
        names.bind(&name, range);
    }
}

// The names a `foreach` header binds. The grammar reads a generic type there as
// comparisons, and nested type arguments in more ways than one, so the names of
// a header that is not `Box<Item> x` are all taken as bound.
fn loop_names(left: Node, src: &[u8]) -> Vec<String> {
    let header = match left.kind() {
        "ref_expression" => left.named_child(0).unwrap_or(left),
        _ => left,
    };
    if header.kind() != "binary_expression" {
        return vec![text(left, src)];
    }
    if let Some(name) = misparsed_generic_variable(header, src) {
        return vec![name];
    }
    let mut names = Vec::new();
    let mut rest = vec![header];
    while let Some(node) = rest.pop() {
        if node.kind() == "identifier" {
            names.push(text(node, src));
        }
        rest.extend(named_children(node));
    }
    names
}

// The grammar reads `A.B<T> x` in a pattern as `(A.B < T) > x`, and the end of
// `A<B<(int, int)>> x` as `(int, int) >> x`.
fn misparsed_pattern_variable(node: Node, src: &[u8]) -> Option<String> {
    let name = node
        .child_by_field_name("right")
        .filter(|right| right.kind() == "identifier")?;
    let closes_a_tuple = node.child_by_field_name("left")?.kind() == "tuple_expression"
        && node
            .child_by_field_name("operator")
            .is_some_and(|op| op.kind().starts_with('>'));
    if closes_a_tuple {
        return Some(text(name, src));
    }
    misparsed_generic_variable(node, src)
}

// The names of `var (x, y)` inside a pattern or a tuple, which the grammar
// reads as a call of whatever stands in front of the parenthesis.
fn deconstructed_names(call: Node, src: &[u8]) -> Vec<String> {
    let after_var = call
        .child_by_field_name("function")
        .is_some_and(|f| text(f, src).split_whitespace().last() == Some("var"));
    match call.child_by_field_name("arguments") {
        Some(arguments) if after_var => argument_identifiers(arguments, src),
        _ => Vec::new(),
    }
}

fn is_loop_variable(node: Node, open: &[(usize, Node)]) -> bool {
    open.last().is_some_and(|(_, scope)| {
        scope.kind() == "foreach_statement"
            && scope.child_by_field_name("left").map(|left| left.id()) == Some(node.id())
    })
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
