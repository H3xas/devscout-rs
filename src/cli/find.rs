// The `find` verb: the manifest search plus the declaration block a code or
// markup name resolves to, each pool capped and ranked independently.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use crate::content_key::ContentKeys;
use crate::exit::{EXIT_FAILURE, EXIT_NO_RESULT, EXIT_OK, EXIT_USAGE};
use crate::graph;
use crate::index_coverage::{IndexCoverage, Seed, Subject};
use crate::manifest;
use crate::printable::{inline, source_line};
use crate::query;
use crate::usage::FIND_USAGE;

use super::answer::finish_query;
use super::missing_index;
use super::root::require_repo;
use super::sections::SectionAnswer;
use super::session::{self, begin_validation};

// Output caps: an uncapped find can dump the whole near-match pool (measured
// 270-450KB on broad multi-token queries against a 5k-file manifest). The
// full-match pool is what the user asked for, so it gets the wider cap; the
// OR-fallback pool is near-matches only, so it gets the tighter one. Both
// manifest pools are RANKED before their cap bites -- tokens matched, then the
// file's inbound-edge count (see `manifest::find_in_manifest_detailed`) -- so
// the rows a cap drops are the weakest, not just the last.
const FIND_FULL_CAP: usize = 25;
const FIND_FALLBACK_CAP: usize = 10;
// The declaration block gets its own cap: it is a different pool from the
// manifest's, and sharing one would let a name carried by 200 members swallow
// the file rows the same query earned. It stays in build order on purpose --
// ranking is the manifest pools' job, not this one's.
const FIND_NAMES_CAP: usize = 25;

// `find`. Check order: `require_repo` FIRST, THEN the missing-query check -- the
// one query command that does NOT check its own usage before root resolution
// (deliberate, not a slip). Caps per pool kind; the `… +K more (refine query)`
// tail line keeps the true pool size honest.
pub(crate) fn cmd_find(cwd: &Path, query_str: &str, resources: bool) -> (i32, String) {
    let start = Instant::now();
    let root = match require_repo(cwd) {
        Ok(r) => r,
        Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
    };
    // One validation per invocation, opened before any index artifact is read.
    begin_validation(&root, cwd);
    if query_str.is_empty() {
        return (EXIT_USAGE, FIND_USAGE.to_string());
    }
    // The declaration block leads: a caller who named a member wants the site,
    // and the manifest block keeps its own tail line at the bottom where it
    // already sat. `file:line  <source line>` -- two spaces -- degrading to bare
    // `file:line` when the line cannot be read. An index with no graph.json
    // contributes no block at all.
    //
    // Tier 1 (a code symbol) and tier 2 (a markup/binding name) are the default
    // pool; tier 3 (a resource key) is demoted to a one-line trailer unless
    // `--resources` asks for it inline. The zero-hit brake below reads
    // `decl_lines`, so it considers tiers 1-2 only: a query that matches nothing
    // but resource keys is a miss for it, correctly, even though `named` itself is
    // non-empty.
    let graph = session::graph(&root);
    let manifest = session::manifest(&root);
    if let Some(refusal) = missing_index::find_refusal(&root, &manifest, graph.is_some()) {
        return refusal;
    }
    let manifest = match &*manifest {
        Ok(read) => read.as_ref(),
        Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
    };
    // One graph read per query: the ranking map folds off the SAME read the
    // declaration block uses. No graph file reads as an empty
    // map -- every entry ranks at 0 inbound and the manifest answers in its
    // on-disk order, exactly as it did before this existed.
    let inbound_counts = graph
        .as_deref()
        .map(query::file_inbound_counts)
        .unwrap_or_default();
    // One cache for both blocks, so a file is read at most once.
    let keys = Arc::new(manifest.map(ContentKeys::from_manifest).unwrap_or_default());
    let mut cache = query::LineCache::with_keys(Arc::clone(&keys));
    let (decl_lines, resource_count, trailer): (Vec<String>, usize, Option<String>) =
        match graph.as_ref() {
            None => (Vec::new(), 0, None),
            Some(g) => {
                let named = query::find_names(g, query_str);
                let mut primary: Vec<&graph::GraphName> = Vec::new();
                let mut resource_count = 0usize;
                for n in named.iter() {
                    if query::name_tier(&n.kind) <= 2 {
                        primary.push(n);
                    } else if !resources {
                        resource_count += 1;
                    }
                }
                let pool: Vec<&graph::GraphName> = if resources { named } else { primary };
                // Built only for a pool with a row to print, whose trailer
                // needs its names.
                let index = (!pool.is_empty())
                    .then(|| session::index(&root, g, query::IndexOptions::default()));
                let mut out: Vec<String> = pool
                    .iter()
                    .take(FIND_NAMES_CAP)
                    .map(|n| query::declaration_row(&root, &n.file, n.line, &mut cache))
                    .collect();
                if pool.len() > FIND_NAMES_CAP {
                    out.push(format!(
                        "… +{} more declarations (refine query)",
                        pool.len() - FIND_NAMES_CAP
                    ));
                }
                // The suggestion names the first DECLARATION the answer PRINTS,
                // not the first row: a markup or resource row printed ahead of a
                // code declaration names nothing `read` could open, so it is
                // stepped over rather than standing in for the declaration
                // behind it -- and a declaration the cap dropped is not in the
                // answer at all, so naming it would point at a row the reader
                // cannot see.
                let mut printed = pool.iter().take(FIND_NAMES_CAP);
                let trailer = index.as_deref().and_then(|index| {
                    printed.find_map(|n| crate::render::next_line(&query::find_next(index, n)))
                });
                (out, resource_count, trailer)
            }
        };
    match manifest::find_in(manifest, query_str, &inbound_counts) {
        Ok(r) => {
            let coverage = manifest.map(IndexCoverage::from_manifest);
            let coverage = coverage.unwrap_or_default();
            if !r.hits.is_empty() {
                keys.set_all_current(session::all_current(&root));
            }
            let changed = |file: &str| cache.place_changed(&root, file);
            let answer = find_result_out(
                graph.as_deref(),
                query_str,
                resource_count,
                decl_lines,
                trailer,
                r,
                changed,
            );
            session::settle(&root, &cache);
            finish_query(&root, "find", query_str, start, false, &coverage, answer)
        }
        Err(e) => (EXIT_FAILURE, format!("error: {e}")),
    }
}

