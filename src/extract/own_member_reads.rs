use std::cell::OnceCell;

use tree_sitter::Node;

use super::own_member_calls::plain_name;
use super::point::Point;
use super::qualifiers::Scope;
use super::refs::push_member_ref;
use super::text::{semantic_named_children as named_children, text, type_kind_label};
use super::types::{Extraction, UsingRecord};

// Where a name that is read stands. A qualifier `X.Y` may name a type, so it
// is no proof that `X` is a value, and neither is `X > (…)`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ReadPosition {
    Value,
    Qualifier,
}

// Records a name that the syntax proves is read as a value, as a member
// reference on the enclosing type. Every position this module does not list
// records nothing. The caller binds the name with the lookup of a call
// without a receiver, so a reference here is a candidate, not yet a use: a
// type name in front of a `.` takes the same shape.
pub(super) fn record_own_member_read<'a>(
    node: Node<'a>,
    parent: Node<'a>,
    ns: &str,
    type_stack: &[String],
    src: &[u8],
    scope: &Scope<'a>,
    out: &mut Extraction,
) {
    let Some(owner) = type_stack.last() else {
        return;
    };
    if node.kind() != "identifier" {
        return;
    }
    // The parent settles most identifiers, so the path and the name come later.
    let path = OnceCell::new();
    let path = || path.get_or_init(|| scope.path_in_type(node)).as_slice();
    let Some(position) = read_position(node, parent, path) else {
        return;
    };
    let member = text(node, src);
    if member.is_empty()
        || member == "_"
        || scope.is_misread(node, &member, src)
        || (position == ReadPosition::Qualifier && is_using_alias(&member, out))
        || !in_member_code(path(), &member, src)
        || scope.binds_value_name(&member, node.start_byte(), src)
    {
        return;
    }
    push_member_ref(
        &mut out.refs,
        owner,
        member,
        Point::start_of(node),
        ns.to_string(),
        false,
        Some(scope.enclosing_type_fact(owner)),
        None,
        type_stack,
        None,
        false,
        false,
        None,
        None,
    );
    if let Some(last) = out.refs.last_mut() {
        // `name` holds the same type, and the lookup reads `outer_types`.
        last.receiver_type = None;
        last.unqualified_read = true;
        last.read_as_qualifier = position == ReadPosition::Qualifier;
    }
}

