use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::content_key::ContentKeys;
use crate::graph;
use crate::index_coverage::IndexCoverage;
use crate::manifest;

use super::bus;
use super::dispatch;
use super::seq::push_ordered_unique;
use super::test_path;
use super::ts_edges::{self, TsKinds};

// ============================================================================
// GraphIndex -- the built query index.
// ============================================================================

#[derive(Debug, Clone, Default)]
/// Represents `InboundEntry`.
pub struct InboundEntry {
    /// The inherits value.
    pub inherits: Vec<usize>,
    /// The uses type value.
    pub uses_type: Vec<usize>,
    /// The uses member value.
    pub uses_member: Vec<usize>,
    /// `implements` edges naming this def as their target -- never
    /// heuristic, so `HeuristicEntry`'s own copy of this field is always
    /// empty.
    pub implements: Vec<usize>,
    /// `overrides` edges naming this def as their target, same rule.
    pub overrides: Vec<usize>,
    /// `bus-hop` edges naming this def as their handler (`to`).
    pub bus_hop: Vec<usize>,
    /// The TS-family edges naming this def (see [`TsKinds`]).
    pub ts: TsKinds,
}

/// The value shape of both `heuristic_inbound` and `heuristic_outbound_by_file`
/// (`inherits`/`uses-type`/`uses-member` -- note no `imports`: an imports edge
/// names a namespace string, never a def, so no tier can guess one).
/// Structurally identical to [`InboundEntry`], and deliberately the same type.
pub type HeuristicEntry = InboundEntry;

#[derive(Debug, Clone, Default)]
/// Represents `OutboundEntry`.
pub struct OutboundEntry {
    /// The inherits value.
    pub inherits: Vec<usize>,
    /// The uses type value.
    pub uses_type: Vec<usize>,
    /// The uses member value.
    pub uses_member: Vec<usize>,
    /// `implements` edges originating in this file -- never heuristic.
    pub implements: Vec<usize>,
    /// `overrides` edges originating in this file, same rule.
    pub overrides: Vec<usize>,
    /// `bus-hop` edges whose publish site sits in this file.
    pub bus_hop: Vec<usize>,
    /// The imports value.
    pub imports: Vec<usize>,
    /// The TS-family edges originating in this file (see [`TsKinds`]).
    pub ts: TsKinds,
}

