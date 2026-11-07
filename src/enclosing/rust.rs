//! The Rust node table: which items become rows, and how each is named.
//!
//! An attribute sits outside the item it belongs to, so an item's span starts
//! at the first attribute of the unbroken run before it. A `mod` with no body
//! names no scope here, and a closure adds no row: both keep the rows below
//! them under the qualifiers they already had.

use tree_sitter::Node;

use super::tree::{self, Builder};

pub(super) fn collect(root: Node, src: &[u8]) -> Builder {
    let mut out = Builder::new("::");
    walk_list(root, None, src, &mut out);
    out
}

fn walk_list(node: Node, parent: Option<usize>, src: &[u8], out: &mut Builder) {
    for child in tree::named_children(node) {
        walk(child, parent, src, out);
    }
}

fn walk(node: Node, parent: Option<usize>, src: &[u8], out: &mut Builder) {
    if let Some((kind, name)) = form(node, src) {
        let start = tree::attribute_start(node);
        let piece = out.add_node(parent, Some(kind), name, node, start);
        if let Some(body) = node.child_by_field_name("body") {
            walk_list(body, Some(piece), src, out);
        }
        return;
    }
    walk_list(node, parent, src, out);
}

fn form(node: Node, src: &[u8]) -> Option<(&'static str, String)> {
    let kind = match node.kind() {
        "mod_item" => {
            node.child_by_field_name("body")?;
            "mod"
        }
        "struct_item" => "struct",
        "enum_item" => "enum",
        "union_item" => "union",
        "trait_item" => "trait",
        "impl_item" => return self_type(node, src),
        "function_item" | "function_signature_item" => "fn",
        "macro_definition" => "macro",
        _ => return None,
    };
    let name = field(node, "name", src);
    (!name.is_empty()).then_some((kind, name))
}

fn self_type(node: Node, src: &[u8]) -> Option<(&'static str, String)> {
    let name = type_name(node.child_by_field_name("type")?, src);
    (!name.is_empty()).then_some(("impl", name))
}

// The self type without generic arguments, references and path prefixes, so
// `impl<T> Trait for &crate::Widget<T>` and `impl Widget` name one row. Any
// other type shape -- a tuple, a slice, a function pointer -- keeps its source
// text, which is what tells two such blocks apart.
fn type_name(node: Node, src: &[u8]) -> String {
    match node.kind() {
        "generic_type" | "reference_type" => node
            .child_by_field_name("type")
            .map(|inner| type_name(inner, src))
            .unwrap_or_else(|| tree::normalized_text(node, src)),
        "scoped_type_identifier" | "qualified_type" => node
            .child_by_field_name("name")
            .map(|name| tree::text(name, src))
            .unwrap_or_else(|| tree::normalized_text(node, src)),
        _ => tree::normalized_text(node, src),
    }
}

fn field(node: Node, name: &str, src: &[u8]) -> String {
    node.child_by_field_name(name)
        .map(|child| tree::text(child, src))
        .unwrap_or_default()
}
