// Assemble devscout's `map`: walk -> parallel extract -> resolve -> artifacts,
// incremental. Glues walk.rs, extract.rs, graph.rs (which calls resolve.rs
// internally) and manifest.rs into a read-plan -> parallel-reparse -> merge ->
// write cycle, with rayon doing the parse fan-out (parsing is the only part of a
// cold map slow enough to need it -- resolution itself is pure map lookups, see
// graph.rs's own doc comment on `rebuild_graph`).
//
// ## Scoped-merge behavior
//
// A scoped `map <dir>` MERGES into the manifest instead of replacing it whole. A
// naive build that only iterates the scoped walk when constructing `entries`
// would silently drop anything outside `dirs` that was in a PRIOR manifest -- a
// data-destroying footgun (a full-repo manifest built once, then narrowed by one
// `map src/` call, would permanently lose every entry outside `src/` on the next
// write). This module partitions the prior manifest by scope membership BEFORE
// touching anything (`is_within_scope`): in-scope entries go through the normal
// reuse/reparse/prune cycle; out-of-scope entries are carried through untouched,
// never counted in preserved/downgraded/added/removed/parsed_ast (this run made
// no decision about them), and appended to the written manifest after the
// in-scope entries in their original prior-manifest order. See `map_repo`'s merge
// step and `MapReport::merged_out_of_scope`.
//
// ## Content-derived reuse
//
// Reuse is keyed on the content digest of the bytes a file holds, always -- so
// a fresh git-worktree checkout (new mtimes, byte-identical content) does not
// force a reparse, and a rewrite that keeps a file's size and modification time
// cannot pass for an unchanged one. `SCOUT_MTIME_REUSE` is accepted and ignored;
// there is no mtime mode left to select.
//
// Each file is read exactly once per run: that read produces the digest the
// freshness record certifies, the reuse key, the heuristic purpose text and, on
// a miss, the extraction. No two of those can describe different bytes. The read
// lives in `plan_entry`.
//
// The SAME i64 slot used for `mtime` (and this crate's `graph::GraphFile.mtime`
// / `graph::OrderedMap<i64>` fragments index) carries the first 8 bytes of the
// digest, big-endian, as a cache key -- not a timestamp. This is a deliberate,
// documented repurposing of an existing i64 slot rather than a schema change (no
// new manifest or graph field): a manifest or fragments index written this way
// has NUMERICALLY MEANINGLESS `mtime` values by wall-clock standards, by design.
// Collision risk (two distinct files' 8-byte SHA-256 prefixes colliding) is
// astronomically below any concern for a reuse cache key, which this is -- not a
// content-addressing guarantee. See `hashkey::cache_key`.
//
// ## Parallel extraction determinism
//
// rayon fans the parse-and-extract step out with `plan.par_iter().map(..)` over
// `Vec<PlanEntry>` (an `IndexedParallelIterator`), collected into a
// `Vec<Option<ParsedFile>>` that is the SAME LENGTH as `plan` -- one slot per
// plan entry, `None` for anything that isn't reparsed. `collect()` on an indexed
// rayon iterator reassembles results at their ORIGINAL index regardless of which
// worker thread finished which file first (this, not any property of thread
// scheduling, is what makes the collected `Vec`'s order deterministic). But this
// module goes one step further and does not even lean on that alone: every
// extraction result is immediately folded into a `HashMap<String, _>`
// (order-erasing) BEFORE any artifact-affecting step consumes it, and every later
// step (the manifest `entries` build, `graph::GraphFile` list, `resolve_graph`'s
// eventual input via `graph::rebuild_graph`) iterates `plan` -- i.e. `files`,
// i.e. walk order -- not the parallel result `Vec`. So artifact byte-order is
// driven exclusively by walk order; a hypothetical rayon version that scrambled
// `collect()` order would still produce byte-identical artifacts here, because
// nothing downstream reads the parallel `Vec`'s position at all.
//
// The `--refresh` flag is a no-op alias: the manifest merge with the prior run
// always happens regardless of it, and callers strip `--refresh` out of
// `scope_dirs` before calling `map_repo`. This module does not parse CLI flags at
// all -- that is cli.rs's job.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;
use std::time::Instant;

use rayon::prelude::*;

use crate::freshness;
use crate::graph::{self, GraphFile};
use crate::manifest::{self, Value};
use crate::project;
use crate::repo;
use crate::walk;

fn io_err<E: std::fmt::Display>(e: E) -> io::Error {
    io::Error::other(e.to_string())
}

// ---------------------------------------------------------------------------
// Content-hash cache key (see module header).
// ---------------------------------------------------------------------------

mod hashkey {
    use sha2::{Digest, Sha256};