// The position of `node` when its value is read there. A name that is only
// written, or handed out by reference, is not read: the target of an
// assignment, an element of a deconstruction, the operand of `++`, `--` and
// `&`, and a `ref` or `out` argument.
fn read_position<'a: 'p, 'p>(
    node: Node<'a>,
    parent: Node<'a>,
    path: impl Fn() -> &'p [Node<'a>],
) -> Option<ReadPosition> {
    let mut child = node;
    let mut parent = parent;
    // How far `parent` is above `node`.
    let mut height = 1;
    let mut next = || {
        height += 1;
        path().iter().rev().nth(height - 1).copied()
    };
    // Parentheses, tuples and `!` pass the position of the whole on.
    loop {
        let passes = match parent.kind() {
            "parenthesized_expression" => true,
            "postfix_unary_expression" => has_token(parent, "!"),
            "tuple_expression" => true,
            "argument" => {
                if is_field(parent, "name", child)
                    || ["ref", "out"].iter().any(|t| has_token(parent, t))
                {
                    return None;
                }
                let list = next()?;
                if list.kind() != "tuple_expression" {
                    return Some(ReadPosition::Value);
                }
                parent = list;
                true
            }
            _ => false,
        };
        if !passes {
            break;
        }
        child = parent;
        parent = next()?;
    }
    let field = |name: &str| is_field(parent, name, child);
    let read = match parent.kind() {
        "member_access_expression" => {
            return (field("expression") && !is_no_value(node, path()))
                .then_some(ReadPosition::Qualifier);
        }
        "assignment_expression" => field("right"),
        "binary_expression" if is_misparsed_type_arguments(parent) => false,
        "binary_expression" if is_no_value(node, path()) => false,
        "binary_expression" if may_end_type_arguments(parent, child) => {
            return Some(ReadPosition::Qualifier);
        }
        "binary_expression" => true,
        "prefix_unary_expression" => ["!", "-", "+", "~", "^"]
            .iter()
            .any(|t| has_token(parent, t)),
        "is_expression" | "as_expression" => field("left"),
        "is_pattern_expression" | "element_access_expression" => field("expression"),
        "conditional_access_expression" => field("condition"),
        "cast_expression" | "property_declaration" | "switch_statement" => field("value"),
        "foreach_statement" => field("right"),
        "lambda_expression" => field("body"),
        "variable_declarator" => !field("name"),
        "parameter" | "from_clause" => !field("name") && !field("type"),
        "for_statement" => field("condition") || field("initializer"),
        "switch_expression" | "with_expression" => is_named_child(parent, child, 0),
        // `let n = value`: the first identifier is the name it binds.
        "let_clause" => !is_named_child(parent, child, 0),
        "switch_expression_arm" => named_children(parent).last().map(Node::id) == Some(child.id()),
        // `new { Name = value, Value }` and `with { Name = value }`.
        "anonymous_object_creation_expression" | "with_initializer" => {
            next_token(child).is_none_or(|next| next.kind() != "=")
        }
        "array_rank_specifier"
        | "arrow_expression_clause"
        | "await_expression"
        | "catch_filter_clause"
        | "checked_expression"
        | "conditional_expression"
        | "do_statement"
        | "expression_element"
        | "group_clause"
        | "if_statement"
        | "initializer_expression"
        | "interpolation"
        | "interpolation_alignment_clause"
        | "lock_statement"
        | "order_by_clause"
        | "range_expression"
        | "relational_pattern"
        | "return_statement"
        | "select_clause"
        | "spread_element"
        | "throw_expression"
        | "throw_statement"
        | "using_statement"
        | "when_clause"
        | "where_clause"
        | "while_statement"
        | "yield_statement" => true,
        _ => false,
    };
    read.then_some(ReadPosition::Value)
}

fn is_field(parent: Node, name: &str, child: Node) -> bool {
    let mut cursor = parent.walk();
    let found = parent
        .children_by_field_name(name, &mut cursor)
        .any(|c| c.id() == child.id());
    found
}

fn is_named_child(parent: Node, child: Node, at: usize) -> bool {
    named_children(parent).get(at).map(Node::id) == Some(child.id())
}

// The next sibling that is no comment.
fn next_token(node: Node) -> Option<Node> {
    std::iter::successors(node.next_sibling(), |n| n.next_sibling()).find(|n| !n.is_extra())
}

fn has_token(node: Node, token: &str) -> bool {
    let mut cursor = node.walk();
    let found = node
        .children(&mut cursor)
        .any(|c| !c.is_named() && c.kind() == token);
    found
}

// Whether `node` begins a path or a name that is no value of the enclosing
// type: the path in front of the `:` in a property pattern, whose members are
// those of the matched value; a pattern, where C# takes a type first; or a part
// of a written type that the grammar reads as comparisons. In
// `x is A.B && C.D` the grammar puts the whole condition into the pattern, but
// only its leftmost operand belongs there.
fn is_no_value(node: Node, path: &[Node]) -> bool {
    let mut child = node;
    for &parent in path.iter().rev() {
        let climbs = match parent.kind() {
            "constant_pattern" | "subpattern" => return true,
            "member_access_expression"
            | "parenthesized_expression"
            | "argument"
            | "tuple_expression" => true,
            "conditional_access_expression" => is_field(parent, "condition", child),
            // `new A<(int, int)>(x.Y)`: the arguments behind the types are values.
            "binary_expression" if is_misparsed_type_arguments(parent) => {
                return !(is_field(parent, "right", child) && starts_with_parenthesis(child));
            }
            "binary_expression" => is_field(parent, "left", child) && !is_arithmetic(parent),
            _ => false,
        };
        if !climbs {
            return false;
        }
        child = parent;
    }
    false
}

