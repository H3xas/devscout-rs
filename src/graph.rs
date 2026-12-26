// Artifact build/load, fragments cache, incremental reuse.
// Writes are atomic (tmp+rename); fragments cache keying is load-bearing --
// a mismatch makes reuse break silently.
//
// This module owns every serde struct for graph.json + the fragments-cache
// pair, plus their release-generation path resolution and build-identity admission,
// atomic I/O, and the cache-then-resolve-then-write orchestration
// (`rebuild_graph`). The pure resolution ladder that
// turns fragments into `defs`/`edges` lives in `resolve.rs` and returns the
// `Graph` value this module serializes -- see that module for the ladder
// itself.
//
// Schema notes (the on-disk format graph.json must keep):
//   - graph.json is compact JSON with NO indentation:
//     `{"key":value,...}`, no spaces. `serde_json::to_vec` (non-pretty)
//     matches this by default.
//   - Key order is insertion order, not sorted. Defs keep first-insertion
//     order (partial-class duplicates land in
//     `also_in`, not a second top-level entry) -- backed here by a
//     Vec<Def> + HashMap<id, index> pair (`build_def_index` in resolve.rs)
//     rather than a HashMap alone, which has no defined iteration order.
//   - `also_in` is omitted entirely (not `[]`) when a def has no additional
//     declaring sites -- `#[serde(skip_serializing_if = "Vec::is_empty")]`.
//   - `edges` are shape-heterogeneous by `kind`: inherits/uses-type/
//     uses-member share `{kind, from_file, from_line, to, to_file}`;
//     imports is `{kind, from_file, from_line, target}`; ambiguous is
//     `{kind, origin, from_file, from_line, raw, candidates,
//     candidate_count}`. Modeled as an internally-tagged enum
//     (`#[serde(tag = "kind")]`) -- serde always emits the tag field first,
//     matching every one of these shapes' field order.
//   - a `uses-member` edge appends three more keys AFTER that shared prefix,
//     in this exact order: `heuristic` (omitted when precise), `tier`, then
//     `member`. `tier` names WHICH guess tier emitted the row and is present
//     exactly when `heuristic` is; `member` names the member the reference
//     reads or calls and is written on EVERY uses-member edge, the precise
//     ones included -- it is the one fact the row never carried. Both are
//     omit-when-`None`, so the append-last rule every other added key follows
//     holds here too; the other two flagged kinds (inherits, uses-type) stay
//     exactly as they were.
//   - the nine inbound kinds (inherits, uses-type, uses-member, import, call,
//     jsx-use, dispatch, implements, overrides) append `inside` LAST, after
//     every other key of the kind, and only on a same-file edge whose
//     reference lies inside its target's own declaration: `"target"`, or
//     `"enum"` for an enum-member target whose reference lies inside the enum
//     but outside the member. An unmarked edge keeps its earlier bytes.
//   - `schema_version` is `GRAPH_SCHEMA_VERSION`, which the `tier`/`member`
//     append above moved to 2, which the `implements`/`overrides` edge
//     kinds moved to 3, and which the `inside` marker moved to 4.
//     `rebuild_graph`'s unchanged fast path reads
//     the first bytes of an existing graph.json and refuses to reuse one
//     written at an older version, so a stale artifact is rebuilt on the next
//     `map` even when not one fragment moved.
//   - `units` is the LAST key of the whole object, appended after `names`
//     and omitted entirely (not `[]`) when the repo declares no `.csproj` --
//     so a tree without one serializes byte-for-byte as it did before the
//     project model existed. Each row's own key order is fixed too: `id`,
//     `name`, then `refs` (omitted when the project references nothing) and
//     `test` (omitted when false). A unit's DIRECTORY is not persisted: it
//     is `id`'s parent, recomputed on read (`project::units_from_graph`),
//     and neither is per-file/per-def membership -- that is derived from the
//     unit list by `ProjectModel` rather than stored.
//   - `stats.edges_by_kind` has a FIXED key order (inherits, uses-type,
//     imports, uses-member, ctor-di, implements, overrides) -- not
//     alphabetical, not insertion order of first edge seen. A plain struct
//     with that declared field order reproduces it.
//   - `stats.ambiguous_pct` is `round(x*1000)/10`: a number that prints
//     WITHOUT a decimal point when whole (`20`, not `20.0`) and with
//     exactly one decimal digit otherwise (`33.3`). Rust's f64 Serialize
//     (ryu-backed) does not reproduce this -- see `Percent1` below, which
//     stores tenths as an integer and branches serialize_i64/serialize_f64
//     so whole values come out as bare integers, without needing serde_json's
//     `arbitrary_precision`/`raw_value` features (neither is enabled).
//   - fragments.json / fragments-index.json are objects keyed by
//     repo-relative path, in file-walk order (fragments-index.json is
//     rebuilt by iterating the same cache object fragments.json used).
//     A `HashMap` has no serialization order guarantee and `serde_json`'s
//     default `Map` (no `preserve_order` feature, which is off here) sorts
//     by key -- neither matches. `OrderedMap<V>` below hand-rolls
//     Serialize/Deserialize (using serde's own `SerializeMap` / `MapAccess`
//     traits, not a bespoke JSON writer) to preserve insertion order.
//   - `built_at_head` records `git -C <root> rev-parse HEAD` (`null` on any
//     failure incl. no commits yet). `manifest.rs` already owns that
//     (`manifest::git_head`) -- `resolve_graph` (resolve.rs) calls THAT, so
//     this module does not duplicate it.

