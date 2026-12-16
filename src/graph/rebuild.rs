use std::collections::HashMap;
use std::fs;
use std::io;
use std::io::Read;
use std::path::Path;

use crate::extract;

use super::artifact::{write_graph, Graph, GRAPH_SCHEMA_VERSION};
use super::cache::{
    read_fragment_pair, write_fragments_cache, write_fragments_index, FragmentCacheEntry,
    FragmentPair,
};
use super::fragment_types::{AnyFragment, Fragment, HtmlFragment};
use super::lane::LaneStats;
use super::ordered::OrderedMap;
use super::paths::{
    atomic_write_json, graph_json_path, project_units_path, remove_superseded_caches,
    rust_crates_path,
};

// ---------------------------------------------------------------------------
// `devscout map`'s cache-then-resolve-then-write cycle.
// ---------------------------------------------------------------------------

/// One file that contributes a graph fragment: C# (defs, refs, member names),
/// markup (`x:Class`/`x:Name`, `.resw` keys -- names only), TS/JS
/// (imports, exported declarations, call/JSX/dispatch references), Rust
/// (items with spans) or an `.html` template (reads).
#[derive(Debug, Clone)]
pub struct GraphFile {
    /// The rel value.
    pub rel: String,
    /// The mtime value.
    pub mtime: i64,
}

#[derive(Debug)]
/// Represents `RebuildOutcome`.
pub enum RebuildOutcome {
    /// Represents `NotRebuilt`.
    NotRebuilt,
    /// Represents `Rebuilt`.
    Rebuilt(Graph),
}

impl RebuildOutcome {
    /// The rebuilt graph's `stats.lane` record; `None` when nothing was
    /// rebuilt or the run owed no record.
    pub fn lane(&self) -> Option<&LaneStats> {
        match self {
            RebuildOutcome::Rebuilt(graph) => graph.stats.lane.as_ref(),
            RebuildOutcome::NotRebuilt => None,
        }
    }
}

/// Whether the graph.json already on disk was written at the CURRENT schema
/// version. Reads the first 64 bytes and compares the literal
/// `{"schema_version":N,` prefix rather than deserializing: `schema_version`
/// is the first key `Graph` serializes, the artifact can be tens of
/// megabytes, and this runs on the fast path whose whole point is not opening
/// it. Anything else -- an older version, an unreadable or truncated file --
/// answers false and costs a rebuild, which is the safe direction.
pub(crate) fn graph_schema_is_current(root: &Path) -> bool {
    let Ok(path) = graph_json_path(root) else {
        return false;
    };
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 64];
    let mut filled = 0;
    while filled < head.len() {
        match file.read(&mut head[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(_) => return false,
        }
    }
    head[..filled].starts_with(format!("{{\"schema_version\":{GRAPH_SCHEMA_VERSION},").as_bytes())
}

// Mirrors the model's units into the staleness sidecar. No model means the
// repo declares no `.csproj`, and then the file must NOT exist: an empty
// `[]` left behind would be indistinguishable from "no model" on the read
// side, and the sidecar's whole job is telling those two apart.
fn write_project_units(
    root: &Path,
    model: Option<&crate::project::ProjectModel>,
) -> io::Result<()> {
    match model {
        Some(m) => atomic_write_json(&project_units_path(root)?, &crate::project::graph_units(m)),
        None => {
            let path = project_units_path(root)?;
            match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e),
            }
        }
    }
}

// Mirrors the Cargo package model into its staleness sidecar, the same
// present-or-absent rule as `write_project_units`.
fn write_rust_crates(
    root: &Path,
    crates: Option<&crate::rsgraph::crates::RustCrates>,
) -> io::Result<()> {
    match crates {
        Some(c) => atomic_write_json(&rust_crates_path(root)?, c),
        None => match fs::remove_file(rust_crates_path(root)?) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        },
    }
}

/// `fresh_fragments`: fragments this run's extractor produced for files that
/// needed reparsing (the same set that got a fresh purpose signature in the
/// real `devscout map` flow -- `mapcmd::map_repo` assembles it). `changed`: from the
/// caller's own `indexIsStale`-equivalent check against `csFiles`, passed in
/// rather than recomputed so the unchanged path never opens any graph file.
/// `model`: the repo's discovered `.csproj` projects, or `None` when it
/// declares none -- serialized into `graph.units` and mirrored into the
/// `project_units_path` staleness sidecar. The caller is expected to have
/// already folded `project::sidecar_differs` into `changed`; this function
/// only writes the sidecar, it never decides on it. `lane`: this run's
/// enriched-lane decision, which supplies the layer resolution may use and
/// the `stats.lane` record written with the graph; the caller is expected to
/// have folded its `forces_rebuild` into `changed` as well.
///
/// # Errors
///
/// A rebuild returns `InvalidData` naming the source when a graph file has
/// neither a matching cached fragment nor a fresh fragment, before writing artifacts.
pub fn rebuild_graph(
    root: &Path,
    graph_files: &[GraphFile],
    fresh_fragments: &HashMap<String, AnyFragment>,
    changed: bool,
    model: Option<&crate::project::ProjectModel>,
    lane: Option<&crate::semantic::LaneDecision>,
) -> io::Result<RebuildOutcome> {
    rebuild_graph_with_crates(
        root,
        graph_files,
        fresh_fragments,
        changed,
        model,
        lane,
        None,
        None,
        None,
    )
}