// An operator that binds tighter than `is`, so that it belongs to a constant
// inside the pattern and its operands are values.
fn is_arithmetic(operation: Node) -> bool {
    ["+", "-", "*", "/", "%", "<<", ">>", ">>>"]
        .iter()
        .any(|op| has_token(operation, op))
}

// The grammar reads some written type arguments as comparisons:
// `Box<Item> x` becomes `(Box < Item) > x`, `A<B<(int, int)>>` becomes
// `(A < B) < …` and `new A<B, (int, int)>` starts with `new A < B`. C# compares
// neither a comparison nor a creation without arguments, so no operand of such
// a comparison is a value.
fn is_misparsed_type_arguments(comparison: Node) -> bool {
    if opened_left(comparison).is_some() {
        return is_comparison(comparison, "<") || is_comparison(comparison, ">");
    }
    is_comparison(comparison, "<")
        && (compares_a_type(comparison)
            || comparison.parent().is_some_and(|outer| {
                (is_comparison(outer, ">") || is_comparison(outer, "<"))
                    && opened_left(outer).map(|left| left.id()) == Some(comparison.id())
            }))
}

// `new A < …`, also behind a cast.
fn compares_a_type(comparison: Node) -> bool {
    let left = comparison.child_by_field_name("left");
    let created = left.and_then(|left| match left.kind() {
        "cast_expression" => left.child_by_field_name("value"),
        _ => Some(left),
    });
    created.is_some_and(|new| {
        new.kind() == "object_creation_expression"
            && new.child_by_field_name("arguments").is_none()
            && new.child_by_field_name("initializer").is_none()
    })
}

// `x > (…)`, which can also be the end of `new A<B, x>(…)`.
fn may_end_type_arguments(parent: Node, child: Node) -> bool {
    [">", ">>", ">>>"]
        .iter()
        .any(|op| is_comparison(parent, op))
        && is_field(parent, "left", child)
        && parent
            .child_by_field_name("right")
            .is_some_and(starts_with_parenthesis)
}

fn starts_with_parenthesis(node: Node) -> bool {
    std::iter::successors(Some(node), |n| n.child(0))
        .last()
        .is_some_and(|first| first.kind() == "(")
}

fn is_comparison(node: Node, op: &str) -> bool {
    node.kind() == "binary_expression"
        && node
            .child_by_field_name("operator")
            .is_some_and(|o| o.kind() == op)
}

fn opened_left(comparison: Node) -> Option<Node> {
    comparison
        .child_by_field_name("left")
        .filter(|left| is_comparison(*left, "<"))
}

// `using Kind = N.RealKind;`: `Kind.Make()` can then mean the type, also when
// the member `Kind` is declared as `RealKind`.
fn is_using_alias(name: &str, out: &Extraction) -> bool {
    let is_name = |using: &UsingRecord| matches!(using, UsingRecord::Alias { alias, .. } if plain_name(alias) == plain_name(name));
    out.usings.iter().any(is_name)
}

// Whether the site is ordinary code of the enclosing type. An attribute, a
// base list and `nameof` read no value at run time, and an accessor binds
// `value` and `field`.
pub(super) fn in_member_code(path: &[Node], member: &str, src: &[u8]) -> bool {
    for parent in path.iter().rev() {
        let kind = parent.kind();
        let excluded = match kind {
            "attribute_list" | "base_list" => true,
            "invocation_expression" => parent
                .child_by_field_name("function")
                .is_some_and(|f| f.kind() == "identifier" && text(f, src) == "nameof"),
            "accessor_declaration" => {
                member == "value"
                    && parent
                        .child_by_field_name("name")
                        .is_none_or(|n| n.kind() != "get")
            }
            "property_declaration" | "indexer_declaration" => member == "field",
            _ => false,
        };
        if excluded {
            return false;
        }
        if type_kind_label(kind).is_some() {
            return true;
        }
    }
    true
}
