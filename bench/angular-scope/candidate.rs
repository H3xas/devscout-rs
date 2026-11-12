use std::io::{self, BufRead};

fn node(node: tree_sitter::Node<'_>) -> serde_json::Value {
    let mut cursor = node.walk();
    let children: Vec<_> = node.children(&mut cursor).map(self::node).collect();
    serde_json::json!({
        "kind": node.kind(), "start": node.start_byte(), "end": node.end_byte(),
        "error": node.is_error(), "missing": node.is_missing(),
        "hasError": node.has_error(), "children": children,
    })
}

fn main() {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_angular_html::LANGUAGE.into())
        .unwrap();
    for line in io::stdin().lock().lines() {
        let value: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
        let tree = parser
            .parse(value["source"].as_str().unwrap(), None)
            .unwrap();
        println!(
            "{}",
            serde_json::json!({"id": value["id"], "grammar": node(tree.root_node())})
        );
    }
}
