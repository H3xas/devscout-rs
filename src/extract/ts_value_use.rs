use tree_sitter::Node;

use super::text::{semantic_named_children as children, text};
use super::{Point, TsRef};

fn identifier(mut node: Node) -> Option<Node> {
    while node.kind() == "parenthesized_expression" {
        let parts = children(node);
        if parts.len() != 1 {
            return None;
        }
        node = parts[0];
    }
    matches!(node.kind(), "identifier" | "shorthand_property_identifier").then_some(node)
}

pub(super) fn occurrence(node: Node, src: &[u8]) -> Option<TsRef> {
    let value = match node.kind() {
        "jsx_expression" if node.parent()?.kind() == "jsx_attribute" => {
            let parts = children(node);
            if parts.len() != 1 {
                return None;
            }
            parts[0]
        }
        "pair" if node.parent()?.kind() == "object" => node.child_by_field_name("value")?,
        "shorthand_property_identifier" if node.parent()?.kind() == "object" => node,
        _ => return None,
    };
    let id = identifier(value)?;
    Some(TsRef {
        kind: "value-use".into(),
        name: text(id, src),
        member: None,
        line: id.start_position().row + 1,
        at: Some(Point::start_of(id)),
    })
}
