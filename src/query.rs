// refs/impact query support: enum-member union, `impact_walk`, and
// personalized PageRank. A `tests` block below pins the behavioral contract
// with fixture cases exercising every code path.
//
// Design notes:
//
// - **Two-phase index build.** The index cannot be built in one call that
//   also reads the graph and then hands back a struct borrowing that graph
//   -- the result would be self-referential. So the caller reads the graph
//   first with `graph::read_graph(root)`, which returns `None` when there is
//   no graph, letting the caller check the `Option` before proceeding, then
//   calls `load_graph_index(&graph, root)` here, which owns the manifest
//   join and the index build.
//
// - **Manifest corrupt-JSON fail-open.** A corrupt manifest.json surfaces as
//   `Err(ManifestError::InvalidJson)` from `manifest::read_manifest`.
//   Panicking through a query path for an operator-error edge case (a
//   hand-corrupted manifest) is worse than failing open, so
//   `load_graph_index` treats `Err(_)` the same as "no manifest" -- the same
//   fail-open-on-parse-error convention `graph::read_graph` follows. A
//   manifest present but missing its `entries` key is handled the same way.
//
// - **Insertion-order-preserving scratch structures.** Several of
//   `impact_walk`'s scratch maps/sets are NOT just membership/lookup
//   structures -- their insertion order is directly observable in the final
//   result: `Hit::symbols` feeds `top_symbols`'s first-3 truncation, and
//   `visited` key order feeds the `nodes` array handed to
//   `personalized_page_rank`, whose accumulation loop is float-addition over
//   that exact order -- not associative, so a different iteration order can
//   produce a bit-different (though not wrong) result.
//   `std::collections::{HashMap,HashSet}` make no iteration-order guarantee,
//   so this module has two tiny private order-preserving helpers,
//   `SeqSet`/`SeqMap` (a `Vec` plus an index `HashMap`, first insertion wins
//   the slot). They are pure algorithm scratch state, not artifact structs;
//   `graph::Def`/`Edge`/`Graph` are reused directly from `graph.rs`.
//
// - **`str::cmp` ordering.** Location sorts use plain Unicode-codepoint
//   `str::cmp` rather than locale-aware collation, the same accepted
//   trade-off documented at `resolve.rs`'s `capped_candidates`: the two
//   orderings coincide for every path/id shape this crate actually produces,
//   and diverge only in a pathological mix of leading case or a
//   `+`/`.`-adjacent tie -- flagged, not solved, no new ICU dependency.
//
// - **Result models.** `RefsModel`/`ImpactModel` (and their row/table
//   sub-types) are the typed surface `render.rs` consumes. Field names are
//   `snake_case` (e.g. `model.inbound.uses_type`). Nothing here is
//   `Serialize` -- `--json` output byte-shape is `cli.rs`'s job, not this
//   module's.
//
// Split by verb, plus the shared substrate the verbs sit on: `seq` (the
// order-preserving scratch structures), `source` (the one reader of source
// lines and its per-answer cache), `index` (`GraphIndex` and its
// loading, plus `def_files`/`def_sites`), `symbol_refs` (one symbol's
// immediate inbound/outbound edges), `symbol`
// (`resolve_symbol`'s ladder), and `rank` (personalized PageRank). The verbs
// themselves: `find`, `refs`/`refs_tables` (the row/table shaping `read`
// reuses), `read`, `coverage` (test coverage for a symbol -- named to avoid
// colliding with this module's own `tests`), and `impact` (plus `infra`, the
// hub-file name-pattern classification `impact` widens against). `dispatch`
// holds the `implements`/`overrides` plumbing `index.rs` and `refs.rs` both
// call into (index-build-time adjacency, the bare-member fallback's
// exact-match half) -- split out to keep those two files under this crate's
// per-file line budget, not a verb of its own. `occurrence` is the same
// kind of split: a query-time-only helper that tags two otherwise-identical
// rows of one inbound/outbound table with a stable position, called from
// `refs.rs` after ranking/capping and never touching the graph it reads.
// `bus` holds the `bus-hop` mirror of the dispatch plumbing
// (`record_bus_edge`, the provenance row `refs.rs` renders) -- `impact`'s
// own reach needs no code here at all, since `bus_hop` joining
// `inbound_walk_kinds` (`dispatch.rs`) is enough.
// `name_hint` is the same kind of split off `coverage`: the zero case's
// file-name observation, which reads the index but changes no row, count or
// outcome.
// Every public item keeps the path it had before the split via the
// `pub use`s below.

