use tree_sitter::Node;

use super::text::{comment_extra, text};

struct Token {
    text: String,
    operator: bool,
}

pub(super) fn renderable(node: Node) -> bool {
    if node.has_error() || node.is_missing() {
        return false;
    }
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        if node.kind().starts_with("preproc") {
            return false;
        }
        if protected(node) || comment_extra(node) {
            continue;
        }
        let mut cursor = node.walk();
        pending.extend(node.children(&mut cursor));
    }
    true
}

pub(super) fn canonical_display(node: Node, src: &[u8]) -> String {
    if !renderable(node) {
        return text(node, src);
    }
    let mut pending = vec![node];
    let mut tokens = Vec::new();
    while let Some(node) = pending.pop() {
        if comment_extra(node) {
            continue;
        }
        if protected(node) || node.child_count() == 0 {
            let piece = text(node, src);
            let parent = node.parent().map(|p| p.kind()).unwrap_or_default();
            tokens.push(Token {
                operator: operator(node, &piece, parent),
                text: piece,
            });
            continue;
        }
        let mut cursor = node.walk();
        let children: Vec<_> = node.children(&mut cursor).collect();
        pending.extend(children.into_iter().rev());
    }
    let mut output = String::new();
    let mut previous: Option<&Token> = None;
    for token in &tokens {
        if let Some(prev) = previous {
            let word_boundary = prev.text.chars().last().is_some_and(word)
                && token.text.chars().next().is_some_and(word);
            let separator = matches!(prev.text.as_str(), "," | ";");
            if !matches!(token.text.as_str(), "," | ";")
                && (word_boundary || separator || prev.operator || token.operator)
            {
                output.push(' ');
            }
        }
        output.push_str(&token.text);
        previous = Some(token);
    }
    output
}

pub(super) fn canonical_call_surrogate(node: Node, src: &[u8]) -> String {
    canonical_display(node, src)
}

fn word(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '@' | '$')
}

pub(super) fn protected(node: Node) -> bool {
    let kind = node.kind();
    kind.contains("string")
        || kind.contains("literal")
        || kind.contains("template")
        || kind.contains("identifier")
        || matches!(kind, "lifetime" | "escape_sequence")
}

fn operator(node: Node, token: &str, parent: &str) -> bool {
    let infix = parent.contains("binary")
        || parent.contains("assignment")
        || matches!(
            parent,
            "as_expression"
                | "is_expression"
                | "is_pattern_expression"
                | "type_cast_expression"
                | "and_pattern"
                | "or_pattern"
        );
    if infix
        && node
            .parent()
            .and_then(|p| p.child_by_field_name("operator"))
            == Some(node)
    {
        return true;
    }
    let expression = infix
        || matches!(parent, "conditional_expression" | "ternary_expression")
        || parent.contains("lambda")
        || parent.contains("arrow");
    expression
        && matches!(
            token,
            "+" | "-"
                | "*"
                | "/"
                | "%"
                | "="
                | "=="
                | "!="
                | "<"
                | ">"
                | "<="
                | ">="
                | "&&"
                | "||"
                | "&"
                | "|"
                | "^"
                | "??"
                | "?"
                | ":"
                | "=>"
                | "+="
                | "-="
                | "as"
                | "is"
                | "instanceof"
                | "in"
        )
}
