use tree_sitter::Node;

use super::text::{
    declared_name, is_explicit_implementation, semantic_named_children as named_children,
};

/// Per method name, the ascending positions of this declaration's explicit
/// interface implementations in that name's `methodParams` overload list.
///
/// The walk mirrors `raw_method_params`: the `method_declaration` children of
/// a type body with a non-empty declared name, in declaration order, one
/// position counter per name. The reserved `@` keys
/// `append_argument_member_types` inserts afterwards are never position
/// counters, so they cannot shift a mark. Names keep first-declaration order,
/// and a name with no explicit implementation keeps no entry, so every def
/// that declares none stays byte-identical to its earlier fragment.
pub(super) fn raw_explicit_overloads(node: Node, src: &[u8]) -> Vec<(String, Vec<usize>)> {
    let Some(body) = node.child_by_field_name("body") else {
        return Vec::new();
    };
    let mut counters: Vec<(String, usize)> = Vec::new();
    let mut marks: Vec<(String, Vec<usize>)> = Vec::new();
    for c in named_children(body) {
        if c.kind() != "method_declaration" {
            continue;
        }
        let name = declared_name(c, src);
        if name.is_empty() {
            continue;
        }
        let position = match counters.iter_mut().find(|(n, _)| *n == name) {
            Some((_, next)) => {
                let at = *next;
                *next += 1;
                at
            }
            None => {
                counters.push((name.clone(), 1));
                0
            }
        };
        if !is_explicit_implementation(c) {
            continue;
        }
        match marks.iter_mut().find(|(n, _)| *n == name) {
            Some((_, positions)) => positions.push(position),
            None => marks.push((name, vec![position])),
        }
    }
    marks
}
