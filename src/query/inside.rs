// Whether `read` hides an inbound row because its reference lies inside the
// declaration `read` prints. A graph that carries the `inside` marker decides
// by the marker; an older graph keeps the line rule until the next `map`
// rebuilds it.

use super::refs_tables::edge_loc;
use crate::graph::{Def, Edge, Inside, InsideLevel};

/// Whether `edge`, an inbound edge of `def`, lies inside `def`'s own
/// declaration. `marked` says whether the graph carries the marker.
pub(super) fn inside_declaration(def: &Def, edge: &Edge, marked: bool) -> bool {
    if marked {
        return match edge.inside().and_then(Inside::level) {
            Some(InsideLevel::Target) => true,
            // A reference inside the enum but outside the member is inside
            // `read E` and outside `read E.Member`.
            Some(InsideLevel::Enum) => def.kind == "enum",
            None => false,
        };
    }
    let (file, line) = edge_loc(edge);
    def.end_line >= def.line && file == def.file && (def.line..=def.end_line).contains(&line)
}