// The rendering AND telemetry facts for a `find` answer, derived together at
// the single point the answer is rendered so the telemetry line can never
// disagree with the bytes that went to stdout. `resource_count` is the hits left
// out for want of `--resources`. `changed` says whether a file
// moved on since the map that recorded its purpose and its line.
fn find_result_out(
    graph: Option<&graph::Graph>,
    query_str: &str,
    resource_count: usize,
    decl_lines: Vec<String>,
    trailer: Option<String>,
    r: manifest::FindResult,
    mut changed: impl FnMut(&str) -> bool,
) -> SectionAnswer {
    let subject = Subject::of(decl_lines.len() + r.hits.len(), Seed::Unknown);
    if subject == Subject::Unresolved {
        let out = format!(
            "no matches for \"{}\" (run 'devscout map' if manifest is missing)",
            inline(query_str)
        );
        let outcome = query::Outcome::FallbackAdvised;
        return SectionAnswer::new(EXIT_NO_RESULT, out, outcome, 0, Vec::new())
            .with_subject(subject);
    }
    let cap = if r.fallback {
        FIND_FALLBACK_CAP
    } else {
        FIND_FULL_CAP
    };
    // The rows the answer carried, not the pool they were drawn from: neither
    // "+N more" tail is a row, and each pool holds at most its own cap of them.
    let candidate_count = decl_lines.len().min(FIND_NAMES_CAP) + r.hits.len().min(cap);
    let mut lines: Vec<String> = decl_lines;
    if resource_count > 0 {
        lines.push(format!(
            "+{resource_count} resource-key hits, use --resources"
        ));
    }
    // Every manifest-pool row carries a line too, same as the declaration
    // block above it: the file's own first declaration where the name index
    // has one, line 1 (an always-valid "open the file" anchor) for a file
    // the index carries no declared symbol for at all.
    let decl_line_by_file = graph
        .map(query::first_decl_line_by_file)
        .unwrap_or_default();
    lines.extend(r.hits.iter().take(cap).map(|h| {
        // An absent purpose renders as the literal text "undefined" -- not
        // an empty string. See manifest.rs's `FindHit::purpose` doc comment.
        let purpose = source_line(h.purpose.as_deref().unwrap_or("undefined"));
        let agent = if h.source == "agent" { " [agent]" } else { "" };
        let line = decl_line_by_file.get(&h.path).copied().unwrap_or(1);
        let mark = crate::render::source_suffix("", changed(&h.path));
        format!(
            "{}:{line}: {purpose}{agent}{mark}",
            crate::repo_path::human_path(&h.path)
        )
    }));
    if r.hits.len() > cap {
        lines.push(format!("… +{} more (refine query)", r.hits.len() - cap));
    }
    // Appended last, after every pool's own tail line, so the trailer stays the
    // final stdout line under every combination of flags.
    if let Some(line) = trailer {
        lines.push(line);
    }
    SectionAnswer::new(
        EXIT_OK,
        lines.join("\n"),
        query::Outcome::Hit,
        candidate_count,
        Vec::new(),
    )
}