mod bus;
mod coverage;
mod dispatch;
mod find;
mod impact;
mod impact_seed;
mod impact_why;
mod imported;
mod index;
mod infra;
mod inside;
// `--json` rendering of every query model, moved here from `cli.rs` to keep
// that file under its size ratchet; `pub(crate)` so `cli.rs` can still call
// it as `query::json::...`.
pub(crate) mod json;
mod member;
mod name_hint;
mod next;
mod occurrence;
mod outcome;
mod pick;
mod rank;
mod read;
mod refs;
mod refs_member;
mod refs_outbound;
mod refs_tables;
mod seq;
mod shown_files;
mod source;
mod symbol;
mod symbol_refs;
mod test_path;
mod ts_edges;
mod why;

pub use bus::{BusDirection, BusHopRow};
pub use coverage::{build_tests_model, TestRow, TestVia, TestsModel, TestsResult};
pub use find::{
    declaration_row, file_inbound_counts, find_names, first_decl_line_by_file, name_tier,
    source_line,
};
pub use impact::{
    build_impact_model, impact_walk, BrakedFile, BrakedIface, BusOrigin, ImpactModel, ImpactResult,
    ImpactRow, ImpactWalkResult, KindLines, SeedKind, VisitedEntry, DEFAULT_HOPS,
    DEFAULT_IFACE_MAX_FANIN,
};
pub(crate) use impact_seed::declaration_named;
pub use impact_seed::{looks_like_file_path, resolve_impact_seed, SeedResolution};
pub use imported::{build_imported_section, ImportedRow, ImportedSection};
pub(crate) use index::load_graph_index_from;
pub use index::{
    def_files, def_sites, load_graph_index, load_graph_index_with, DefSite, GraphIndex,
    HeuristicEntry, InboundEntry, IndexOptions, OutboundEntry,
};
pub use infra::{is_infra_file, DEFAULT_HUB_MAX_INDEGREE};
pub use member::{
    exact_member_owner, qualified_member_owners, qualified_seed, resolve_member_seed,
    MemberCandidate, MemberSeedResolution,
};
pub use name_hint::{stem_matches, NameHintRow, NAME_HINT_REFERENCE_CAP};
pub use next::{find_next, impact_next, merge_suggestions, refs_next, tests_next, NextArgv};
pub use outcome::{Outcome, SCHEMA_VERSION};
pub use pick::{
    candidate_def, member_candidate_row, pick_impact, pick_read, pick_refs, pick_tests,
    type_candidate_row, type_candidates_in_refusal_order, PickedSeed,
};
pub(crate) use pick::{pick_read_in, pick_refs_in};
pub use rank::{personalized_page_rank, DEFAULT_DAMPING, DEFAULT_ITERATIONS};
pub(crate) use read::build_read_model_in;
pub use read::{build_read_model, ReadModel, ReadResult, ReadSpan};
pub use refs::{build_refs_model, InterfaceCallerGroup, RefsModel, RefsResult};
pub(crate) use refs::{build_refs_model_in, RefsLimits};
pub use refs_member::{MemberRefEntry, MemberRefs};
pub use refs_tables::{
    inbound_reference_counts, AmbiguousRow, AmbiguousTables, ImportRow, InboundRow, InboundTables,
    OutboundRow, OutboundTables, Table, TsTables, DEFAULT_CAP, INBOUND_CAP, OUTBOUND_CAP,
    SOURCE_MAX,
};
pub use seq::{SeqMap, SeqSet};
pub(crate) use shown_files::Format;
#[cfg(test)]
pub(crate) use source::READS as SOURCE_READS;
pub use source::{LineCache, CHANGED_SINCE_MAP};
pub use symbol::{resolve_symbol, Resolution};
pub use symbol_refs::{symbol_refs, SymbolRefs};
pub(crate) use test_path::test_via;
pub use ts_edges::TsKinds;
pub use why::Why;

#[cfg(test)]
mod tests;

pub(crate) mod reference_coverage;
