//! The TypeScript, TSX and JavaScript node table: which declarations become
//! rows, and how each is named.
//!
//! One table serves all three grammars. The kind names they disagree on --
//! `public_field_definition` in TypeScript, `field_definition` in JavaScript --
//! both appear here, so no rule has to ask which grammar produced the tree.
//!
//! A function bound to a name is a row over its binding (a declarator, a class
//! field or an object-literal pair), so the name's own line belongs to the
//! row. Supported object bindings qualify names without adding a row.
//! Decorated non-callable fields add a property row instead.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::tree::{self, Builder};

pub(super) fn collect(root: Node, src: &[u8]) -> Builder {
    let mut out = Builder::new(".");
    walk_list(root, None, src, &mut out);
    out
}

fn walk_list(node: Node, parent: Option<usize>, src: &[u8], out: &mut Builder) {
    let children = tree::named_children(node);
    // Decide ownership before emitting fields, so a decorated modifier cannot
    // leave a phantom property row beside the method that owns it.
    let ownership: HashMap<_, _> = if node.kind() == "class_body" {
        children
            .iter()
            .filter_map(|&child| static_ownership(child, src))
            .map(|owner| (owner.method, owner))
            .collect()
    } else {
        HashMap::new()
    };
    let fragments: HashSet<_> = ownership.values().map(|owner| owner.fragment).collect();
    for child in children {
        if fragments.contains(&child.id()) {
            continue;
        }
        let start = ownership.get(&child.id()).map(|owner| owner.start);
        walk(child, parent, src, out, start);
    }
}

struct StaticOwnership {
    method: usize,
    fragment: usize,
    start: usize,
}

fn whitespace(src: &[u8], start: usize, end: usize) -> bool {
    if !start.is_multiple_of(2) || !end.is_multiple_of(2) {
        return false;
    }
    src.get(start..end).is_some_and(|bytes| {
        char::decode_utf16(
            bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]])),
        )
        .all(|value| value.is_ok_and(char::is_whitespace))
    })
}

fn static_ownership(method: Node, src: &[u8]) -> Option<StaticOwnership> {
    if !matches!(
        method.kind(),
        "method_definition" | "method_signature" | "abstract_method_signature"
    ) || method.has_error()
        || method.is_missing()
    {
        return None;
    }
    let mut cursor = method.walk();
    if method
        .children(&mut cursor)
        .any(|child| child.kind() == "static")
    {
        return None;
    }
    let mut before = method.start_byte();
    let mut previous = method.prev_sibling()?;
    loop {
        if previous.has_error()
            || previous.is_missing()
            || !whitespace(src, previous.end_byte(), before)
        {
            return None;
        }
        if !matches!(previous.kind(), "comment" | "decorator") {
            break;
        }
        before = previous.start_byte();
        previous = previous.prev_sibling()?;
    }
    let name = bare_static_name(previous, src)?;
    if name.end_position().row >= name_node(method)?.start_position().row {
        return None;
    }
    let start = decorator_start(previous)
        .unwrap_or(previous.start_position().row)
        .min(decorator_start(method).unwrap_or(method.start_position().row));
    Some(StaticOwnership {
        method: method.id(),
        fragment: previous.id(),
        start,
    })
}

fn bare_static_name<'tree>(node: Node<'tree>, src: &[u8]) -> Option<Node<'tree>> {
    let field = match node.kind() {
        "field_definition" => "property",
        "public_field_definition" => "name",
        _ => return None,
    };
    let name = node.child_by_field_name(field)?;
    if name.kind() != "property_identifier" || tree::text(name, src) != "static" {
        return None;
    }
    let mut cursor = node.walk();
    let bare = node
        .children(&mut cursor)
        .all(|child| child == name || matches!(child.kind(), "decorator" | "comment"));
    bare.then_some(name)
}

