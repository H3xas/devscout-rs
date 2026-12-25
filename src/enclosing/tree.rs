//! The piece tree every grammar's collector builds: one piece per level of a
//! qualified name, and the answer drawn from it for one line.
//!
//! A piece is either a listed declaration -- a row, with a kind word -- or a
//! name that only qualifies the rows below it, such as a C# namespace or the
//! binding of an object literal. Qualifiers take part in the qualified name
//! and in `depth` not at all.

use tree_sitter::Node;

use super::{Answer, Row};

/// One level of a qualified name.
struct Piece {
    parent: Option<usize>,
    kind: Option<&'static str>,
    name: String,
    start_row: usize,
    end_row: usize,
    start_byte: usize,
}

/// Collects one file's pieces and turns them into an answer.
pub(super) struct Builder {
    pieces: Vec<Piece>,
    separator: &'static str,
}

impl Builder {
    pub(super) fn new(separator: &'static str) -> Self {
        Builder {
            pieces: Vec::new(),
            separator,
        }
    }

    /// Adds one piece over an already measured span of rows, both 0-based and
    /// inclusive.
    pub(super) fn add(
        &mut self,
        parent: Option<usize>,
        kind: Option<&'static str>,
        name: String,
        (start_row, end_row): (usize, usize),
        start_byte: usize,
    ) -> usize {
        self.pieces.push(Piece {
            parent,
            kind,
            name,
            start_row,
            end_row,
            start_byte,
        });
        self.pieces.len() - 1
    }

    /// Adds one piece over a node's own span. `start_row` moves the start up
    /// for a decorator or attribute the grammar leaves outside the node, and
    /// the end never moves: nothing sits after a declaration that belongs to
    /// it except a closing brace the node already holds.
    pub(super) fn add_node(
        &mut self,
        parent: Option<usize>,
        kind: Option<&'static str>,
        name: String,
        node: Node,
        start_row: Option<usize>,
    ) -> usize {
        let (start, end) = span_of(node);
        self.add(
            parent,
            kind,
            name,
            (start_row.unwrap_or(start), end),
            node.start_byte(),
        )
    }

    /// The answer for a 1-based `line`.
    pub(super) fn finish(self, line: usize, parse_errors: bool) -> Answer {
        let held: Vec<bool> = self
            .pieces
            .iter()
            .map(|piece| {
                piece.kind.is_some() && piece.start_row < line && line <= piece.end_row + 1
            })
            .collect();
        let mut listed: Vec<(usize, usize)> = Vec::new();
        for (index, piece) in self.pieces.iter().enumerate() {
            if !held[index] {
                continue;
            }
            let mut depth = 0;
            let mut cursor = piece.parent;
            while let Some(up) = cursor {
                if held[up] {
                    depth += 1;
                }
                cursor = self.pieces[up].parent;
            }
            listed.push((index, depth));
        }
        listed.sort_by(|a, b| {
            b.1.cmp(&a.1).then(
                self.pieces[a.0]
                    .start_byte
                    .cmp(&self.pieces[b.0].start_byte),
            )
        });
        let rows = listed
            .into_iter()
            .map(|(index, depth)| Row {
                kind: self.pieces[index].kind.unwrap_or_default(),
                name: self.qualified_name(index),
                start_line: self.pieces[index].start_row + 1,
                end_line: self.pieces[index].end_row + 1,
                depth,
            })
            .collect();
        Answer { rows, parse_errors }
    }

    // Outermost qualifier first, so the name reads the way the seed spellings
    // `read` accepts read.
    fn qualified_name(&self, index: usize) -> String {
        let mut names: Vec<&str> = Vec::new();
        let mut cursor = Some(index);
        while let Some(at) = cursor {
            let piece = &self.pieces[at];
            names.push(&piece.name);
            cursor = piece.parent;
        }
        names.reverse();
        names.join(self.separator)
    }
}

/// A node's rows, 0-based and inclusive. A node's end position is the point
/// after its last character, so an end at column 0 belongs to the row before
/// it.
pub(super) fn span_of(node: Node) -> (usize, usize) {
    let start = node.start_position().row;
    let end = node.end_position();
    let end_row = if end.column == 0 && end.row > start {
        end.row - 1
    } else {
        end.row
    };
    (start, end_row)
}

/// Comments between decorators belong to the attachment run, but cannot
/// extend its start. Unnamed punctuation still separates declarations.
pub(super) fn joined_start(node: Node, kinds: &[&str]) -> Option<usize> {
    let mut start = None;
    let mut cursor = node.prev_sibling();
    while let Some(sibling) = cursor {
        if kinds.contains(&sibling.kind()) {
            start = Some(sibling.start_position().row);
        } else if sibling.kind() != "comment" {
            break;
        }
        cursor = sibling.prev_sibling();
    }
    start
}

/// The first attribute row of the unbroken run of attributes and comments
/// before `node`. A comment before that first attribute stays outside, so a
/// doc comment never joins the span.
pub(super) fn attribute_start(node: Node) -> Option<usize> {
    let mut start = None;
    let mut cursor = node.prev_named_sibling();
    while let Some(sibling) = cursor {
        match sibling.kind() {
            "attribute_item" => start = Some(sibling.start_position().row),
            "line_comment" | "block_comment" => {}
            _ => break,
        }
        cursor = sibling.prev_named_sibling();
    }
    start
}

/// A node's named children, in source order.
pub(super) fn named_children(node: Node) -> Vec<Node> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

/// A node's text, read out of the UTF-16 buffer the grammar parsed.
pub(super) fn text(node: Node, src: &[u8]) -> String {
    crate::parse::node_text(node, src)
}

/// A node's source text with each run of whitespace made one space, for a name
/// the grammar carries as a type rather than as an identifier.
pub(super) fn normalized_text(node: Node, src: &[u8]) -> String {
    text(node, src)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
