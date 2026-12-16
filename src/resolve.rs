// The resolution ladder, including ambiguous marking: `build_def_index`,
// `resolve_ref`, `collect_global_usings_by_unit`, `capped_candidates`,
// `resolve_graph`.
// Pure: no file I/O, no tree-sitter -- the only I/O this module performs is the
// single `git rev-parse HEAD` shell-out inside `resolve_graph`, delegated to
// `manifest::git_head`, and the emission record `provenance` writes when
// `SCOUT_EDGE_PROVENANCE` names a path, which no resolution ever reads.
// Artifact load/save and the fragments cache live in `graph.rs`.
//
// Ladder rules (see `resolve_ref`'s doc comment for the exact order):
//   0b. The enclosing TYPE chain, innermost first, for bare references.
//   1. Exact qualified name, tried at every ENCLOSING namespace prefix,
//      innermost first, only for dotted references. A dotted reference the
//      exact step misses gets two further chances and never reaches steps
//      2-4: steps 1a/1b (an alias at its head rewritten to the alias target
//      when the bare-name lookup for the head meets the alias first, then
//      the nested reading of that expanded text, then only a def whose full
//      path ends with the written text, or a
//      nested def inside the inheritance closure of the type the qualifier
//      names), and then step 1.5.
//   1.5 A dotted qualifier walked through NESTED types: the shortest head
//      that names a type, then one exact `{id}+{segment}` lookup per
//      remaining segment. Skipped when the extractor vouches that the
//      qualifier is an instance. A dotted reference this step cannot answer
//      either finishes External rather than falling into steps 2-4.
//   2-3. One namespace level at a time: the reference site's namespace and
//      every ancestor of it, innermost first, ending with the global
//      namespace. At each level a type declared there answers first, then
//      an alias (`using Foo = Some.Ns.Bar;`) declared at exactly that level
//      (its target by exact id, then by the nested reading below on the
//      target text, else a settled External the scored tier must not guess
//      for), then the plain usings declared
//      at exactly that level (one candidate resolves, two or more are
//      ambiguous), each using name itself tried at every enclosing-namespace
//      prefix. Compilation-unit directives and every `global using` in scope
//      belong to the global level, so they are tried last, a local alias
//      before a same-named global one; a directive declared in a namespace
//      block that does not enclose the site is never tried. With a project model, a level's type or a
//      using-imported candidate declared only in a project outside the site
//      project's `ProjectReference` closure is passed over at its level (step
//      4 may still answer with it).
//   4. Globally unique simple name.
//   A step that finds exactly one candidate resolves; two or more STOPS
//   there as ambiguous, never falling through looking for a tiebreaker.
//
// The enum-member asymmetry (the single most load-bearing invariant here):
// enum members ARE keyed in `qualified_name_to_def` (reachable by exact id,
// e.g. for uses-member resolution) but are EXCLUDED from `simple_name_to_defs`
// (the pool step 2/4's bare-name lookups draw from) -- see `build_def_index`.
// Losing this exclusion doesn't change any TYPE resolution that was already
// unambiguous via using/namespace/alias, but it does turn every type whose
// simple name collides with some unrelated enum's member name into a false
// ambiguous (or worse, a step-4 resolution picking the wrong one) purely
// because that enum happens to exist somewhere in the same build. The test
// `enum_member_does_not_collide_with_a_same_named_class_via_global_uniqueness`
// in `tests/ladder.rs` is a regression trap for exactly this: it fails loudly (ambiguous where
// it should resolve cleanly) if the exclusion is ever dropped.

mod argument_compatibility;
mod argument_types;
mod arity;
mod assembly;
mod bus;
mod bus_vocab;
mod delegate_shape;
mod descriptor_input;
mod dispatch;
mod edges;
mod explicit_overloads;
mod external_type_uses;
mod index;
mod ladder;
mod lambda_arity;
mod levels;
mod lookup_chain;
mod members;
mod overload_abstention;
mod own_member_calls;
mod private_members;
mod property_hop;
mod provenance;
mod reach;
mod receiver;
mod scope;
pub(crate) use assembly::resolve_graph_with_read;
pub use assembly::{resolve_graph, resolve_graph_with_model, resolve_graph_with_ts};
pub use index::{DefIndex, ExtCandidate, MemberLists, MethodOverloadParams};
pub(crate) use ladder::AMBIGUOUS_CAP;

#[cfg(test)]
mod tests;
