use std::path::Path;

use crate::extract::TsFragment;
use crate::graph::Graph;

use super::{resolve_ts_graph_in, TsResolution};

/// `read` is the resolution `map` read before its rebuild decision, so the
/// recorded inputs are of the bytes this resolution parses. `None` reads here.
pub(crate) fn extend_graph(
    root: &Path,
    fragments: &[(String, TsFragment)],
    read: Option<&TsResolution>,
    graph: &mut Graph,
) {
    if fragments.is_empty() {
        return;
    }
    let own;
    let read = match read {
        Some(read) => read,
        None => {
            own = TsResolution::read(root, fragments.iter().map(|(file, _)| file.as_str()));
            &own
        }
    };
    let ts = resolve_ts_graph_in(fragments, &read.alias, &read.config);
    graph.defs.extend(ts.defs);
    graph.names.extend(ts.names);
    graph.edges.extend(ts.edges);
    graph.stats.def_count = graph.defs.len();
    graph.stats.edges_by_kind.import = Some(ts.edges_by_kind.import);
    graph.stats.edges_by_kind.call = Some(ts.edges_by_kind.call);
    graph.stats.edges_by_kind.jsx_use = Some(ts.edges_by_kind.jsx_use);
    graph.stats.edges_by_kind.value_use = Some(ts.edges_by_kind.value_use);
    graph.stats.edges_by_kind.dispatch = Some(ts.edges_by_kind.dispatch);
    graph.stats.ts = Some(ts.stats);
    graph.unresolved_imports = ts.unresolved_imports;
}
