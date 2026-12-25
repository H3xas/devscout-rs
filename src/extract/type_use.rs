use tree_sitter::Node;

use super::refs::type_parameter_names;
use super::text::{name_text, semantic_named_children};

fn ordinary(node: Node) -> bool {
    match node.kind() {
        "identifier" => true,
        "qualified_name" => semantic_named_children(node).into_iter().all(ordinary),
        _ => false,
    }
}

pub(super) fn classify(node: Node, src: &[u8]) -> Option<bool> {
    if !ordinary(node) {
        return None;
    }
    let spelling = name_text(node, src);
    let head = spelling.split('.').next()?;
    let mut scope = Some(node);
    let mut bound = false;
    while let Some(current) = scope {
        if current.has_error() || current.is_missing() || current.kind() == "type_argument_list" {
            return None;
        }
        bound |= type_parameter_names(current, src).contains(head);
        scope = current.parent();
    }
    Some(bound)
}