fn walk(
    node: Node,
    parent: Option<usize>,
    src: &[u8],
    out: &mut Builder,
    static_start: Option<usize>,
) {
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
    if let Some((kind, name)) = form(node, src, static_start.is_some()) {
        let start = [decorator_start(node), static_start]
            .into_iter()
            .flatten()
            .min();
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

fn direct_decorator_start(node: Node) -> Option<usize> {
    tree::named_children(node)
        .into_iter()
        .find(|child| child.kind() == "decorator")
        .map(|child| child.start_position().row)
}

fn decorator_start(node: Node) -> Option<usize> {
    let owned = direct_decorator_start(node);
    let siblings = tree::joined_start(node, &["decorator"]);
    let exported = node.parent().and_then(|parent| {
        (parent.kind() == "export_statement"
            && matches!(node.kind(), "class" | "class_declaration")
            && (parent.child_by_field_name("declaration") == Some(node)
                || parent.child_by_field_name("value") == Some(node)))
        .then(|| direct_decorator_start(parent))
        .flatten()
    });
    [owned, siblings, exported].into_iter().flatten().min()
}

fn bound(node: Node, parent: Option<usize>, src: &[u8], out: &mut Builder) -> bool {
    let start = decorator_start(node);
    let decorated =
        start.is_some() && matches!(node.kind(), "public_field_definition" | "field_definition");
    let value = node
        .child_by_field_name("value")
        .map(|value| parenthesized_arrow(value).unwrap_or(value));
    if decorated {
        let Some(name) = binding_name(node, src) else {
            return false;
        };
        let kind = value.and_then(function_kind).unwrap_or("property");
        let piece = out.add_node(parent, Some(kind), name, node, start);
        if let Some(value) = value {
            walk_list(value, Some(piece), src, out);
        }
        return true;
    }
    let Some(value) = value else {
        return false;
    };
    let Some(name) = binding_name(node, src) else {
        return false;
    };
    if value.kind() == "object" {
        let span = tree::span_of(node);
        let piece = out.add(parent, None, name, span, node.start_byte());
        walk_list(value, Some(piece), src, out);
        return true;
    }
    let Some(kind) = function_kind(value) else {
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
    let start = (kind == "class").then(|| decorator_start(value)).flatten();
    let span_node = if start.is_some() { value } else { node };
    let piece = out.add_node(parent, Some(kind), name, span_node, start);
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

fn form(node: Node, src: &[u8], recovered_static: bool) -> Option<(&'static str, String)> {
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
    let raw = tree::text(name, src);
    if raw.is_empty() {
        return None;
    }
    let text = if kind == "method" && !node.has_error() && !node.is_missing() {
        normalized_method_name(name, src).unwrap_or(raw)
    } else {
        raw
    };
    let kind =
        if kind == "method" && !recovered_static && is_class_constructor(node, name, &text, src) {
            "constructor"
        } else {
            kind
        };
    Some((kind, text))
}

fn is_class_constructor(node: Node, name: Node, text: &str, src: &[u8]) -> bool {
    let constructor = match name.kind() {
        "property_identifier" if text.contains('\\') => {
            crate::extract::ts_string_value::identifier_value(name, src).as_deref()
                == Some("constructor")
        }
        "property_identifier" | "string" => text == "constructor",
        _ => false,
    };
    if !constructor
        || node
            .parent()
            .is_none_or(|parent| parent.kind() != "class_body")
    {
        return false;
    }
    let mut cursor = node.walk();
    let modified = node
        .children(&mut cursor)
        .any(|child| matches!(child.kind(), "static" | "get" | "set" | "async" | "*"));
    !modified
}

fn normalized_method_name(name: Node, src: &[u8]) -> Option<String> {
    if name.has_error() || name.is_missing() {
        return None;
    }
    let literal = match name.kind() {
        "string" => name,
        "computed_property_name" => computed_literal(name)?,
        _ => return None,
    };
    match literal.kind() {
        "string" => crate::extract::ts_string_value::string_value(literal, src),
        "number" => {
            let raw = tree::text(literal, src);
            (!raw.is_empty() && !raw.ends_with('n')).then_some(raw)
        }
        _ => None,
    }
}

fn computed_literal(name: Node) -> Option<Node> {
    if name.child(0)?.kind() != "[" || name.child(name.child_count() - 1)?.kind() != "]" {
        return None;
    }
    let mut cursor = name.walk();
    let mut expression = None;
    for child in name.children(&mut cursor) {
        if child.is_missing() || child.has_error() {
            return None;
        }
        if child.is_named() && child.kind() != "comment" {
            if expression.is_some() {
                return None;
            }
            expression = Some(child);
        }
    }
    expression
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
