use tree_sitter::Node;

use super::text::{
    declared_name, is_explicit_implementation, is_private,
    semantic_named_children as named_children, text,
};

pub(super) fn raw_private_member_names(node: Node, src: &[u8], kind: &str) -> Vec<String> {
    let Some(body) = node.child_by_field_name("body") else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for member in named_children(body) {
        if !is_private(member, src, kind) {
            continue;
        }
        let declared = match member.kind() {
            "property_declaration" if !is_explicit_implementation(member) => {
                vec![declared_name(member, src)]
            }
            "field_declaration" => named_children(member)
                .into_iter()
                .filter(|n| n.kind() == "variable_declaration")
                .flat_map(named_children)
                .filter(|n| n.kind() == "variable_declarator")
                .filter_map(|n| n.child_by_field_name("name"))
                .map(|n| text(n, src))
                .collect(),
            _ => Vec::new(),
        };
        for name in declared {
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}
