use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::extract::Point;

/// A value the graph build carries between passes and never writes.
///
/// It is skipped by serde, equal to every other value of its type and
/// printed without its content, so a graph built from parsed source still
/// equals, and debug-prints as, the same graph read back from disk or written
/// as a literal.
#[derive(Clone, Default)]
pub struct BuildOnly<T>(pub T);

impl<T> PartialEq for BuildOnly<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<T> std::fmt::Debug for BuildOnly<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BuildOnly")
    }
}

/// How far inside its target's own declaration an edge's reference lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InsideLevel {
    /// Inside the primary declaration of the edge target.
    Target,
    /// The target is an enum member, and the reference is inside the primary
    /// declaration of its enum but outside the member.
    Enum,
}

/// The `inside` key of the nine inbound edge kinds.
///
/// The key is written only on a marked edge, as the last key of its kind, so
/// an unmarked edge keeps the bytes it had before the key existed. A value
/// other than the two levels fails the read of the whole graph. While the
/// graph is built, the edge also holds the parser points of its references;
/// the containment pass reads them, sets the level and drops them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inside {
    level: Option<InsideLevel>,
    points: BuildOnly<Vec<Point>>,
}

impl Inside {
    /// An edge marked at `level`, as a graph read from disk carries it.
    pub fn marked(level: InsideLevel) -> Self {
        Inside {
            level: Some(level),
            points: BuildOnly::default(),
        }
    }

    /// An unmarked edge whose reference sits at `point`, when the extractor
    /// recorded one.
    pub fn at(point: Option<Point>) -> Self {
        Inside {
            level: None,
            points: BuildOnly(point.into_iter().collect()),
        }
    }

    /// The marked level, or `None` for a reference outside its target.
    pub fn level(&self) -> Option<InsideLevel> {
        self.level
    }

    /// Whether the key is absent from the serialized edge.
    pub fn is_unmarked(&self) -> bool {
        self.level.is_none()
    }

    /// The reference points the build holds for this edge.
    pub(crate) fn points(&self) -> &[Point] {
        &self.points.0
    }

    /// Takes the points of an identical edge the build drops, so a reference
    /// that only the dropped edge recorded still counts.
    pub(crate) fn absorb(&mut self, other: &Inside) {
        self.points.0.extend_from_slice(&other.points.0);
    }

    /// Sets the final level and drops the build-only points.
    pub(crate) fn settle(&mut self, level: Option<InsideLevel>) {
        self.level = level;
        self.points.0.clear();
    }
}

impl Serialize for Inside {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.level.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Inside {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        InsideLevel::deserialize(deserializer).map(Inside::marked)
    }
}