/// The built query index over a `Graph`. `by_id`/`by_file`/`by_simple_name`/
/// `by_lower_name` store `graph.defs` indices rather than cloned `Def`s, so a
/// def is never copied into every bucket it is reachable from.
pub struct GraphIndex<'g> {
    /// The graph value.
    pub graph: &'g graph::Graph,
    /// The repository root every `file` in the graph is relative to. Held so a
    /// query can read the one source line a hit sits on; nothing else in this
    /// module touches the filesystem.
    pub root: std::path::PathBuf,
    /// Def id -> index into `graph.defs`.
    pub by_id: HashMap<String, usize>,
    /// File -> the def indices declared in it. The `Vec` preserves insertion
    /// order (defs-array order for a def's own file, then `also_in`
    /// cross-references in defs-array order) -- `impact_walk`'s next-frontier
    /// expansion iterates this in order, one of the order-sensitive paths
    /// documented in the module header.
    pub by_file: HashMap<String, Vec<usize>>,
    /// Exact name -> def indices, insertion order = `graph.defs` array order.
    pub by_simple_name: HashMap<String, Vec<usize>>,
    /// Lowercased name -> def indices.
    pub by_lower_name: HashMap<String, Vec<usize>>,
    /// Def id -> its inbound edges by kind (inherits/uses-type/uses-member).
    pub inbound: HashMap<String, InboundEntry>,
    /// File -> its outbound edges by kind (inherits/uses-type/uses-member/imports).
    pub outbound_by_file: HashMap<String, OutboundEntry>,
    /// Candidate def id -> the ambiguous edges naming it as a candidate.
    pub ambiguous_by_candidate: HashMap<String, Vec<usize>>,
    /// Source file -> the ambiguous edges originating in it.
    pub ambiguous_by_file: HashMap<String, Vec<usize>>,
    /// Def id -> its inbound HEURISTIC edges by kind. Heuristic edges live in
    /// their own adjacency, never mixed into the precise one, so every consumer
    /// (the impact walk's frontier, the refs tables, `PageRank`'s edge set) reads
    /// only precise edges unless it asks for guesses by name. Mixing them in
    /// and filtering later is the shape that eventually leaks a guess into a
    /// fact -- a filter forgotten in one call site is silent.
    pub heuristic_inbound: HashMap<String, HeuristicEntry>,
    /// File -> its outbound HEURISTIC edges (same three-kind shape).
    pub heuristic_outbound_by_file: HashMap<String, HeuristicEntry>,
    /// File -> the defs declared in it that carry non-empty `test_methods`. A
    /// file is a TEST file here because a type declared in it carries an
    /// attribute a runner discovers, never because of what it is called. Every
    /// declaring site counts (`def.file` plus each `also_in`), and the per-def
    /// file dedup keeps two partial blocks in ONE file from listing that def
    /// twice. Holds `graph.defs` indices, same convention as the buckets above.
    pub test_defs_by_file: HashMap<String, Vec<usize>>,
    /// Files present in the graph but absent from the manifest.
    pub flagged_files: HashSet<String>,
    /// Whether a manifest was found and parsed.
    pub manifest_present: bool,
    /// Implementor def id -> every `ctor-di` edge the resolver confirmed
    /// resolves TO it. Only an edge carrying a `to` is indexed here --
    /// ambiguous/infra/unresolved edges never do, so an infra leaf like
    /// `ILogger<T>` can never enter this map by construction.
    pub ctor_di_by_to: HashMap<String, Vec<usize>>,
    /// Injected-type BARE NAME -> the number of DISTINCT CONSTRUCTOR SITES
    /// (`from_file` + `from_line`) that inject it. A `ctor-param` ref carries
    /// its constructor's line, so every parameter of one constructor shares one
    /// site; two classes in one file still count twice. This is the graph's
    /// proxy for "distinct consuming classes". Every ctor-di edge counts,
    /// whatever its resolution: how widely a contract is injected is a fact
    /// about the contract, not about whether an implementor was confirmed.
    pub ctor_di_fanin: HashMap<String, usize>,
    /// The repo's `.csproj` project model, rebuilt from `graph.units` --
    /// `None` when the graph carries none, which is every repo that declares
    /// no project and every graph written before `units` existed. Owned
    /// rather than borrowed: `ProjectModel` holds the derived directory map
    /// and reference closure, neither of which is persisted.
    pub project: Option<crate::project::ProjectModel>,
    /// File -> the number of DISTINCT OTHER FILES that reference it through a
    /// `direct` (inherits/uses-type/uses-member) or heuristic edge, or any
    /// other kind the walk crosses (dispatch, bus-hop and the admitted TS
    /// kinds). The file-level mirror of `ctor_di_fanin`, over the edges
    /// responsible for the reach a fan-in brake cannot see. Distinct REFERRING
    /// FILES, not distinct edges: one neighbour naming a hub fifty times is
    /// still one neighbour. A file's references to ITSELF are excluded -- a
    /// file is never its own dependant.
    pub hub_indegree: HashMap<String, usize>,
    /// The content key of every mapped file, from the same manifest read. An
    /// answer's [`super::LineCache`] compares the bytes it reads with them.
    pub(crate) content_keys: Arc<ContentKeys>,
    /// What the last `map` left out, from the same manifest read.
    pub(crate) coverage: IndexCoverage,
}

impl<'g> GraphIndex<'g> {
    /// Look up a def by id, e.g. for rendering an ambiguous candidate's
    /// `{file, line, kind}`. Spelled as a method so callers don't reach through
    /// `by_id` plus index arithmetic themselves.
    pub fn def(&self, id: &str) -> Option<&graph::Def> {
        self.by_id.get(id).map(|&i| &self.graph.defs[i])
    }