    // First 8 bytes of the file's SHA-256 digest, big-endian, as an i64 -- used
    // ONLY as an opaque reuse-cache key (see module header); never exposed as a
    // content hash proper (no hex encoding kept, no full digest retained).
    pub fn cache_key(bytes: &[u8]) -> i64 {
        let digest = Sha256::digest(bytes);
        i64::from_be_bytes(digest[0..8].try_into().expect("sha256 digest is 32 bytes"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn same_bytes_produce_the_same_key() {
            assert_eq!(cache_key(b"hello"), cache_key(b"hello"));
        }

        #[test]
        fn different_bytes_produce_different_keys() {
            assert_ne!(cache_key(b"hello"), cache_key(b"world"));
        }
    }
}

// `MapOptions` lives in its own sibling file, `mapcmd/options.rs` -- this
// file sits at its exact size-ratchet ceiling with zero headroom (see that
// file's own header comment).
mod options;
pub use options::MapOptions;

// The per-language reparse dispatch lives in its own sibling file,
// `mapcmd/dispatch.rs`, for the same ceiling reason.
mod compat;
mod dispatch;

/// Counts + timing `devscout map`'s CLI line reports, plus the scoped-merge
/// bookkeeping and the lane record. Every field but `total_manifest_entries`/
/// `merged_out_of_scope`/`lane` is a term in the summary; see `summary_line`.
#[derive(Debug, Clone)]
pub struct MapReport {
    /// The scope value.
    pub scope: Vec<String>,
    /// Files this run actually walked and (re)decided a manifest entry for.
    /// This is the IN-SCOPE count only; see `total_manifest_entries` for the
    /// merged total actually written to disk.
    pub scoped_file_count: usize,
    /// `scoped_file_count` + `merged_out_of_scope` -- the manifest entry count
    /// actually written this run. Equals `scoped_file_count` whenever the prior
    /// manifest had no out-of-scope entries (always true for an unscoped/full-repo
    /// run, so this only differs from `scoped_file_count` on a genuinely scoped
    /// `map <dir>` against a manifest that already covered more).
    pub total_manifest_entries: usize,
    /// Prior entries outside this run's `scope`, carried through untouched. A
    /// naive whole-manifest replacement would drop these; this count is exactly
    /// what that approach would have destroyed.
    pub merged_out_of_scope: usize,
    /// The preserved value.
    pub preserved: usize,
    /// The downgraded value.
    pub downgraded: usize,
    /// The added value.
    pub added: usize,
    /// In-scope prior entries this run's walk no longer produced -- legitimate
    /// pruning (deleted, renamed, or newly excluded by walk.rs's skip/extension
    /// rules), unaffected by the scoped merge: an out-of-scope prior entry is
    /// never a candidate for removal, merged or not.
    pub removed: usize,
    /// The parsed ast value.
    pub parsed_ast: usize,
    /// The graph rebuilt value.
    pub graph_rebuilt: bool,
    /// The graph seconds value.
    pub graph_seconds: f64,
    /// The graph def count value.
    pub graph_def_count: Option<usize>,
    /// The graph edge count value.
    pub graph_edge_count: Option<usize>,
    /// The rebuilt graph's `stats.lane` record, printed after the summary
    /// line; `None` when the graph was not rebuilt or owed no record.
    pub lane: Option<graph::LaneStats>,
}

impl MapReport {
    /// The one-line `out` string `devscout map` reports. On a genuinely scoped
    /// run this describes the SCOPED work (`scoped_file_count`/`scope`), which is
    /// what this run actually decided; the out-of-scope merge is a silent,
    /// additional safety property the summary line does not mention.
    pub fn summary_line(&self) -> String {
        let graph_note = match (
            self.graph_rebuilt,
            self.graph_def_count,
            self.graph_edge_count,
        ) {
            (true, Some(defs), Some(edges)) => {
                format!(
                    "graph rebuilt in {:.2}s ({defs} defs, {edges} edges)",
                    self.graph_seconds
                )
            }
            _ => "graph unchanged".to_string(),
        };
        format!(
            "mapped {} files under {} (preserved {} agent purposes, downgraded {} changed, {} new, {} removed, {} ast signatures); {graph_note}",
            self.scoped_file_count,
            self.scope.join(", "),
            self.preserved,
            self.downgraded,
            self.added,
            self.removed,
            self.parsed_ast,
        )
    }
}

// The `mtime` field read for the reuse comparison. Under content-hash reuse this
// same JSON field instead carries a content-hash cache key (module header) -- the
// comparison is identical either way, just against a differently-sourced i64.
fn entry_cache_key(entry: &Value) -> Option<i64> {
    match entry.get("mtime") {
        Some(Value::Number(n)) => n.as_i64(),
        _ => None,
    }
}

// A reused entry with `source` defaulted to `"heuristic"`; every OTHER field
// (including any the manifest schema doesn't know about -- manifest.rs's own
// header documents the manifest as fully schema-agnostic) passes through
// untouched. If `entry` already has a `source` key, its VALUE is overwritten in
// place (position preserved); if `entry` has no `source` key, a new one is
// appended at the end.
fn with_ensured_source(entry: &Value) -> Value {
    let fields = entry.as_object().unwrap_or(&[]);
    let source = entry
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("heuristic")
        .to_string();
    let mut out: Vec<(String, Value)> = Vec::with_capacity(fields.len() + 1);
    let mut replaced = false;
    for (k, v) in fields {
        if k == "source" {
            out.push((k.clone(), Value::string(source.clone())));
            replaced = true;
        } else {
            out.push((k.clone(), v.clone()));
        }
    }
    if !replaced {
        out.push(("source".to_string(), Value::string(source)));
    }
    Value::Object(out)
}
// The pathspecs a `map` reads `git status` over: the scope, and every
// configuration input the relevance predicate accepts -- the ancestor
// directories' props, csproj and tsconfig files, plus whatever a record
// certifies, so a recorded input outside the scope's own pathspecs still
// reports its own edits.
fn map_pathspecs<'a>(
    scope: &[String],
    config_inputs: impl IntoIterator<Item = &'a String>,
) -> Vec<String> {
    let mut specs = freshness::status::scope_pathspecs(scope);
    specs.extend(freshness::relevance::config_pathspecs(scope));
    specs.extend(freshness::relevance::input_pathspecs(scope, config_inputs));
    specs
}

// One walked file's plan: the content key and the content digest off ONE read,
// its prior manifest entry, whether that entry is reusable, the heuristic
// purpose the same text yields, and -- when the entry is not reusable -- the
// reparse that same text produced.
struct PlanEntry {
    rel: String,
    cache_key: i64,
    digest: Option<String>,
    prior_entry: Option<Value>,
    reusable: bool,
    heuristic: String,
    parsed: Option<dispatch::ParsedFile>,
}

// Reads `rel` once and derives everything this run needs from those bytes: the
// content key that replaces an mtime, the digest the freshness record will
// certify, the heuristic purpose text, and the reparse when neither the
// fragments cache nor the prior manifest entry already answers for the file.
//
// A file the run cannot read yields no digest and a key that matches nothing,
// so the next run retries it rather than freezing a cache entry over bytes
// nobody saw.
fn plan_entry(
    root: &Path,
    rel: &str,
    graph_index: &graph::OrderedMap<i64>,
    prior_index: &HashMap<String, Value>,
    reparse: &(impl Fn(&str, &str) -> Option<dispatch::ParsedFile> + Sync),
) -> PlanEntry {
    let prior_entry = prior_index.get(rel).cloned();
    let Ok(bytes) = crate::repo_path::source_path(root, rel).and_then(fs::read) else {
        return PlanEntry {
            rel: rel.to_string(),
            cache_key: 0,
            digest: None,
            prior_entry,
            reusable: false,
            heuristic: String::new(),
            parsed: None,
        };
    };
    let cache_key = hashkey::cache_key(&bytes);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    // The fragments cache is keyed on this same value, so a cache entry can
    // only be reused when it describes these bytes.
    let fragment_ok = !dispatch::is_graph_source(rel) || graph_index.get(rel) == Some(&cache_key);
    let reusable = prior_entry
        .as_ref()
        .map(|e| {
            entry_cache_key(e) == Some(cache_key)
                && dispatch::carries_best_source(e, rel)
                && fragment_ok
        })
        .unwrap_or(false);
    let heuristic = walk::default_purpose_detailed_in(&text).text;
    let parsed = if reusable { None } else { reparse(rel, &text) };
    PlanEntry {
        rel: rel.to_string(),
        cache_key,
        digest: Some(freshness::record::sha256_hex(&bytes)),
        prior_entry,
        reusable,
        heuristic,
        parsed,
    }
}

/// Runs `devscout map`, assembled from walk.rs (walk), extract.rs (extract),
/// graph.rs (resolve + graph) and manifest.rs. `scope_dirs` is the CLI's
/// positional dir arguments with `--refresh` already stripped (module header) --
/// an empty slice means "no explicit scope".
pub fn map_repo(root: &Path, scope_dirs: &[String], opts: MapOptions) -> io::Result<MapReport> {
    map_with_extractor(root, scope_dirs, opts, &dispatch::reparse)
}

fn map_with_extractor(
    root: &Path,
    scope_dirs: &[String],
    opts: MapOptions,
    reparse: &(impl Fn(&str, &str) -> Option<dispatch::ParsedFile> + Sync),
) -> io::Result<MapReport> {
    let mut scope = manifest::scope_for(
        root,
        if scope_dirs.is_empty() {
            None
        } else {
            Some(scope_dirs)
        },
    )
    .map_err(io_err)?;

    scope = scope
        .iter()
        .map(|dir| crate::repo_path::normalize_scope(root, dir))
        .collect::<io::Result<_>>()?;

    // The lock and this run's identity, held until the report is returned: two
    // `map` runs over one repository serialize here rather than interleave. The
    // marker follows at once, so the run that holds the lock is the run every
    // other process sees.
    let mut session = freshness::publish::begin(root)?;

    // The prior record is read once, just before the marker replaces it, and
    // that one read decides how much of the previous run this one may reuse.
    // The marker lands before the HEAD read, the status read and the walk, so a
    // query, the read hook or `export` running beside any of them sees a map in
    // progress rather than the prior publication.
    let prior_record = match session.mark_in_progress()? {
        freshness::RecordState::Published(record) => Some(*record),
        _ => None,
    };

    let result = map_locked(root, scope, opts, &mut session, prior_record, reparse);
    if result.is_err() {
        // Still under the lock. Before the first artifact write this puts the
        // prior record back; after it, it does nothing and the marker stays. A
        // failed restore also leaves the marker, and the run's own error is the
        // one worth reporting.
        let _ = session.restore_prior();
    }
    result
}

// The locked run, from the marker to the published record. Only the worktree
// that published an index may reuse its manifest entries or trust its graph,
// and only while the graph on disk is still the one `prior_record` certified.
#[allow(
    clippy::too_many_lines,
    reason = "one ordered publication pipeline shares the map session and input snapshots"
)]
fn map_locked(
    root: &Path,
    mut scope: Vec<String>,
    opts: MapOptions,
    session: &mut freshness::publish::MapSession,
    prior_record: Option<freshness::record::Record>,
    reparse: &(impl Fn(&str, &str) -> Option<dispatch::ParsedFile> + Sync),
) -> io::Result<MapReport> {
    // A root with no Git administrative directory keeps its state privately
    // under `<root>/.scout`, where no sibling worktree can reach it, so its
    // previous manifest is always its own and it publishes no record to say so.
    let prior_mine = match (session.owner(), prior_record.as_ref()) {
        (Some(owner), Some(record)) => record.owner == owner,
        (None, None) => true,
        _ => false,
    };
    session.validate_prior_paths()?;
    let prior_manifest = manifest::read_manifest(root).map_err(io_err)?;
    if let Some(manifest) = prior_manifest.as_ref() {
        if manifest.get("path_encoding").and_then(Value::as_str) == Some(manifest::PATH_ENCODING)
            && !manifest::has_current_paths(manifest)
        {
            return Err(io::Error::other(
                "invalid repository-relative path encoding",
            ));
        }
    }
    let mut fragment_pair = graph::read_fragment_pair_for_reuse(root)?;
    let compatible = compat::reusable(
        root,
        prior_manifest.as_ref(),
        prior_record.as_ref(),
        fragment_pair.usable,
    )?;
    if !compatible {
        scope = compat::rebuild_scope(root, scope, prior_manifest.as_ref())?;
    }
    let prior_mine = prior_mine && compatible;
    let prior_config_inputs: Vec<String> = prior_record
        .as_ref()
        .filter(|_| prior_mine)
        .map(|r| r.config_inputs.keys().cloned().collect())
        .unwrap_or_default();
    let pathspecs = map_pathspecs(&scope, &prior_config_inputs);

    let head0 = manifest::git_head(root);
    // T0: what Git already reports as changed before this run reads anything.
    let status0 = freshness::status::git_status_paths(root, &pathspecs, None).ok();
    // One ignore set for the whole run, so the source walk and both model
    // discoveries cannot disagree about a path. It is computed before the first
    // artifact write, so a query that cannot be answered fails the run and the
    // prior record is put back over the marker.
    let ignored = walk::Ignored::for_scope(root, &scope)?;
    let files = walk::list_source_files(root, &scope, &ignored)?;

    // A missing manifest, or one with no `entries` object, both collapse to "no
    // prior entries" (no error either way; `find_in_manifest`'s stricter
    // behavior on a missing `entries` key does NOT apply here -- `map` never
    // errors on this, only `find` does).
    let prior_entries: Vec<(String, Value)> = if prior_mine {
        prior_manifest
            .as_ref()
            .and_then(|m| m.get("entries"))
            .and_then(Value::as_object)
            .map(|s| s.to_vec())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let prior_index: HashMap<String, Value> = prior_entries.iter().cloned().collect();

    // One admitted pair supplies both planning and rebuild, so a valid index
    // cannot skip extraction for a missing or incompatible cached fragment.
    if !compatible {
        fragment_pair = Default::default();
    }
    let graph_index = &fragment_pair.index;

    // ---- one read per file, in parallel (rayon) -------------------------
    // See the module header's "Parallel extraction determinism" section: the
    // result is folded into order-erasing maps immediately below, before
    // anything artifact-affecting reads it, so artifact byte order stays walk
    // order regardless of which worker finished which file first.
    let mut plan: Vec<PlanEntry> = files
        .par_iter()
        .map(|rel| plan_entry(root, rel, graph_index, &prior_index, reparse))
        .collect();

    if !compatible && plan.iter().any(|entry| entry.digest.is_none()) {
        return Err(io::Error::other("source unreadable during index rebuild"));
    }
    let per_file: Vec<Option<dispatch::ParsedFile>> =
        plan.iter_mut().map(|p| p.parsed.take()).collect();
    let (purposes, fresh_fragments) = dispatch::fold(per_file);

    let mut entries: Vec<(String, Value)> = Vec::with_capacity(plan.len());
    let mut preserved = 0usize;
    let mut downgraded = 0usize;
    let mut added = 0usize;
    let mut digests: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();

    for p in &plan {
        if let Some(digest) = &p.digest {
            digests.insert(p.rel.clone(), digest.clone());
        }
        if p.reusable {
            let merged = with_ensured_source(
                p.prior_entry
                    .as_ref()
                    .expect("reusable implies a prior entry exists"),
            );
            if merged.get("source").and_then(Value::as_str) == Some("agent") {
                preserved += 1;
            }
            entries.push((p.rel.clone(), merged));
            continue;
        }
        if let Some(prior) = p.prior_entry.as_ref() {
            let source = prior
                .get("source")
                .and_then(Value::as_str)
                .unwrap_or("heuristic");
            if source == "agent" {
                downgraded += 1;
            }
        } else {
            added += 1;
        }
        let value = match purposes.get(&p.rel) {
            Some(sig) => Value::object(vec![
                ("purpose", Value::string(sig.clone())),
                ("mtime", Value::number(p.cache_key)),
                ("source", Value::string("ast")),
            ]),
            None => Value::object(vec![
                ("purpose", Value::string(p.heuristic.clone())),
                ("mtime", Value::number(p.cache_key)),
                ("source", Value::string(dispatch::fallback_source(&p.rel))),
            ]),
        };
        entries.push((p.rel.clone(), value));
    }

    // Counts BOTH freshly-reparsed AND reused entries whose source is already
    // "ast", over the (pre-merge, in-scope) `entries`.
    let parsed_ast = entries
        .iter()
        .filter(|(_, v)| v.get("source").and_then(Value::as_str) == Some("ast"))
        .count();

    // In-scope prior entries this run's walk no longer produced -- see
    // `removed`'s doc comment on `MapReport`. Scoped to a block so the
    // borrow of `entries` ends before the out-of-scope merge loop mutates it.
    let removed = {
        let entries_index: HashSet<String> = entries.iter().map(|(k, _)| k.clone()).collect();
        prior_entries
            .iter()
            .filter(|entry| {
                freshness::relevance::is_within_scope(&entry.0, &scope)
                    && !entries_index.contains(&entry.0)
            })
            .count()
    };

    let scoped_file_count = entries.len();

    // Scoped merge (module header): every out-of-scope prior entry is carried
    // through untouched, in its original prior-manifest order, appended after
    // this run's in-scope entries -- never counted in
    // preserved/downgraded/added/removed/parsed_ast above.
    let mut merged_out_of_scope = 0usize;
    for entry in &prior_entries {
        if !freshness::relevance::is_within_scope(&entry.0, &scope) {
            entries.push(entry.clone());
            merged_out_of_scope += 1;
        }
    }
    let total_manifest_entries = entries.len();

    let manifest_value = Value::object(vec![
        (
            "built_at_head",
            head0.clone().map(Value::string).unwrap_or(Value::Null),
        ),
        (
            "scoped_dirs",
            Value::array(scope.iter().cloned().map(Value::string).collect()),
        ),
        ("entries", Value::Object(entries)),
        ("path_encoding", Value::string(manifest::PATH_ENCODING)),
    ]);

    let graph_files: Vec<GraphFile> = plan
        .iter()
        .filter(|p| dispatch::is_graph_source(&p.rel))
        .map(|p| GraphFile {
            rel: p.rel.clone(),
            mtime: p.cache_key,
        })
        .collect();
    // The repo's `.csproj` projects, rediscovered on every run: the scan is
    // cheap (a handful of files, hand-scanned) next to the extraction above,
    // and it is the only way to notice a csproj edit at all -- `.csproj` is
    // not a `SOURCE_EXT`, so no walked file's key moves when one changes.
    // `None` when the repo declares no project, which keeps graph.json's
    // bytes exactly as they were. The digests it records are of the bytes it
    // parsed, which are the bytes the record will certify.
    let mut config_digests: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    let mut project_inputs = project::inputs::ProjectInputSnapshot::new(root)?;
    let project_model = project::discover_for_map(root, &scope, &ignored, &mut project_inputs)?;
    // The enriched-lane decision (`semantic::decide_lane`): the layer
    // resolution may use, if any, and the `stats.lane` record this run owes.
    let lane = crate::semantic::decide_lane(root, opts.no_semantic);

    let rs_files: Vec<String> = graph_files
        .iter()
        .filter(|f| crate::parse::is_rust(&f.rel))
        .map(|f| f.rel.clone())
        .collect();
    let crates = crate::rsgraph::crates::discover_with_digests(
        root,
        &scope,
        &ignored,
        &rs_files,
        &mut config_digests,
    )?;
    // Read before the rebuild decision, because a configuration edit moves no
    // fragment key; the rebuild resolves from this same read.
    let ts_files: Vec<&str> = graph_files
        .iter()
        .map(|f| f.rel.as_str())
        .filter(|rel| crate::parse::ts_grammar_for(rel).is_some())
        .collect();
    let ts_read = crate::tsgraph::TsResolution::read(root, ts_files);
    crate::tsgraph::record_inputs(root, &scope, &ts_read.inputs, &mut config_digests);

    // Rebuild for a changed source index, a changed project or Cargo model, an
    // owed enriched-lane record, or a graph this run cannot certify as its own:
    // a graph.json another worktree (or an older build) rewrote is not evidence
    // about this worktree's files, however unchanged the fragments index looks.
    let graph_on_disk = freshness::record::ArtifactIdentity::of(&graph::graph_json_path(root));
    let graph_trusted = prior_mine
        && prior_record
            .as_ref()
            .is_none_or(|r| r.artifacts.graph == graph_on_disk);
    // The settings files and project usings transport facts read are no
    // graph source either; their sidecar is what notices an edit to one.
    let transport_inputs =
        crate::transport::discover(root, project_model.as_ref(), &files, &mut project_inputs);
    project_inputs.record_for_map(&mut config_digests)?;
    let changed = !compatible
        || !fragment_pair.usable
        || !graph_trusted
        || graph::index_is_stale(graph_index, &graph_files)
        || project::sidecar_differs(root, project_model.as_ref())
        || crate::rsgraph::crates::sidecar_differs(root, crates.as_ref())
        || crate::transport::sidecar_differs(root, &transport_inputs)
        || crate::tsgraph::sidecar_differs(root, &ts_read.inputs)
        || lane.forces_rebuild();

    if config_digests.keys().any(|key| key.contains('\0'))
        || transport_inputs
            .units
            .iter()
            .flat_map(|unit| &unit.settings)
            .any(|settings| settings.file.contains('\0'))
    {
        return Err(io::Error::other("configuration paths must be valid UTF-8"));
    }
    // The first artifact write. From here every write belongs to the new
    // generation, so an error keeps the marker the run wrote after the lock: a
    // reader that arrives later -- or after a crash -- sees a run in progress,
    // never a record certifying a half-written pair.
    session.begin_artifact_writes();

    manifest::write_manifest(root, &manifest_value)?;

    let graph_start = Instant::now();
    let outcome = graph::rebuild_with_pair(
        root,
        &graph_files,
        &fresh_fragments,
        changed,
        project_model.as_ref(),
        Some(&lane),
        crates.as_ref(),
        Some(&transport_inputs),
        Some(&ts_read),
        fragment_pair,
    )?;
    let graph_seconds = graph_start.elapsed().as_secs_f64();

    let (graph_rebuilt, graph_def_count, graph_edge_count) = match &outcome {
        graph::RebuildOutcome::Rebuilt(g) => (true, Some(g.defs.len()), Some(g.edges.len())),
        graph::RebuildOutcome::NotRebuilt => (false, None, None),
    };

    // T0 union T2, over the relevant paths: a file dirty when it was read and
    // restored before the run ended is still a file whose bytes this index did
    // not see. Either read failing leaves the union unknown, and the record
    // then publishes without it -- uncertifiable, which is the honest answer.
    // An unsupported configuration path leaves that union unknown: recording
    // its display spelling could hide an edit to another native identity.
    let pathspecs2 = map_pathspecs(&scope, config_digests.keys());
    let status2 = freshness::status::git_status_paths(root, &pathspecs2, None).ok();
    let dirty_at_map: Option<Vec<String>> = match (status0.as_ref(), status2.as_ref()) {
        (Some(t0), Some(t2)) => {
            let relevant_lossy = [t0, t2].iter().any(|status| {
                status
                    .lossy
                    .iter()
                    .any(|p| freshness::relevance::is_watched_non_utf8(p, &scope, &config_digests))
            });
            if relevant_lossy {
                None
            } else {
                let union: std::collections::BTreeSet<String> = t0
                    .utf8
                    .union(&t2.utf8)
                    .chain(t0.native.union(&t2.native))
                    .filter(|p| freshness::relevance::is_watched(p, &scope, &config_digests))
                    .cloned()
                    .collect();
                {
                    let mut paths: Vec<_> = union.into_iter().collect();
                    paths.sort_by(|left, right| crate::repo_path::cmp_keys(left, right));
                    Some(paths)
                }
            }
        }
        _ => None,
    };

    // The digest table first, the record last, both by atomic rename: the
    // record is what tells a reader the pair it names is complete.
    project_inputs.certify()?;
    if session.owner().is_some() {
        session.write_digests(&digests)?;
        session.publish(
            head0,
            &scope,
            total_manifest_entries as u64,
            dirty_at_map,
            config_digests,
        )?;
    }

    // Clear the `refresh-needed` flag if present.
    let flag = repo::scout_dir(root).join("refresh-needed");
    if flag.exists() {
        fs::remove_file(&flag)?;
    }

    Ok(MapReport {
        scope,
        scoped_file_count,
        total_manifest_entries,
        merged_out_of_scope,
        preserved,
        downgraded,
        added,
        removed,
        parsed_ast,
        graph_rebuilt,
        graph_seconds,
        graph_def_count,
        graph_edge_count,
        lane: outcome.lane().cloned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::freshness::relevance::is_within_scope;

    fn temp_dir(label: &str) -> std::path::PathBuf {
        crate::test_process::fresh_dir(&format!("scout-mapcmd-test-{label}"))
    }

    fn write_file(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(path, contents).expect("write file");
    }

    // -- is_within_scope --------------------------------------------------

    #[test]
    fn dot_scope_covers_everything() {
        assert!(is_within_scope("src/a.ts", &[".".to_string()]));
        assert!(is_within_scope("a.ts", &[".".to_string()]));
    }

    #[test]
    fn dir_scope_covers_itself_and_nested_paths_only() {
        let scope = vec!["src/Foo".to_string()];
        assert!(is_within_scope("src/Foo/A.cs", &scope));
        assert!(is_within_scope("src/Foo/Sub/B.cs", &scope));
        assert!(!is_within_scope("src/Bar/C.cs", &scope));
        // A same-prefixed SIBLING directory ("src/FooBar") must not match --
        // this is why the check requires the "/" boundary, not a bare
        // `starts_with(d)`.
        assert!(!is_within_scope("src/FooBar/D.cs", &scope));
    }

    #[test]
    fn multiple_scope_dirs_union() {
        let scope = vec!["src".to_string(), "docs".to_string()];
        assert!(is_within_scope("src/a.ts", &scope));
        assert!(is_within_scope("docs/readme.md", &scope));
        assert!(!is_within_scope("config/settings.json", &scope));
    }

    // -- with_ensured_source: source-field position semantics --------------

    #[test]
    fn ensured_source_is_appended_when_absent() {
        let e = Value::object(vec![
            ("purpose", Value::string("p")),
            ("mtime", Value::number(1)),
        ]);
        let out = with_ensured_source(&e);
        let fields = out.as_object().unwrap();
        assert_eq!(fields.last().unwrap().0, "source");
        assert_eq!(out.get("source").and_then(Value::as_str), Some("heuristic"));
    }

    #[test]
    fn ensured_source_overwrites_in_place_preserving_position() {
        let e = Value::object(vec![
            ("source", Value::string("agent")),
            ("purpose", Value::string("p")),
            ("mtime", Value::number(1)),
        ]);
        let out = with_ensured_source(&e);
        let fields = out.as_object().unwrap();
        // Position preserved (still first), value untouched (already "agent").
        assert_eq!(fields[0].0, "source");
        assert_eq!(out.get("source").and_then(Value::as_str), Some("agent"));
    }

    #[test]
    fn ensured_source_null_collapses_to_heuristic_in_place() {
        let e = Value::object(vec![
            ("purpose", Value::string("p")),
            ("source", Value::Null),
        ]);
        let out = with_ensured_source(&e);
        let fields = out.as_object().unwrap();
        assert_eq!(fields[1].0, "source"); // position preserved (was 2nd key)
        assert_eq!(out.get("source").and_then(Value::as_str), Some("heuristic"));
    }

    // -- map_repo: full run, reuse, scoped merge -----------------------------

    #[test]
    fn full_run_builds_entries_with_expected_sources() {
        let root = temp_dir("full");
        write_file(
            &root.join("src/A.cs"),
            "namespace Fixtures.MapCmd\n{\n    public class A\n    {\n    }\n}\n",
        );
        // This composes a purpose (`const x`) via the TS AST path instead of
        // falling back to the heuristic -- source is "ast".
        write_file(
            &root.join("src/note.ts"),
            "// a helper\nexport const x = 1;\n",
        );
        // A file with no exported top-level declaration still degrades to
        // the heuristic purpose, same as a C# file with no namespace-level
        // type -- proves the AST-vs-heuristic branch is still live, not
        // just "every TS/JS file is always ast now".
        write_file(
            &root.join("src/internal.ts"),
            "function helper() { return 1; }\n",
        );

        let report = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(report.scoped_file_count, 3);
        assert_eq!(report.total_manifest_entries, 3);
        assert_eq!(report.merged_out_of_scope, 0);
        assert_eq!(report.added, 3);
        assert_eq!(
            report.parsed_ast, 2,
            "A.cs and note.ts both compose a purpose; internal.ts has no exported declaration"
        );
        assert!(report.graph_rebuilt);
        // The local helper in `internal.ts` is a graph def even though the
        // file has no export and keeps its heuristic purpose.
        assert_eq!(
            report.graph_def_count,
            Some(3),
            "class, exported const, and local helper"
        );

        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let entries = manifest.get("entries").unwrap().as_object().unwrap();
        let a = entries
            .iter()
            .find(|(k, _)| k == "src/A.cs")
            .unwrap()
            .1
            .clone();
        assert_eq!(a.get("source").and_then(Value::as_str), Some("ast"));
        let note = entries
            .iter()
            .find(|(k, _)| k == "src/note.ts")
            .unwrap()
            .1
            .clone();
        assert_eq!(note.get("source").and_then(Value::as_str), Some("ast"));
        // note.ts's first line ("// a helper") IS comment-derived under
        // `default_purpose_detailed`, so its AST purpose carries the
        // leading-comment hybrid prefix.
        assert_eq!(
            note.get("purpose").and_then(Value::as_str),
            Some("a helper — const x")
        );
        let internal = entries
            .iter()
            .find(|(k, _)| k == "src/internal.ts")
            .unwrap()
            .1
            .clone();
        // A zero-export TS/JS file is tagged "ast-none", not "heuristic" --
        // carries the same heuristic purpose text, but is recognised as
        // best-obtainable by `carries_best_source` so an unchanged rerun reuses
        // it instead of resending it.
        assert_eq!(
            internal.get("source").and_then(Value::as_str),
            Some("ast-none")
        );
        assert_eq!(
            internal.get("purpose").and_then(Value::as_str),
            Some("function helper() { return 1; }")
        );

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn ts_purpose_upgrades_from_heuristic_and_then_reuses_unchanged() {
        // TS reuse semantics: a TS entry with source "heuristic" upgrades to
        // "ast" on the first map with the AST path; an immediate unchanged rerun
        // then reuses it (no reparse, counted in `parsed_ast` since it already
        // carries "ast").
        let root = temp_dir("ts-reuse");
        write_file(&root.join("src/bar.ts"), "export function bar() {}\n");

        let first = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(first.added, 1);
        assert_eq!(first.parsed_ast, 1);
        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let entries = manifest.get("entries").unwrap().as_object().unwrap();
        let bar = entries
            .iter()
            .find(|(k, _)| k == "src/bar.ts")
            .unwrap()
            .1
            .clone();
        assert_eq!(bar.get("source").and_then(Value::as_str), Some("ast"));
        assert_eq!(
            bar.get("purpose").and_then(Value::as_str),
            Some("function bar")
        );

        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.downgraded, 0);
        assert_eq!(
            second.parsed_ast, 1,
            "reused ast-source TS entry still counts as ast on an unchanged rerun"
        );

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn unchanged_second_run_reuses_everything() {
        let root = temp_dir("reuse");
        write_file(
            &root.join("src/A.cs"),
            "namespace Fixtures.MapCmd\n{\n    public class A\n    {\n    }\n}\n",
        );

        let first = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(first.added, 1);

        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.downgraded, 0);
        assert_eq!(second.removed, 0);
        assert_eq!(second.parsed_ast, 1, "reused entry keeps its ast source");
        assert!(
            !second.graph_rebuilt,
            "unchanged C# set must not rebuild the graph"
        );

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn deleted_file_is_pruned_and_counted_removed() {
        let root = temp_dir("prune");
        write_file(
            &root.join("src/A.cs"),
            "namespace Fixtures.MapCmd { public class A {} }\n",
        );
        write_file(
            &root.join("src/B.cs"),
            "namespace Fixtures.MapCmd { public class B {} }\n",
        );
        map_repo(&root, &[], MapOptions::default()).unwrap();

        fs::remove_file(root.join("src/B.cs")).unwrap();
        let report = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(report.removed, 1);
        assert_eq!(report.total_manifest_entries, 1);

        fs::remove_dir_all(&root).ok();
    }

    // A `.csproj` is not a `SOURCE_EXT`: adding or editing one moves no
    // walked file's mtime, so `index_is_stale` alone can never see it and the
    // graph would keep a stale project model forever. The sidecar comparison
    // is what closes that hole, and this walks the whole cycle -- no project
    // at all, a project added, nothing touched, a reference dropped.
    #[test]
    fn a_csproj_edit_rebuilds_the_graph_and_lands_its_units_while_no_csproj_changes_nothing() {
        let root = temp_dir("csproj-units");
        write_file(
            &root.join("A/A.cs"),
            "namespace Fixtures.MapCmd.A { public class A {} }\n",
        );
        write_file(
            &root.join("B/B.cs"),
            "namespace Fixtures.MapCmd.B { public class B {} }\n",
        );

        let graph_json = graph::graph_json_path(&root);
        let sidecar = graph::project_units_path(&root);

        // 1. No `.csproj` anywhere: the graph must not grow a `units` key and
        //    the sidecar must not be written at all -- an empty `[]` on disk
        //    would be indistinguishable from "a model that has no projects".
        let first = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(first.graph_rebuilt);
        let json = fs::read_to_string(&graph_json).unwrap();
        assert!(
            !json.contains(r#""units""#),
            "a repo with no csproj must serialize exactly as it did before the project model: {json}"
        );
        assert!(!sidecar.exists(), "no model, no sidecar");

        // 2. A project added, referencing a second one. Not one indexed file
        //    moved, so `index_is_stale` is false here and the rebuild is the
        //    sidecar's doing alone.
        write_file(
            &root.join("A/A.csproj"),
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <ProjectReference Include=\"..\\B\\B.csproj\" />\n  </ItemGroup>\n</Project>\n",
        );
        write_file(
            &root.join("B/B.csproj"),
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n</Project>\n",
        );

        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(
            second.graph_rebuilt,
            "a csproj appearing must rebuild the graph even though no source file changed"
        );
        let json = fs::read_to_string(&graph_json).unwrap();
        assert!(
            json.ends_with(
                r#","units":[{"id":"A/A.csproj","name":"A","refs":["B/B.csproj"]},{"id":"B/B.csproj","name":"B"}]}"#
            ),
            "units are appended LAST, sorted by id, with the ref list normalized to repo-relative ids: {json}"
        );
        assert!(
            sidecar.exists(),
            "the model was written, so was the sidecar"
        );

        // The persisted rows really do rebuild a usable model, closure and
        // all -- that is the whole point of storing them.
        let graph_value = graph::read_graph(&root).unwrap();
        let model =
            project::ProjectModel::from_units(project::units_from_graph(&graph_value.units));
        assert!(model.reachable(0, 1), "A references B");
        assert!(!model.reachable(1, 0), "B does not reference A");
        assert_eq!(model.unit_of_file("A/A.cs"), Some(0));
        assert_eq!(model.unit_of_file("B/B.cs"), Some(1));

        // 3. Nothing touched: the sidecar matches, so no rebuild.
        let third = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(
            !third.graph_rebuilt,
            "an unchanged csproj must not force a rebuild on every run"
        );

        // 4. The reference dropped. Same file count, same mtimes on every
        //    indexed file -- only the csproj's CONTENT changed.
        write_file(
            &root.join("A/A.csproj"),
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n</Project>\n",
        );
        let fourth = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(
            fourth.graph_rebuilt,
            "editing a csproj's references must rebuild the graph"
        );
        let json = fs::read_to_string(&graph_json).unwrap();
        assert!(
            json.ends_with(
                r#","units":[{"id":"A/A.csproj","name":"A"},{"id":"B/B.csproj","name":"B"}]}"#
            ),
            "the dropped reference is gone and `refs` is omitted rather than emitted empty: {json}"
        );

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn scoped_run_merges_out_of_scope_entries() {
        let root = temp_dir("scoped-merge");
        write_file(
            &root.join("src/Foo/A.cs"),
            "namespace Fixtures.MapCmd.Foo { public class A {} }\n",
        );
        write_file(
            &root.join("src/Bar/C.ts"),
            "// bar helper\nexport const bar = 1;\n",
        );
        write_file(&root.join("docs/readme.md"), "# Fixtures Map Demo\n");

        let full = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(full.total_manifest_entries, 3);

        let scoped = map_repo(&root, &["src/Foo".to_string()], MapOptions::default()).unwrap();
        assert_eq!(scoped.scope, vec!["src/Foo".to_string()]);
        assert_eq!(
            scoped.scoped_file_count, 1,
            "only src/Foo/A.cs is walked this run"
        );
        assert_eq!(
            scoped.merged_out_of_scope, 2,
            "src/Bar/C.ts and docs/readme.md preserved, not destroyed"
        );
        assert_eq!(scoped.total_manifest_entries, 3);
        assert_eq!(scoped.removed, 0, "nothing in scope was actually deleted");

        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let entries = manifest.get("entries").unwrap().as_object().unwrap();
        assert_eq!(entries.len(), 3);
        assert!(
            entries.iter().any(|(k, _)| k == "src/Bar/C.ts"),
            "out-of-scope entry must survive a scoped map"
        );
        assert!(
            entries.iter().any(|(k, _)| k == "docs/readme.md"),
            "out-of-scope entry must survive a scoped map"
        );

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn scoped_run_still_prunes_in_scope_deletions() {
        let root = temp_dir("scoped-prune");
        write_file(
            &root.join("src/Foo/A.cs"),
            "namespace Fixtures.MapCmd.Foo { public class A {} }\n",
        );
        write_file(
            &root.join("src/Foo/B.cs"),
            "namespace Fixtures.MapCmd.Foo { public class B {} }\n",
        );
        write_file(
            &root.join("src/Bar/C.ts"),
            "// bar\nexport const bar = 1;\n",
        );
        map_repo(&root, &[], MapOptions::default()).unwrap();

        fs::remove_file(root.join("src/Foo/B.cs")).unwrap();
        let scoped = map_repo(&root, &["src/Foo".to_string()], MapOptions::default()).unwrap();
        // In-scope deletion IS pruned (not merge-preserved) -- the scoped merge
        // only protects entries this run never looked at, not entries it looked
        // at and found gone.
        assert_eq!(scoped.removed, 1);
        assert_eq!(
            scoped.merged_out_of_scope, 1,
            "src/Bar/C.ts still preserved"
        );
        assert_eq!(scoped.total_manifest_entries, 2);

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn invalid_utf8_byte_is_read_lossily_not_dropped() {
        // Regression: a stray CP1252 byte (0x97, em-dash) inside a `//` comment
        // must not cause the whole file to be silently excluded from extraction
        // (the same rule as the query side's `query::source::LineCache`).
        let root = temp_dir("lossy-utf8");
        let path = root.join("src/Weird.cs");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut bytes = b"namespace Fixtures.MapCmd\n{\n    // note \x97 em dash\n    public class Weird\n    {\n    }\n}\n".to_vec();
        assert!(
            std::str::from_utf8(&bytes).is_err(),
            "fixture must actually contain an invalid UTF-8 byte"
        );
        fs::write(&path, &bytes).unwrap();
        bytes.clear(); // silence "unused" if the assert above is ever removed

        let report = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(report.added, 1);
        assert_eq!(
            report.parsed_ast, 1,
            "the file must still be AST-extracted despite the bad byte"
        );
        assert!(report.graph_rebuilt);
        assert_eq!(report.graph_def_count, Some(1));

        // The regression's OTHER symptom: index_is_stale's length check
        // must not be permanently tripped by a dropped file -- an immediate
        // unchanged rerun must skip the graph rebuild.
        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(
            !second.graph_rebuilt,
            "an unchanged rerun must reuse, not be permanently stale"
        );

        fs::remove_dir_all(&root).ok();
    }

    // -- content-derived reuse -----------------------------------------

    #[test]
    fn an_mtime_only_touch_still_reuses() {
        let root = temp_dir("content-reuse");
        let opts = MapOptions::default();
        let content = "namespace Fixtures.MapCmd { public class A {} }\n";
        write_file(&root.join("src/A.cs"), content);
        let first = map_repo(&root, &[], opts).unwrap();
        assert_eq!(first.added, 1);
        assert!(first.graph_rebuilt);

        // Rewrite with IDENTICAL content -- a real mtime bump (a fresh
        // worktree checkout's own failure mode), but the content hash is
        // unchanged.
        std::thread::sleep(std::time::Duration::from_millis(10));
        write_file(&root.join("src/A.cs"), content);

        let second = map_repo(&root, &[], opts).unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.downgraded, 0);
        assert!(
            !second.graph_rebuilt,
            "same bytes must reuse, however far the mtime moved"
        );

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_real_content_change_reparses() {
        let root = temp_dir("content-reparse");
        let opts = MapOptions::default();
        write_file(
            &root.join("src/A.cs"),
            "namespace Fixtures.MapCmd { public class A {} }\n",
        );
        map_repo(&root, &[], opts).unwrap();

        write_file(
            &root.join("src/A.cs"),
            "namespace Fixtures.MapCmd { public class A { public void M() {} } }\n",
        );
        let second = map_repo(&root, &[], opts).unwrap();
        assert!(second.graph_rebuilt, "changed bytes must reparse");

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_same_path_same_mtime_different_bytes_change_is_re_extracted() {
        // Reuse is keyed on the bytes, never on the timestamp: a rewrite that
        // restores the modification time must still be seen by the next run.
        let root = temp_dir("content-key");
        let path = root.join("src/A.cs");
        write_file(&path, "namespace Fixtures.MapCmd { public class A {} }\n");
        map_repo(&root, &[], MapOptions::default()).unwrap();

        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        write_file(
            &path,
            "namespace Fixtures.MapCmd { public class A { public void M() {} } }\n",
        );
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();

        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(
            second.graph_rebuilt,
            "the digest decides, not the timestamp: these bytes were never extracted"
        );

        fs::remove_dir_all(&root).ok();
    }

    // -- ast-none manifest + reuse ------------------------------------------

    #[test]
    fn zero_export_ts_file_is_tagged_ast_none_not_heuristic() {
        let root = temp_dir("ast-none-tag");
        write_file(
            &root.join("src/internal.ts"),
            "function helper() { return 1; }\n",
        );

        let report = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(report.added, 1);
        assert_eq!(
            report.parsed_ast, 0,
            "ast-none never counts toward parsed_ast"
        );

        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let entries = manifest.get("entries").unwrap().as_object().unwrap();
        let entry = entries
            .iter()
            .find(|(k, _)| k == "src/internal.ts")
            .unwrap()
            .1
            .clone();
        assert_eq!(
            entry.get("source").and_then(Value::as_str),
            Some("ast-none")
        );

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn unchanged_rerun_does_not_recompute_ast_none_purposes() {
        // The resend trap: plant a sentinel purpose a fresh recompute could never
        // produce, at the SAME cache key/source ("ast-none"). If the file is
        // resent for recompute on the next map (ast-none miscategorised as
        // not-best), the real heuristic text overwrites the sentinel; correct
        // reuse leaves it intact. A byte-identical manifest.json alone would NOT
        // prove this -- a resent file recomputes to the same deterministic text --
        // so this is the direct evidence for "rerun resends 0 TS files".
        let root = temp_dir("ast-none-resend-trap");
        write_file(
            &root.join("src/internal.ts"),
            "function helper() { return 1; }\n",
        );
        map_repo(&root, &[], MapOptions::default()).unwrap();

        let manifest = manifest::read_manifest(&root).unwrap().unwrap();
        let built_at_head = manifest
            .get("built_at_head")
            .cloned()
            .unwrap_or(Value::Null);
        let scoped_dirs = manifest
            .get("scoped_dirs")
            .cloned()
            .unwrap_or_else(|| Value::array(vec![]));
        let mut entries: Vec<(String, Value)> = manifest
            .get("entries")
            .and_then(Value::as_object)
            .unwrap()
            .to_vec();
        for (k, v) in entries.iter_mut() {
            if k == "src/internal.ts" {
                assert_eq!(
                    v.get("source").and_then(Value::as_str),
                    Some("ast-none"),
                    "precondition"
                );
                let cache_key = v.get("mtime").cloned().expect("mtime present");
                *v = Value::object(vec![
                    ("purpose", Value::string("__SENTINEL_DO_NOT_RECOMPUTE__")),
                    ("mtime", cache_key),
                    ("source", Value::string("ast-none")),
                ]);
            }
        }
        manifest::write_manifest(
            &root,
            &Value::object(vec![
                ("built_at_head", built_at_head),
                ("scoped_dirs", scoped_dirs),
                ("entries", Value::Object(entries)),
                ("path_encoding", Value::string(manifest::PATH_ENCODING)),
            ]),
        )
        .unwrap();

        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.downgraded, 0);

        let after = manifest::read_manifest(&root).unwrap().unwrap();
        let after_entries = after.get("entries").and_then(Value::as_object).unwrap();
        let reused = after_entries
            .iter()
            .find(|(k, _)| k == "src/internal.ts")
            .unwrap()
            .1
            .clone();
        assert_eq!(
            reused.get("purpose").and_then(Value::as_str),
            Some("__SENTINEL_DO_NOT_RECOMPUTE__"),
            "unchanged rerun must not resend this file for recompute"
        );
        assert_eq!(
            reused.get("source").and_then(Value::as_str),
            Some("ast-none")
        );

        fs::remove_dir_all(&root).ok();
    }

    // -- non-git root (no manifest yet) ------------------------------------

    #[test]
    fn empty_dir_maps_to_zero_entries_without_erroring() {
        let root = temp_dir("empty");
        fs::create_dir_all(&root).unwrap();
        let report = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert_eq!(report.scoped_file_count, 0);
        assert_eq!(report.total_manifest_entries, 0);
        // First run always writes an initial (empty) graph.json -- the graph
        // rebuild only skips when `!changed` AND a graph.json already exists; on a
        // fresh repo neither is true yet.
        assert!(report.graph_rebuilt);
        assert_eq!(report.graph_def_count, Some(0));

        // A SECOND run against the same (still empty) root has an existing,
        // unchanged (0 == 0 C# files) graph.json -- this is the case that
        // actually exercises the "skip" path.
        let second = map_repo(&root, &[], MapOptions::default()).unwrap();
        assert!(!second.graph_rebuilt);

        fs::remove_dir_all(&root).ok();
    }
}

#[cfg(test)]
mod release_cache_tests;

#[cfg(test)]
#[path = "mapcmd/usings_tests.rs"]
mod usings_tests;
