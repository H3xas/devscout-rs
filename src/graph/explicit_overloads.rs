use serde::{Deserialize, Serialize};

/// One method name's explicit-overload mark, read from a fragment.
///
/// A well-formed mark is the ascending list of `methodParams` positions that
/// are explicit interface implementations. Any other value is kept verbatim
/// as [`ExplicitMark::Unreadable`] rather than failing the whole fragment, so
/// one damaged name cannot make a cache unreadable; the resolver's one
/// catch-all rule refuses it and the name then keeps the base behavior.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ExplicitMark {
    /// Ascending, 0-based positions in the named `methodParams` list.
    Positions(Vec<usize>),
    /// A value this build cannot read as positions.
    Unreadable(serde_json::Value),
}