    /// Whether `file` counts as a TEST file for `tests`/`impact`: an
    /// attribute-vouched def is declared in it (`test_defs_by_file`), the
    /// project model places it inside a unit marked `test`, or it is a
    /// TypeScript or JavaScript file named as a test (see `test_path`). The project vouch
    /// fires even for a file that declares no attributed test method at all --
    /// a harness or fixture file living in a test project is still part of
    /// what a symbol's tests touch -- and fails open exactly like the rest of
    /// the project model: with no model at all, or a file no discovered
    /// project owns, that half answers `false`.
    pub fn is_test_file(&self, file: &str) -> bool {
        test_path::test_via(self, file).is_some()
    }
}

pub(super) fn note_file(
    flagged: &mut HashSet<String>,
    manifest_paths: Option<&HashSet<String>>,
    file: &str,
) {
    if let Some(paths) = manifest_paths {
        if !file.is_empty() && !paths.contains(file) {
            flagged.insert(file.to_string());
        }
    }
}

/// What the caller wants left OUT of the index it is asking for.
///
/// The one knob is `include_guesses`, and it is spent HERE rather than at each
/// render site on purpose: a filter applied while the adjacency is built cannot
/// be forgotten by the next consumer of that adjacency, which is the same
/// reasoning that keeps heuristic edges in their own buckets in the first place
/// (see [`GraphIndex::heuristic_inbound`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IndexOptions {
    /// Whether a scored-tier guess joins the heuristic adjacency at all.
    /// `false` (`--no-guess`) admits ONLY [`graph::HeuristicTier::Ext`] edges
    /// there: extension-method lookup is one of C#'s own rules, run over a
    /// recorded bucket and unverifiable only against an out-of-graph receiver,
    /// whereas the scored tier picked by name. An edge carrying no tier at all
    /// -- a graph written before schema 2 -- is treated as the weaker of the
    /// two and drops with the guesses.
    pub include_guesses: bool,
    /// Whether `implements`/`overrides` edges join `inbound`/
    /// `outbound_by_file` at all. `false` (`--no-dispatch`) admits neither
    /// kind into either adjacency, restoring the narrower pre-dispatch-edges
    /// answer on `refs`/`read`/`impact`/`tests` -- the same "filter at index
    /// build time" reasoning `include_guesses` already uses, applied to a
    /// kind that is never itself a guess.
    pub include_dispatch: bool,
    /// Whether `bus-hop` edges join the adjacency at all -- `false`
    /// (`--no-bus`) admits none, the same terms `include_dispatch` states.
    pub include_bus: bool,
}

impl Default for IndexOptions {
    /// Guesses, dispatch and bus-hop edges are IN by default: every caller
    /// that does not ask asked for the whole index, and a default that
    /// quietly narrowed the answer would change what `refs` means without
    /// anyone typing a flag.
    fn default() -> Self {
        IndexOptions {
            include_guesses: true,
            include_dispatch: true,
            include_bus: true,
        }
    }
}

/// Build the query index, phase two of the two-phase build (see module
/// header). `graph` is what the caller got back from `graph::read_graph(root)`;
/// `root` is used here only for the manifest join.
pub fn load_graph_index<'g>(graph: &'g graph::Graph, root: &Path) -> GraphIndex<'g> {
    load_graph_index_with(graph, root, IndexOptions::default())
}

/// [`load_graph_index`] with the caller's own [`IndexOptions`]. Everything is
/// built the same way either way; `opts` only decides which heuristic edges earn
/// a place in the heuristic adjacency.
pub fn load_graph_index_with<'g>(
    graph: &'g graph::Graph,
    root: &Path,
    opts: IndexOptions,
) -> GraphIndex<'g> {
    // A corrupt manifest.json fails open, see the module header.
    let manifest = manifest::read_manifest(root).ok().flatten();
    load_graph_index_from(graph, root, opts, manifest.as_ref())
}

