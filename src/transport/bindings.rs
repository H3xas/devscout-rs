//! The names a C# file binds with no type the transport walk can read.
//!
//! A pattern designation, an `out` variable, a `catch` variable, a LINQ
//! range variable and a deconstruction name all hide a same-named field of
//! the enclosing type. Unless the walk binds each one, a use the language
//! binds to the local reads the field's type instead, which types a receiver
//! the file never declared.

use tree_sitter::Node;

use super::syntax::{named, text};

/// Every name `node` binds that carries no readable type, in source order.
pub(super) fn untyped_names(node: Node, src: &[u8]) -> Vec<String> {
    match node.kind() {
        "declaration_pattern"
        | "declaration_expression"
        | "catch_declaration"
        | "recursive_pattern" => pattern_names(node, src),
        "var_pattern" => designated(node, src),
        "local_declaration_statement" => named(node)
            .into_iter()
            .find(|c| c.kind() == "variable_declaration")
            .map(|d| untyped_names(d, src))
            .unwrap_or_default(),
        "variable_declaration" => named(node)
            .into_iter()
            .filter(|d| {
                d.kind() == "variable_declarator" && d.child_by_field_name("name").is_none()
            })
            .flat_map(|d| designated(d, src))
            .collect(),
        "foreach_statement" => node
            .child_by_field_name("left")
            .filter(|l| l.kind() == "tuple_pattern")
            .map(|l| designated(l, src))
            .unwrap_or_default(),
        "from_clause" | "join_clause" | "join_into_clause" | "let_clause" | "query_expression" => {
            query_names(node, src)
        }
        _ => Vec::new(),
    }
}

// The simple name of a `T x` or `out T x` pattern, and every name a
// parenthesized designation under it lists.
fn pattern_names(node: Node, src: &[u8]) -> Vec<String> {
    let mut names: Vec<String> = node
        .child_by_field_name("name")
        .map(|n| text(n, src))
        .into_iter()
        .collect();
    for child in named(node) {
        if matches!(
            child.kind(),
            "parenthesized_variable_designation" | "tuple_pattern"
        ) {
            names.extend(designated(child, src));
        }
    }
    names
}

/// Every name a deconstruction designates under `node`, nested to any
/// depth. A discard is its own node kind and is never named.
fn designated(node: Node, src: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let mut cursor = node.walk();
    for name in node.children_by_field_name("name", &mut cursor) {
        names.push(text(name, src));
    }
    for child in named(node) {
        if matches!(
            child.kind(),
            "tuple_pattern" | "parenthesized_variable_designation"
        ) {
            names.extend(designated(child, src));
        }
    }
    names
}

// The range variable one LINQ query clause binds. `from` names it with a
// field. A join, a join-into and a let bind the first bare identifier that
// is not the optional type node, because everything after it is an
// expression the clause must not claim. A query continuation has no node of
// its own, so its identifier is a direct child of the query expression.
fn query_names(node: Node, src: &[u8]) -> Vec<String> {
    match node.kind() {
        "from_clause" => node
            .child_by_field_name("name")
            .map(|n| text(n, src))
            .into_iter()
            .collect(),
        "join_clause" | "join_into_clause" | "let_clause" => {
            let type_id = node.child_by_field_name("type").map(|t| t.id());
            named(node)
                .into_iter()
                .find(|c| c.kind() == "identifier" && Some(c.id()) != type_id)
                .map(|c| text(c, src))
                .into_iter()
                .collect()
        }
        _ => named(node)
            .into_iter()
            .filter(|c| c.kind() == "identifier")
            .map(|c| text(c, src))
            .collect(),
    }
}
