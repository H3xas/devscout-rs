use super::super::super::text::{
    named_children, semantic_child, semantic_children, ChildMode, SEMANTIC_CHILD_VISITS,
};
use super::insertion::parsed;

#[test]
fn extractor_comment_extras_ac_1_named_and_full_streams() {
    for (suffix, source) in [
        ("cs", "class C { void M() { F(/*a*//*b*/1, 2); } }"),
        ("ts", "f(/*a*//*b*/a,b);"),
        ("tsx", "f(/*a*//*b*/a,b);"),
        ("js", "f(/*a*//*b*/a,b);"),
        ("rs", "fn f(){ f(/*a*//*b*/a,b); }"),
    ] {
        let tree = parsed(source, suffix);
        assert!(!tree.root_node().has_error(), "{source}");
        let mut pending = vec![tree.root_node()];
        let mut found = false;
        while let Some(node) = pending.pop() {
            let raw = named_children(node);
            if raw.iter().filter(|n| n.is_extra()).count() >= 2 {
                let named = semantic_children(node, ChildMode::Named);
                let all = semantic_children(node, ChildMode::All);
                assert_eq!(
                    named,
                    raw.into_iter()
                        .filter(|n| !n.is_extra())
                        .collect::<Vec<_>>()
                );
                assert!(all.len() > named.len());
                assert!(all.iter().any(|n| n.kind() == ","));
                assert!(all
                    .windows(2)
                    .all(|p| p[0].start_byte() <= p[1].start_byte()));
                found = true;
            }
            pending.extend(raw_children(node));
        }
        assert!(found, "{suffix}");
    }
}

fn raw_children(node: tree_sitter::Node) -> Vec<tree_sitter::Node> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

#[test]
fn extractor_comment_extras_ac_1_error_fallback() {
    for (suffix, source) in [
        ("cs", "using W = /*c*/ ;"),
        ("ts", "f(/*c*/ , @)"),
        ("rs", "fn f(){ f(/*c*/ @); }"),
    ] {
        let tree = parsed(source, suffix);
        assert!(tree.root_node().has_error(), "{source}");
        let mut pending = vec![tree.root_node()];
        let mut found = false;
        while let Some(node) = pending.pop() {
            let all = raw_children(node);
            if node.has_error() {
                assert_eq!(
                    semantic_children(node, ChildMode::Named),
                    named_children(node)
                );
                assert_eq!(semantic_children(node, ChildMode::All), all);
                found |= all.iter().any(|n| n.is_extra());
            }
            pending.extend(all);
        }
        assert!(found, "{source}");
    }
}

#[test]
fn cold_map_extraction_ac1_indexed_children_visit_only_the_required_prefix() {
    for (suffix, source) in [
        ("cs", "class C { void M() { F(/*a*/1, 2, 3, 4); } }"),
        ("cs", "class C { void M() { F(/*a*/1, @, 3); } }"),
        ("ts", "f(/*a*/a, b, c);"),
        ("rs", "fn f(){ g(/*a*/1, 2, 3); }"),
    ] {
        let tree = parsed(source, suffix);
        let mut pending = vec![tree.root_node()];
        while let Some(node) = pending.pop() {
            for mode in [ChildMode::Named, ChildMode::All] {
                let raw = match mode {
                    ChildMode::Named => named_children(node),
                    ChildMode::All => raw_children(node),
                };
                let semantic = semantic_children(node, mode);
                for index in [0, 1, semantic.len()] {
                    let expected = semantic.get(index).copied();
                    let visits = expected.map_or(raw.len(), |selected| {
                        raw.iter().position(|child| *child == selected).unwrap() + 1
                    });
                    SEMANTIC_CHILD_VISITS.with(|count| count.set(0));
                    assert_eq!(semantic_child(node, index, mode), expected);
                    assert_eq!(SEMANTIC_CHILD_VISITS.with(std::cell::Cell::get), visits);
                }
            }
            pending.extend(raw_children(node));
        }
    }
}