/// [`load_graph_index_with`] over a manifest that the caller already read. One
/// pass over the definitions and one over the edges fill every table.
pub(crate) fn load_graph_index_from<'g>(
    graph: &'g graph::Graph,
    root: &Path,
    opts: IndexOptions,
    manifest: Option<&manifest::Value>,
) -> GraphIndex<'g> {
    let manifest = manifest.filter(|value| manifest::has_current_paths(value));
    let mut tables = Tables {
        manifest_paths: manifest.and_then(|m| {
            m.get("entries")
                .and_then(|e| e.as_object())
                .map(|entries| entries.iter().map(|(k, _)| k.clone()).collect())
        }),
        by_id: HashMap::with_capacity(graph.defs.len()),
        ..Tables::default()
    };
    for (i, d) in graph.defs.iter().enumerate() {
        tables.add_def(i, d);
    }
    for (i, e) in graph.edges.iter().enumerate() {
        tables.add_edge(i, e, opts);
    }

    GraphIndex {
        graph,
        root: root.to_path_buf(),
        by_id: tables.by_id,
        by_file: tables.by_file,
        by_simple_name: tables.by_simple_name,
        by_lower_name: tables.by_lower_name,
        inbound: tables.inbound,
        outbound_by_file: tables.outbound_by_file,
        ambiguous_by_candidate: tables.ambiguous_by_candidate,
        ambiguous_by_file: tables.ambiguous_by_file,
        heuristic_inbound: tables.heuristic_inbound,
        heuristic_outbound_by_file: tables.heuristic_outbound_by_file,
        test_defs_by_file: tables.test_defs_by_file,
        flagged_files: tables.flagged_files,
        manifest_present: manifest.is_some(),
        ctor_di_by_to: tables.ctor_di_by_to,
        project: if graph.units.is_empty() {
            None
        } else {
            Some(crate::project::ProjectModel::from_units(
                crate::project::units_from_graph(&graph.units),
            ))
        },
        ctor_di_fanin: tables
            .ctor_di_sites_by_iface
            .into_iter()
            .map(|(name, sites)| (name, sites.len()))
            .collect(),
        hub_indegree: tables
            .hub_referrers_by_file
            .into_iter()
            .map(|(file, refs)| (file, refs.len()))
            .collect(),
        content_keys: Arc::new(manifest.map(ContentKeys::from_manifest).unwrap_or_default()),
        coverage: manifest
            .map(IndexCoverage::from_manifest)
            .unwrap_or_default(),
    }
}

// The tables that the definitions and the edges of one graph fill together.
#[derive(Default)]
struct Tables {
    manifest_paths: Option<HashSet<String>>,
    flagged_files: HashSet<String>,
    by_id: HashMap<String, usize>,
    by_file: HashMap<String, Vec<usize>>,
    by_simple_name: HashMap<String, Vec<usize>>,
    by_lower_name: HashMap<String, Vec<usize>>,
    test_defs_by_file: HashMap<String, Vec<usize>>,
    inbound: HashMap<String, InboundEntry>,
    outbound_by_file: HashMap<String, OutboundEntry>,
    ambiguous_by_candidate: HashMap<String, Vec<usize>>,
    ambiguous_by_file: HashMap<String, Vec<usize>>,
    heuristic_inbound: HashMap<String, HeuristicEntry>,
    heuristic_outbound_by_file: HashMap<String, HeuristicEntry>,
    ctor_di_by_to: HashMap<String, Vec<usize>>,
    ctor_di_sites_by_iface: HashMap<String, HashSet<(String, usize)>>,
    // File -> the distinct other files that reference it (see `hub_indegree`).
    hub_referrers_by_file: HashMap<String, HashSet<String>>,
}

impl Tables {
    fn note(&mut self, file: &str) {
        note_file(&mut self.flagged_files, self.manifest_paths.as_ref(), file);
    }

    // Notes both files of an edge and counts it for the hub brake.
    fn note_reference(&mut self, from_file: &str, to_file: &str) {
        dispatch::note_dispatch_files(
            &mut self.flagged_files,
            self.manifest_paths.as_ref(),
            &mut self.hub_referrers_by_file,
            from_file,
            to_file,
        );
    }

