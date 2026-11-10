//! The TypeScript, TSX and JavaScript node table: which declarations become
//! rows, and how each is named.
//!
//! One table serves all three grammars. The kind names they disagree on --
//! `public_field_definition` in TypeScript, `field_definition` in JavaScript --
//! both appear here, so no rule has to ask which grammar produced the tree.
//!
//! A function bound to a name is a row over its binding (a declarator, a class
//! field or an object-literal pair), so the name's own line belongs to the
//! row. An object literal bound the same way adds no row but qualifies every
//! name inside it.

use tree_sitter::Node;

use super::tree::{self, Builder};

pub(super) fn collect(root: Node, src: &[u8]) -> Builder {
    let mut out = Builder::new(".");
    walk_list(root, None, src, &mut out);
    out
}

fn walk_list(node: Node, parent: Option<usize>, src: &[u8], out: &mut Builder) {
    for child in tree::named_children(node) {
        walk(child, parent, src, out);
    }
}

fn walk(node: Node, parent: Option<usize>, src: &[u8], out: &mut Builder) {
    let handled = match node.kind() {
        "variable_declarator" | "public_field_definition" | "field_definition" | "pair" => {
            bound(node, parent, src, out)
        }
        "export_statement" => default_export(node, parent, src, out),
        _ => false,
    };
    if handled {
        return;
    }
    if let Some((kind, name)) = form(node, src) {
        let start = tree::joined_start(node, &["decorator"]);
        let piece = out.add_node(parent, Some(kind), name, node, start);
        walk_list(node, Some(piece), src, out);
        return;
    }
    walk_list(node, parent, src, out);
}

fn function_kind(node: Node) -> Option<&'static str> {
    match node.kind() {
        "arrow_function" => Some("arrow"),
        "function_expression" | "generator_function" | "function_declaration" => Some("function"),
        _ => None,
    }
}

fn parenthesized_arrow(mut value: Node) -> Option<Node> {
    while value.kind() == "parenthesized_expression" {
        value = tree::named_children(value)
            .into_iter()
            .find(|child| child.kind() != "comment")?;
    }
    (value.kind() == "arrow_function").then_some(value)
}

// A binding whose value is a function is a row, and one whose value is an
// object literal is a qualifier. Anything else -- a class expression, a call,
// a plain value -- adds nothing, so the names below it keep the qualifiers
// they already had.
fn bound(node: Node, parent: Option<usize>, src: &[u8], out: &mut Builder) -> bool {
    let Some(value) = node.child_by_field_name("value") else {
        return false;
    };
    if value.kind() == "object" {
        let Some(name) = binding_name(node, src) else {
            return false;
        };
        let span = tree::span_of(node);
        let piece = out.add(parent, None, name, span, node.start_byte());
        walk_list(value, Some(piece), src, out);
        return true;
    }
    let value = parenthesized_arrow(value).unwrap_or(value);
    let Some(kind) = function_kind(value) else {
        return false;
    };
    let Some(name) = binding_name(node, src) else {
        return false;
    };
    let piece = out.add_node(parent, Some(kind), name, node, None);
    walk_list(value, Some(piece), src, out);
    true
}

fn default_export(node: Node, parent: Option<usize>, src: &[u8], out: &mut Builder) -> bool {
    let Some(value) = node.child_by_field_name("value") else {
        return false;
    };
    if value.kind() == "object" {
        let span = tree::span_of(node);
        let piece = out.add(parent, None, "default".to_string(), span, node.start_byte());
        walk_list(value, Some(piece), src, out);
        return true;
    }
    let kind = match value.kind() {
        "class" => "class",
        _ => match function_kind(value) {
            Some(kind) => kind,
            None => return false,
        },
    };
    let name = value
        .child_by_field_name("name")
        .map(|name| tree::text(name, src))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "default".to_string());
    let piece = out.add_node(parent, Some(kind), name, node, None);
    walk_list(value, Some(piece), src, out);
    true
}

fn binding_name(node: Node, src: &[u8]) -> Option<String> {
    let field = match node.kind() {
        "pair" => "key",
        "field_definition" => "property",
        _ => "name",
    };
    let name = node.child_by_field_name(field)?;
    let text = match name.kind() {
        "property_identifier" | "identifier" | "type_identifier" => tree::text(name, src),
        "string" => unquote(&tree::text(name, src)),
        // A computed key and a destructuring pattern name nothing, so the
        // value under them keeps the qualifiers it already had.
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

fn unquote(text: &str) -> String {
    if text.len() >= 2 && (text.starts_with('"') || text.starts_with('\'')) {
        return text[1..text.len() - 1].to_string();
    }
    text.to_string()
}

fn form(node: Node, src: &[u8]) -> Option<(&'static str, String)> {
    let kind = match node.kind() {
        "class_declaration" | "abstract_class_declaration" => "class",
        "interface_declaration" => "interface",
        "enum_declaration" => "enum",
        "type_alias_declaration" => "type",
        "internal_module" => "namespace",
        "module" => {
            // `declare module "x" {}` names an ambient module, which is not a
            // namespace, so it is no row and qualifies nothing.
            let name = node.child_by_field_name("name")?;
            if name.kind() == "string" {
                return None;
            }
            "namespace"
        }
        "function_declaration" | "generator_function_declaration" | "function_signature" => {
            "function"
        }
        "method_definition" | "method_signature" | "abstract_method_signature" => "method",
        _ => return None,
    };
    let name = name_node(node)?;
    let text = tree::text(name, src);
    (!text.is_empty()).then_some((kind, text))
}

// A signature in an interface or a type literal carries its name as a plain
// child rather than a `name` field, so the field is tried first and the first
// identifier-like child answers when it is absent.
fn name_node(node: Node) -> Option<Node> {
    node.child_by_field_name("name").or_else(|| {
        tree::named_children(node).into_iter().find(|child| {
            matches!(
                child.kind(),
                "property_identifier" | "identifier" | "private_property_identifier"
            )
        })
    })
}
