use serde::{Deserialize, Serialize};

use super::point::Point;

/// File-local binding evidence, independent of graph identifiers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TsLexical {
    /// Ordered program, callable and block frames.
    pub scopes: Vec<TsLexicalScope>,
    /// Value bindings, including non-definition blockers.
    pub bindings: Vec<TsLexicalBinding>,
    /// Canonical local paths, parallel to the fragment definitions.
    pub declarations: Vec<String>,
    #[serde(rename = "referenceBindings")]
    /// Selected binding keys, parallel to the fragment references.
    pub reference_bindings: Vec<Option<usize>>,
}

/// An ordered lexical frame; parents always precede their children.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TsLexicalScope {
    /// The enclosing frame key.
    pub parent: Option<usize>,
    /// The first point in the frame.
    #[serde(rename = "startAt")]
    pub start: Point,
    /// The first point after the frame.
    #[serde(rename = "endAt")]
    pub end: Point,
    /// Whether var declarations belong to this frame.
    pub callable: bool,
    /// Whether parser recovery prevents a reliable binding.
    pub uncertain: bool,
}

/// A value binding, including bindings that deliberately block resolution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TsLexicalBinding {
    /// The owning frame key.
    pub scope: usize,
    /// The written binding name.
    pub name: String,
    /// The unique target or explicit blocker.
    pub target: TsLexicalTarget,
}

/// Only a unique declaration or import supplies a runtime target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "key", rename_all = "kebab-case")]
pub enum TsLexicalTarget {
    /// A fragment declaration index.
    Declaration(usize),
    /// A program import binding.
    Import(String),
    /// No target may be inferred through this binding.
    Blocked,
}