    fn add_def(&mut self, i: usize, d: &graph::Def) {
        self.by_id.insert(d.id.clone(), i);
        self.note(&d.file);
        push_ordered_unique(&mut self.by_file, &d.file, i);
        for also in &d.also_in {
            self.note(&also.file);
            push_ordered_unique(&mut self.by_file, &also.file, i);
        }
        if !d.test_methods.is_empty() {
            let mut files: Vec<&str> = vec![d.file.as_str()];
            for also in &d.also_in {
                if !files.contains(&also.file.as_str()) {
                    files.push(also.file.as_str());
                }
            }
            for file in files {
                self.test_defs_by_file
                    .entry(file.to_string())
                    .or_default()
                    .push(i);
            }
        }
        self.by_simple_name
            .entry(d.name.clone())
            .or_default()
            .push(i);
        self.by_lower_name
            .entry(d.name.to_lowercase())
            .or_default()
            .push(i);
    }

    fn add_edge(&mut self, i: usize, e: &graph::Edge, opts: IndexOptions) {
        match e {
            graph::Edge::Imports { from_file, .. } => {
                self.note(from_file);
                self.outbound_by_file
                    .entry(from_file.clone())
                    .or_default()
                    .imports
                    .push(i);
            }
            graph::Edge::Ambiguous {
                from_file,
                candidates,
                ..
            } => {
                self.note(from_file);
                self.ambiguous_by_file
                    .entry(from_file.clone())
                    .or_default()
                    .push(i);
                for c in candidates {
                    self.ambiguous_by_candidate
                        .entry(c.id.clone())
                        .or_default()
                        .push(i);
                }
            }
            graph::Edge::Inherits { .. }
            | graph::Edge::UsesType { .. }
            | graph::Edge::UsesMember { .. } => self.add_type_edge(i, e, opts),
            // `implements`/`overrides` join `inbound`/`outbound_by_file`
            // like `inherits` does, against the IMPLEMENTATION/`override`
            // type's own file and line -- gated by `include_dispatch`
            // (`--no-dispatch`) the same way a guess is gated by
            // `include_guesses`.
            graph::Edge::Implements {
                from_file,
                to,
                to_file,
                ..
            }
            | graph::Edge::Overrides {
                from_file,
                to,
                to_file,
                ..
            } => {
                self.note_reference(from_file, to_file);
                if opts.include_dispatch {
                    dispatch::record_dispatch_edge(
                        e,
                        i,
                        from_file,
                        to,
                        &mut self.outbound_by_file,
                        &mut self.inbound,
                    );
                }
            }
            // 'ctor-di' is deliberately NOT one of the kinds `refs`/`impact`
            // render, so it earns no `inbound`/`outbound_by_file` entry. It
            // DOES earn its own reverse index, keyed by the resolved
            // implementor, when it carries one.
            graph::Edge::CtorDi {
                from_file,
                from_line,
                iface,
                to,
                ..
            } => {
                // Fan-in counts EVERY ctor-di edge, resolved or not; only the
                // reverse index below is restricted to the ones carrying a
                // confirmed implementor.
                self.ctor_di_sites_by_iface
                    .entry(iface.clone())
                    .or_default()
                    .insert((from_file.clone(), *from_line));
                if let Some(to) = to {
                    self.ctor_di_by_to.entry(to.clone()).or_default().push(i);
                }
            }
            // Listed rather than caught by a wildcard so a future edge kind
            // still fails the exhaustiveness check.
            graph::Edge::Import { .. }
            | graph::Edge::Call { .. }
            | graph::Edge::JsxUse { .. }
            | graph::Edge::ValueUse { .. }
            | graph::Edge::Dispatch { .. } => {
                if let Some((from_file, to_file)) =
                    ts_edges::record_ts_edge(e, i, &mut self.inbound, &mut self.outbound_by_file)
                {
                    self.note_reference(from_file, to_file);
                }
            }
            // `bus-hop` joins the same way, keyed by the HANDLER (`to`)
            // inbound and the PUBLISH SITE's own file outbound.
            graph::Edge::BusHop {
                from_file,
                to,
                to_file,
                ..
            } => {
                if opts.include_bus {
                    self.note_reference(from_file, to_file);
                    bus::record_bus_edge(
                        i,
                        from_file,
                        to,
                        &mut self.outbound_by_file,
                        &mut self.inbound,
                    );
                }
            }
        }
    }

