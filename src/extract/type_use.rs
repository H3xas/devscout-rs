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

/// `root` is the root of the tree that holds `node`. The walk goes down from it,
/// because a tree-sitter node finds its parent only by such a walk, so a climb
/// would repeat it for each ancestor.
pub(super) fn classify(root: Node, node: Node, src: &[u8]) -> Option<bool> {
    if !ordinary(node) {
        return None;
    }
    let spelling = name_text(node, src);
    let head = spelling.split('.').next()?;
    let mut current = root;
    let mut bound = false;
    loop {
        if current.has_error() || current.is_missing() || current.kind() == "type_argument_list" {
            return None;
        }
        bound |= type_parameter_names(current, src).contains(head);
        if current == node {
            return Some(bound);
        }
        current = current.child_with_descendant(node)?;
    }
}