mod argument_types;
mod artifact;
#[cfg(test)]
pub(crate) use artifact::take_graph_decodes;
mod cache;
mod call_shape_types;
mod compiler_facts;
mod containment;
mod def;
mod edge;
mod explicit_overloads;
mod fragment;
mod fragment_types;
mod imports;
mod inside;
mod lane;
mod messaging_types;
mod ordered;
mod paths;
mod rebuild;

pub use artifact::{
    read_graph, ExternalTypeUse, Graph, GraphName, GraphUnit, Stats, GRAPH_SCHEMA_VERSION,
    INSIDE_MARKER_SCHEMA_VERSION,
};
pub(crate) use artifact::{
    read_graph_for_reuse, read_graph_observed, type_spelling, GraphEvidence,
};
// Test-only: production code writes these artifacts through `map`, never through
// a direct writer.
#[cfg(test)]
pub(crate) use artifact::write_graph;
#[cfg(test)]
pub(crate) use cache::read_fragment_pair;
pub use cache::{index_is_stale, read_fragments_index, FragMessaging, FragmentCacheEntry};
pub(crate) use cache::{read_fragment_pair_for_reuse, FragmentPair};
pub(crate) use cache::{read_fragments_messaging, superseded_cache_present, StrictCacheError};
#[cfg(test)]
pub(crate) use cache::{write_fragments_cache, write_fragments_index};
pub use call_shape_types::{FragDelegateSignature, FragLambdaShape};
pub use compiler_facts::{
    admit, admit_and_publish, compiler_facts_file_name, compiler_facts_json_path, expectations_for,
    locate_engine, read_compiler_facts, run_engine, AdmissionExpectations, AdmittedFacts,
    CompilationTally, Coverage, IncompleteUnit, Profile, PublishError, RefusalReason,
    COMPILER_FACTS_ARTIFACT_SCHEMA_VERSION, COMPILER_FACTS_CONTRACT_VERSION, COMPILER_FACTS_FORMAT,
    DEFAULT_OUTPUT_CAP, DEFAULT_TIMEOUT, EXPECTED_CONTEXT_SCHEMA_VERSION,
    EXPECTED_DEPENDENCY_FINGERPRINT, EXPECTED_ENGINE_REVISION, EXPECTED_PRODUCER_NAME,
    SCOUT_COMPILER_ENGINE,
};
#[cfg(test)]
pub(crate) use compiler_facts::{recompute_context_summary, CompilationRef};
pub(crate) use containment::mark_inside;
pub use def::{AlsoIn, Def};
pub use edge::{
    Candidate, Edge, EdgesByKind, HeuristicByTier, HeuristicTier, SemanticProvenance, SemanticStats,
};
pub use explicit_overloads::ExplicitMark;
pub use fragment::{fragment_from_extraction, markup_fragment, markup_fragment_text};
pub use fragment_types::{
    AnyFragment, FragArgType, FragDef, FragEnclosingCall, FragExtensionMethod, FragFact,
    FragHandlerRegistration, FragLambdaSlot, FragName, FragPublish, FragRef, FragRegistration,
    FragUsing, Fragment, HtmlFragment,
};
pub use imports::{
    imported_edges_json_path, parse_imported_edges, read_imported_edges, write_imported_edges,
    EdgeEnd, ImportRecord, ImportedEdges, Provenance, IMPORTED_EDGES_ARTIFACT_SCHEMA_VERSION,
    IMPORTED_EDGES_FORMAT, IMPORTED_EDGES_SCHEMA_VERSION, IMPORTED_EDGE_KINDS,
};
pub use inside::{BuildOnly, Inside, InsideLevel};
pub use lane::{LaneCompilations, LaneReason, LaneStats};
pub use ordered::{OrderedMap, Percent1};
pub(crate) use paths::atomic_write_json;
pub use paths::fragment_generation;
#[cfg(test)]
pub(crate) use paths::fragments_index_path;
pub(crate) use paths::{fragments_cache_path, superseded_cache_written_later};
pub use paths::{
    graph_json_path, project_units_path, rust_crates_path, transport_inputs_path, ts_inputs_path,
};
pub(crate) use rebuild::rebuild_with_pair;
pub use rebuild::{rebuild_graph, rebuild_graph_with_crates, GraphFile, RebuildOutcome};

#[cfg(test)]
mod tests;