    // `inherits`, `uses-type` and `uses-member`: the three kinds that can be a
    // guess. The hub count comes BEFORE the heuristic split: the hub brake spans
    // both kinds on purpose, because a hub file is reached through whichever of
    // them the extractor happened to resolve.
    fn add_type_edge(&mut self, i: usize, e: &graph::Edge, opts: IndexOptions) {
        let (graph::Edge::Inherits {
            from_file,
            to,
            to_file,
            heuristic,
            ..
        }
        | graph::Edge::UsesType {
            from_file,
            to,
            to_file,
            heuristic,
            ..
        }
        | graph::Edge::UsesMember {
            from_file,
            to,
            to_file,
            heuristic,
            ..
        }) = e
        else {
            return;
        };
        self.note_reference(from_file, to_file);
        if *heuristic {
            // Under `--no-guess` only the extension tier earns a place, which
            // `uses-member` alone carries; every other guess is dropped from the
            // index here, so no consumer downstream has to remember to ask. It
            // is asked ONLY of an edge already known to be heuristic -- a
            // precise edge carries no tier and this would wrongly refuse it.
            if !opts.include_guesses && e.tier() != Some(graph::HeuristicTier::Ext) {
                return;
            }
            let out = self
                .heuristic_outbound_by_file
                .entry(from_file.clone())
                .or_default();
            let inbound = self.heuristic_inbound.entry(to.clone()).or_default();
            match e {
                graph::Edge::Inherits { .. } => {
                    out.inherits.push(i);
                    inbound.inherits.push(i);
                }
                graph::Edge::UsesType { .. } => {
                    out.uses_type.push(i);
                    inbound.uses_type.push(i);
                }
                _ => {
                    out.uses_member.push(i);
                    inbound.uses_member.push(i);
                }
            }
            return;
        }
        let out = self.outbound_by_file.entry(from_file.clone()).or_default();
        let inbound = self.inbound.entry(to.clone()).or_default();
        match e {
            graph::Edge::Inherits { .. } => {
                out.inherits.push(i);
                inbound.inherits.push(i);
            }
            graph::Edge::UsesType { .. } => {
                out.uses_type.push(i);
                inbound.uses_type.push(i);
            }
            _ => {
                out.uses_member.push(i);
                inbound.uses_member.push(i);
            }
        }
    }
}

// ============================================================================
// def_files / def_sites.
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
/// Represents `DefSite`.
pub struct DefSite {
    /// The file value.
    pub file: String,
    /// The line value.
    pub line: usize,
    /// Whether the file changed since the map, so the line is the recorded one.
    pub stale: bool,
}

/// The distinct files a def is declared in, deduped: a partial type's
/// `also_in` site can share a file with its primary declaration.
pub fn def_files(index: &GraphIndex, def_id: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if let Some(&i) = index.by_id.get(def_id) {
        let d = &index.graph.defs[i];
        if seen.insert(d.file.clone()) {
            out.push(d.file.clone());
        }
        for also in &d.also_in {
            if seen.insert(also.file.clone()) {
                out.push(also.file.clone());
            }
        }
    }
    out
}

/// Every declaring site of a def, NOT deduped (unlike [`def_files`]) -- each
/// site is its own row.
pub fn def_sites(index: &GraphIndex, def_id: &str) -> Vec<DefSite> {
    let mut out = Vec::new();
    if let Some(&i) = index.by_id.get(def_id) {
        let d = &index.graph.defs[i];
        out.push(DefSite {
            file: d.file.clone(),
            line: d.line,
            stale: false,
        });
        for also in &d.also_in {
            out.push(DefSite {
                file: also.file.clone(),
                line: also.line,
                stale: false,
            });
        }
    }
    out
}
