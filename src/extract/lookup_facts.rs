use serde::{Deserialize, Serialize};
use tree_sitter::Node;

use super::own_member_calls::{is_behind_a_tear, names_behind_a_tear};
use super::text::{
    declared_name, is_explicit_implementation, is_private, is_public,
    semantic_named_children as named_children, text,
};

/// What only the lookup of a name without a receiver reads from a type
/// declaration. Each fact makes that lookup withhold an edge and none gives
/// one. Omitted when it has no fact, as is each empty member.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LookupFacts {
    /// Names of the methods with a `ref`, `out` or `in` parameter, which
    /// `method_params` leaves out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub by_ref_methods: Vec<String>,
    /// Names of the private and internal methods, properties and fields: a
    /// derived type may not see them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_inherited: Vec<String>,
    /// The parameters of a primary constructor or a positional record.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<String>,
    /// Names of the methods, properties and fields that may belong to a nested
    /// type or a method body, because the parser lost its end.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub misplaced: Vec<String>,
    /// Whether the declaration is written `partial`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
    /// Whether the parser could not read a part of the declaration, or lost the
    /// end of something before it in a type around it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unread: bool,
    /// Whether a base is written with `::`, `@` or an escape. The stored name
    /// does not say so, and by itself it can name another type.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub respelled_base: bool,
}

impl LookupFacts {
    /// Whether the declaration has none of the facts.
    pub fn is_empty(&self) -> bool {
        *self == LookupFacts::default()
    }
}

pub(super) fn lookup_facts(node: Node, src: &[u8], kind: &str) -> LookupFacts {
    let mut facts = LookupFacts {
        parameters: primary_parameters(node, src),
        partial: has_modifier(node, src, "partial"),
        unread: node.has_error() || is_behind_a_tear(node, src),
        respelled_base: has_respelled_base(node, src),
        ..LookupFacts::default()
    };
    if node.has_error() {
        add(&mut facts.misplaced, &names_behind_a_tear(node, src));
    }
    let members = node.child_by_field_name("body").map(named_children);
    for member in members.into_iter().flatten() {
        let names = declared_names(member, src);
        if member.kind() == "method_declaration" && has_by_ref_parameter(member, src) {
            add(&mut facts.by_ref_methods, &names);
        }
        if !is_explicit_implementation(member) && !is_inherited(member, src, kind) {
            add(&mut facts.not_inherited, &names);
        }
    }
    facts
}

fn add(to: &mut Vec<String>, names: &[String]) {
    for name in names {
        if !name.is_empty() && !to.contains(name) {
            to.push(name.clone());
        }
    }
}

fn has_modifier(node: Node, src: &[u8], modifier: &str) -> bool {
    named_children(node)
        .into_iter()
        .any(|c| c.kind() == "modifier" && text(c, src) == modifier)
}

fn has_respelled_base(node: Node, src: &[u8]) -> bool {
    let list = named_children(node)
        .into_iter()
        .find(|c| c.kind() == "base_list");
    list.is_some_and(|list| {
        named_children(list)
            .into_iter()
            .filter(|base| base.kind() != "argument_list")
            .map(|base| base.child_by_field_name("type").unwrap_or(base))
            .any(|base| {
                let name = without_type_arguments(&text(base, src));
                name.contains("::") || is_respelled(&name)
            })
    })
}

fn without_type_arguments(name: &str) -> String {
    let mut depth = 0_usize;
    let outside = |c: &char| {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ => return depth == 0,
        }
        false
    };
    name.chars().filter(outside).collect()
}

/// Whether the text holds an identifier in another spelling than its plain one.
pub(crate) fn is_respelled(text: &str) -> bool {
    text.contains(['@', '\\'])
}

// The names of a method, property or field declaration; none for any other.
pub(super) fn declared_names(member: Node, src: &[u8]) -> Vec<String> {
    match member.kind() {
        "method_declaration" | "property_declaration" => vec![declared_name(member, src)],
        "field_declaration" => named_children(member)
            .into_iter()
            .filter(|n| n.kind() == "variable_declaration")
            .flat_map(named_children)
            .filter(|n| n.kind() == "variable_declarator")
            .filter_map(|n| n.child_by_field_name("name"))
            .map(|n| text(n, src))
            .collect(),
        _ => Vec::new(),
    }
}

// Whether every derived type sees the member, in any project.
fn is_inherited(member: Node, src: &[u8], kind: &str) -> bool {
    if kind == "interface" {
        return !is_private(member, src, kind);
    }
    is_public(member, src)
        || (has_modifier(member, src, "protected") && !has_modifier(member, src, "private"))
}

fn has_by_ref_parameter(method: Node, src: &[u8]) -> bool {
    let parameters = method.child_by_field_name("parameters").map(named_children);
    parameters
        .into_iter()
        .flatten()
        .filter(|p| p.kind() == "parameter")
        .flat_map(named_children)
        .any(|m| m.kind() == "modifier" && matches!(text(m, src).as_str(), "ref" | "out" | "in"))
}

// A `params` parameter has no node of its own: its name is a field of the list.
fn primary_parameters(node: Node, src: &[u8]) -> Vec<String> {
    let list = named_children(node)
        .into_iter()
        .find(|c| c.kind() == "parameter_list");
    let Some(list) = list.filter(|_| node.kind() != "delegate_declaration") else {
        return Vec::new();
    };
    let mut names: Vec<String> = named_children(list)
        .into_iter()
        .filter(|p| p.kind() == "parameter")
        .filter_map(|p| p.child_by_field_name("name"))
        .map(|name| text(name, src))
        .collect();
    names.extend(list.child_by_field_name("name").map(|name| text(name, src)));
    names
}
