use serde::{Deserialize, Serialize};
use tree_sitter::Node;

/// A parser position: the zero-based row and byte column tree-sitter reports,
/// serialized as a two-integer array and ordered row first.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct Point(pub usize, pub usize);

impl Point {
    /// Where `node` starts.
    pub fn start_of(node: Node) -> Self {
        node.start_position().into()
    }

    /// Where `node` ends, one past its last byte.
    pub fn end_of(node: Node) -> Self {
        node.end_position().into()
    }

    /// The one-based line the point sits on.
    pub fn line(self) -> usize {
        self.0 + 1
    }
}

impl From<tree_sitter::Point> for Point {
    fn from(p: tree_sitter::Point) -> Self {
        Point(p.row, p.column)
    }
}

/// The span of a declaration, from its first byte up to, not including, its
/// end point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    /// The first point inside.
    pub start: Point,
    /// The first point after.
    pub end: Point,
}

impl Extent {
    /// Whether `p` lies inside the span.
    pub fn contains(self, p: Point) -> bool {
        self.start <= p && p < self.end
    }

    /// The extent two optional record points give, when both are present.
    pub fn from_points(start: Option<Point>, end: Option<Point>) -> Option<Self> {
        Some(Extent {
            start: start?,
            end: end?,
        })
    }
}