/// `rebuild_graph` with the Cargo package model `map` discovered: Rust
/// paths resolve against its crate roots, and it is mirrored into the
/// `rust_crates_path` sidecar. `None` means no package is in scope.
///
/// `transport` is the run's transport inputs, mirrored into the
/// `transport_inputs_path` sidecar; `None` leaves that sidecar untouched and
/// assembles transport facts with no SDK usings and no settings files.
///
/// `ts` is the TypeScript resolution `map` read, which the rebuild resolves
/// from and mirrors into the `ts_inputs_path` sidecar; `None` reads it during
/// resolution and leaves that sidecar untouched.
///
/// # Errors
///
/// Like [`rebuild_graph`], rejects missing fragments before writing artifacts.
#[allow(
    clippy::too_many_arguments,
    reason = "the rebuild takes each independently discovered model `map` folded into `changed`"
)]
pub fn rebuild_graph_with_crates(
    root: &Path,
    graph_files: &[GraphFile],
    fresh_fragments: &HashMap<String, AnyFragment>,
    changed: bool,
    model: Option<&crate::project::ProjectModel>,
    lane: Option<&crate::semantic::LaneDecision>,
    crates: Option<&crate::rsgraph::crates::RustCrates>,
    transport: Option<&crate::transport::TransportInputs>,
    ts: Option<&crate::tsgraph::TsResolution>,
) -> io::Result<RebuildOutcome> {
    rebuild_with_pair(
        root,
        graph_files,
        fresh_fragments,
        changed,
        model,
        lane,
        crates,
        transport,
        ts,
        read_fragment_pair(root),
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "the admitted pair accompanies the independently discovered resolution inputs"
)]
pub(crate) fn rebuild_with_pair(
    root: &Path,
    graph_files: &[GraphFile],
    fresh_fragments: &HashMap<String, AnyFragment>,
    changed: bool,
    model: Option<&crate::project::ProjectModel>,
    lane: Option<&crate::semantic::LaneDecision>,
    crates: Option<&crate::rsgraph::crates::RustCrates>,
    transport: Option<&crate::transport::TransportInputs>,
    ts: Option<&crate::tsgraph::TsResolution>,
    pair: FragmentPair,
) -> io::Result<RebuildOutcome> {
    if pair.usable && !changed && graph_json_path(root)?.exists() && graph_schema_is_current(root) {
        return Ok(RebuildOutcome::NotRebuilt);
    }

    let cache = pair.cache;
    // Split at the door: the shapes share no field beyond `defs`, and letting
    // one resolver see another's names would resolve a C# type reference onto
    // a same-named TypeScript const. Rust fragments reach no resolver at all;
    // their items are projected after it. Built as separate vecs here rather
    // than one mixed vec split later so no fragment is cloned a third time on
    // the rebuild path.
    let mut merged_cs: Vec<(String, Fragment)> = Vec::new();
    let mut merged_ts: Vec<(String, extract::TsFragment)> = Vec::new();
    let mut merged_rs: Vec<(String, extract::RsFragment)> = Vec::new();
    let mut merged_html: Vec<(String, HtmlFragment)> = Vec::new();
    let mut new_cache: OrderedMap<FragmentCacheEntry> = OrderedMap::new();
    for f in graph_files {
        let fragment = match cache.get(&f.rel) {
            Some(entry) if entry.mtime == f.mtime => Some(entry.fragment.clone()),
            _ => fresh_fragments.get(&f.rel).cloned(),
        };
        let fragment = fragment.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("missing graph fragment for {}", f.rel),
            )
        })?;
        match &fragment {
            AnyFragment::Cs(c) => merged_cs.push((f.rel.clone(), c.clone())),
            AnyFragment::Ts(t) => merged_ts.push((f.rel.clone(), t.clone())),
            AnyFragment::Rs(r) => merged_rs.push((f.rel.clone(), r.clone())),
            AnyFragment::Html(h) => merged_html.push((f.rel.clone(), h.clone())),
        }
        new_cache.insert(
            f.rel.clone(),
            FragmentCacheEntry {
                mtime: f.mtime,
                fragment,
            },
        );
    }

    let mut graph = crate::resolve::resolve_graph_with_read(
        root,
        &merged_cs,
        &merged_ts,
        model,
        lane.and_then(crate::semantic::LaneDecision::layer),
        ts,
    );
    crate::tsgraph::append_templates(&merged_ts, &merged_html, &mut graph);
    crate::semantic::record_lane(lane, &mut graph.stats);
    crate::rsgraph::append_rust(&mut graph, &merged_rs);
    crate::rsgraph::append_rust_edges(&mut graph, &merged_rs, crates);
    super::mark_inside(&mut graph);
    let no_inputs = crate::transport::TransportInputs::default();
    graph.transport = crate::transport::assemble(
        root,
        &merged_cs,
        &graph,
        model,
        transport.unwrap_or(&no_inputs),
    );
    let any_site = merged_cs.iter().any(|(_, f)| !f.transport.is_empty());
    write_graph(root, &graph)?;
    crate::transport::write_sidecar(root, transport, any_site)?;
    write_project_units(root, model)?;
    write_rust_crates(root, crates)?;
    crate::tsgraph::write_sidecar(root, ts.map(|read| &read.inputs))?;
    write_fragments_cache(root, &new_cache)?;
    write_fragments_index(root, &new_cache)?;
    remove_superseded_caches(root);
    Ok(RebuildOutcome::Rebuilt(graph))
}
