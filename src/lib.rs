//! Library support for the `devscout` code-indexing CLI.
//!
//! The parsing and extraction modules turn source files into fragments, the
//! graph and resolution modules connect those fragments, and the query and
//! rendering modules produce command results. The remaining modules locate
//! repositories, persist artifacts, and implement CLI commands and hooks.
//! `ARCHITECTURE.md` at the repository root maps every module to its
//! responsibility and invariants and says where a change goes.

// Size and complexity gate shipped code only. The test modules below hold
// long table-driven functions on purpose, and a package lint table cannot
// exempt them.
#![cfg_attr(not(test), deny(clippy::too_many_lines, clippy::cognitive_complexity))]

/// The crate's one exclusive atomic writer for a computed temporary or backup
/// name beside its target.
mod atomic_file;
/// `devscout audit --semantic`: scores `uses-member` graph edges against a
/// Roslyn-derived oracle.
pub mod audit;
/// The message-bus names recognized before a repository has said anything
/// about itself, shared by the extraction and resolution layers.
pub mod bus_seed;
/// Command-line argument parsing and dispatch.
pub mod cli;
mod content_key;
/// The declarations whose span holds a file line, parsed from the bytes at
/// hand.
pub mod enclosing;
/// The process exit statuses every command returns.
pub mod exit;
/// The one reader of `SCOUT_EXPERIMENTAL`, the switch that turns Experimental
/// surfaces on.
pub mod experimental;
/// The versioned NDJSON export of one repository's whole fact set.
pub mod export;
/// C#, TypeScript and Rust declaration extraction, and C# and TypeScript
/// reference extraction.
pub mod extract;
/// Query-time index-freshness state for a programmatic (`--json`) consumer.
pub mod freshness;
mod git_command;
/// Persisted graph and fragment data structures.
pub mod graph;
/// Agent-hook input processing.
pub mod hookio;
mod index_coverage;
mod index_store;
/// Repository initialization commands.
pub mod initcmd;
/// The artifact file names and directory segments devscout writes.
pub mod layout;
/// Manifest persistence, search, and index-freshness checks.
pub mod manifest;
/// Repository mapping and incremental fragment-cache updates.
pub mod mapcmd;
/// XAML and XML markup declaration and reference extraction.
pub mod markup;
/// Angular template scanning: the component member reads of a template and
/// the sites it cannot bind.
pub mod ngtemplate;
/// Tree-sitter parsing and source-span collection.
pub mod parse;
/// C# conditional-compilation pre-pass: blanks the inactive arms of
/// `#if`/`#elif`/`#else`/`#endif` groups before the source is parsed.
pub mod preproc;
mod printable;
/// Hand-scanned csproj/Directory.Build.props project model: discovery,
/// project units, and reference closure.
pub mod project;
/// Graph queries and their result models.
pub mod query;
/// Text rendering for query results.
pub mod render;
/// Repository discovery and registry access.
pub mod repo;
/// Exact repository-relative source paths.
pub mod repo_path;
/// Resolution of extracted C# fragments into a graph.
pub mod resolve;
/// Projection of Rust fragments into graph definitions and names.
pub mod rsgraph;
/// Resolve-time consumption of admitted compiler facts: same-context
/// precedence, compiler-discovered-site projection, freshness, and
/// uncertainty mapping.
pub mod semantic;
/// SQLite-backed hook freshness and content stores.
pub mod store;
/// Symbol-name suggestions for unsuccessful queries.
pub mod suggest;
/// The fail-closed reader of the committed language support matrix.
pub mod support_matrix;
/// Query-verb telemetry: one JSON line per invocation under `SCOUT_TELEMETRY=1`.
pub mod telemetry;
/// The one environment-clean start a test uses for a Git process or the
/// devscout binary, and the one rule that claims a fresh test directory.
/// Test builds only, because no shipped path starts either.
#[cfg(test)]
mod test_process;
/// Unit cases of the shared directory claim rule.
#[cfg(test)]
mod test_process_tests;
/// MassTransit transport configuration facts, recognized through a closed
/// catalogue of package types.
pub mod transport;
/// The independent semantic-truth, profile, and falsification harness.
pub mod truth;
/// Resolution of extracted TypeScript fragments into a graph.
pub mod tsgraph;
/// The usage line each verb prints when its own arguments do not parse.
pub mod usage;
/// Source-tree walking and default file-purpose generation.
pub mod walk;

// Off every code path today: the crate feeds the grammar a UTF-16 view of
// source, so tree-sitter node offsets already arrive as UTF-16 and
// `parse::utf16_index` halves them instead of translating. Kept as a
// unit-tested helper for a future caller that has to cross a UTF-8 buffer back
// into that offset convention.
/// UTF-8 to UTF-16 source-offset conversion.
pub mod offsets;
