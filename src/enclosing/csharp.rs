//! The C# node table: which declarations become rows, and how each is named.
//!
//! Namespaces qualify names and are not rows. A file-scoped namespace owns no
//! body, so it qualifies the declarations that follow it in the same list
//! rather than the children of a node of its own.

use tree_sitter::Node;

use super::tree::{self, Builder};

pub(super) fn collect(root: Node, src: &[u8]) -> Builder {
    let mut out = Builder::new(".");
    walk_list(root, None, None, src, &mut out);
    out
}

fn walk_list(
    node: Node,
    parent: Option<usize>,
    type_name: Option<&str>,
    src: &[u8],
    out: &mut Builder,
) {
    let mut qualified = parent;
    for child in tree::named_children(node) {
        if child.kind() == "file_scoped_namespace_declaration" {
            let name = field(child, "name", src);
            let span = tree::span_of(child);
            qualified = Some(out.add(parent, None, name, span, child.start_byte()));
            continue;
        }
        walk(child, qualified, type_name, src, out);
    }
}

fn walk(node: Node, parent: Option<usize>, type_name: Option<&str>, src: &[u8], out: &mut Builder) {
    if node.kind() == "namespace_declaration" {
        let name = field(node, "name", src);
        if !name.is_empty() {
            let span = tree::span_of(node);
            let piece = out.add(parent, None, name, span, node.start_byte());
            walk_list(node, Some(piece), type_name, src, out);
            return;
        }
    }
    if let Some((kind, name)) = form(node, type_name, src) {
        let owns_type = is_type(kind);
        let piece = out.add_node(parent, Some(kind), name.clone(), node, None);
        let inner = if owns_type {
            Some(name)
        } else {
            type_name.map(str::to_string)
        };
        walk_list(node, Some(piece), inner.as_deref(), src, out);
        return;
    }
    walk_list(node, parent, type_name, src, out);
}

fn is_type(kind: &str) -> bool {
    matches!(
        kind,
        "class" | "struct" | "record" | "interface" | "enum" | "delegate"
    )
}

// A constructor and a destructor are named for their type, so they need the
// enclosing type's name rather than a name of their own.
fn form(node: Node, type_name: Option<&str>, src: &[u8]) -> Option<(&'static str, String)> {
    let own = |kind: &'static str| {
        let name = field(node, "name", src);
        (!name.is_empty()).then_some((kind, name))
    };
    let outer = type_name.unwrap_or_default();
    match node.kind() {
        "class_declaration" => own("class"),
        "struct_declaration" => own("struct"),
        "record_declaration" => own("record"),
        "interface_declaration" => own("interface"),
        "enum_declaration" => own("enum"),
        "delegate_declaration" => own("delegate"),
        "method_declaration" => own("method"),
        "property_declaration" => own("property"),
        "event_declaration" => own("event"),
        "local_function_statement" => own("local-function"),
        "constructor_declaration" => {
            (!outer.is_empty()).then(|| ("constructor", outer.to_string()))
        }
        "destructor_declaration" => {
            (!outer.is_empty()).then(|| ("destructor", format!("~{outer}")))
        }
        "indexer_declaration" => Some(("indexer", "this".to_string())),
        "operator_declaration" => Some((
            "operator",
            format!("operator{}", field(node, "operator", src)),
        )),
        "conversion_operator_declaration" => {
            let target = node
                .child_by_field_name("type")
                .map(|ty| tree::normalized_text(ty, src))
                .unwrap_or_default();
            Some(("operator", format!("operator {target}")))
        }
        _ => None,
    }
}

fn field(node: Node, name: &str, src: &[u8]) -> String {
    node.child_by_field_name(name)
        .map(|child| tree::text(child, src))
        .unwrap_or_default()
}
