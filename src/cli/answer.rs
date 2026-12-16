// The shared shape every verb's answer funnels through: the zero-hit exit
// code and its stderr note, the freshness warning, the two ambiguous-outcome
// renderers, the not-found fallback, and the one telemetry call every
// resolved query makes.

use std::path::Path;
use std::time::Instant;

use crate::exit::{EXIT_FAILURE, EXIT_NO_RESULT};
use crate::freshness::FreshnessState;
use crate::index_coverage::{self, IndexCoverage};
use crate::printable::inline;
use crate::query;
use crate::query::json::J;
use crate::suggest;
use crate::telemetry;

use super::root::require_repo;
use super::sections::SectionAnswer;
use super::session;

// These four notes go to STDERR, never stdout, so a zero hit leaves stdout
// exactly as empty as it was -- a caller parsing stdout sees no difference, and
// the note is advice for a human reader.
pub(crate) const ZERO_HIT_FIND: &str = "devscout find: zero hits — the manifest was searched and nothing matched. Not an error; fall back to text search (rg/grep) rather than rephrasing.";
pub(crate) const ZERO_HIT_REFS: &str = "devscout refs: zero hits — the graph was searched and no symbol matched. Not an error; fall back to text search (rg/grep) rather than rephrasing.";
pub(crate) const ZERO_HIT_READ: &str = "devscout read: zero hits — the graph was searched and no symbol matched. Not an error; fall back to text search (rg/grep) rather than rephrasing.";
pub(crate) const ZERO_HIT_IMPACT: &str = "devscout impact: zero hits — the graph was searched and no affected file came back. Not an error; fall back to text search (rg/grep) rather than rephrasing.";
pub(crate) const ZERO_HIT_TESTS: &str = "devscout tests: zero hits — the graph was searched and no symbol matched. Not an error; fall back to text search (rg/grep) rather than rephrasing.";

// The one place a zero-hit line is emitted. The "did you mean" candidates extend
// that same note rather than adding a second one; `query` carries the name the
// caller asked for on the two verbs that offer them and is `None` on the two that
// do not. A `None` note is a verb declining the advice: its answer resolved and
// is merely empty, so pointing at a text search would send the caller after
// something the graph has already answered. The line goes into `stderr`, the
// call's own stderr bytes.
pub(crate) fn emit_zero_hit_note(
    stderr: &mut String,
    code: i32,
    note: Option<&super::external_type_hint::ZeroHitAdvice>,
    cwd: &Path,
    query: Option<&str>,
) {
    let Some(note) = note else { return };
    if code != EXIT_NO_RESULT {
        return;
    }
    let mut text = String::from(note.note);
    if let Some(hint) = &note.hint {
        text.push('\n');
        text.push_str(hint);
    }
    let rows = if note.hint.is_none() {
        query.map(|q| nearest_names(cwd, q)).unwrap_or_default()
    } else {
        Vec::new()
    };
    if !rows.is_empty() {
        text.push_str("\ndid you mean:");
        for row in rows {
            text.push('\n');
            text.push_str(&row);
        }
    }
    stderr.push_str(&text);
    stderr.push('\n');
}

// Query-time index freshness, `find`/`refs`/`read`/`impact`/`tests` only: `map`
// just rebuilt the index and has nothing to say about it being stale relative to
// itself. Root resolution mirrors `require_repo`'s plain climb, never
// `require_repo_for_path`'s argument-named-file fallback. Called BEFORE
// `emit_zero_hit_note` so the two lines land on stderr in a fixed order when
// both fire for the same query. Writes only into `stderr`, the call's own
// stderr bytes, and never changes the exit code.
pub(crate) fn emit_freshness_warning(stderr: &mut String, cwd: &Path) {
    let Some(root) = crate::repo::resolve_root(cwd) else {
        return;
    };
    // The verb's own validation when it opened one at this root; otherwise this
    // invocation never reached a verb, and the check runs here, once.
    let validation =
        session::validation_for(&root).unwrap_or_else(|| session::fallback_validation(&root, cwd));
    let Some(warning) = validation.warning else {
        return;
    };
    stderr.push_str(&warning);
    stderr.push('\n');
}

// Suggestions use the same graph as the answer so they describe the same generation.
fn nearest_names(cwd: &Path, query: &str) -> Vec<String> {
    let Ok(root) = require_repo(cwd) else {
        return Vec::new();
    };
    let Some(g) = session::graph(&root) else {
        return Vec::new();
    };
    suggest::suggestion_lines(&g.names, query)
}

// The one JSON envelope both ambiguous answers share, so an ambiguous type and
// an ambiguous member never drift into two shapes a consumer must tell apart:
// only the candidate objects differ, each in its renderer's own vocabulary.
fn ambiguous_json(q: &str, candidates: Vec<J>) -> String {
    J::Obj(vec![
        ("schema_version", J::UInt(query::SCHEMA_VERSION)),
        (
            "outcome",
            J::Str(query::Outcome::Ambiguous.as_str().to_string()),
        ),
        ("query", J::Str(q.to_string())),
        ("candidates", J::Arr(candidates)),
    ])
    .to_json_string()
}

// The refusal's own candidate objects, one per row, in the SAME order the
// rows print -- both are built from `query::pick`'s own refusal order, so the
// list a caller reads and the numbers `--pick` answers with cannot disagree.
pub(crate) fn type_candidate_object(index: &query::GraphIndex, id: &str, stale: bool) -> J {
    let d = query::candidate_def(index, id);
    let mut fields = vec![
        ("id", crate::query::json::identifier_json(id)),
        ("file", crate::query::json::path_json(&d.file)),
        ("line", J::UInt(d.line as u64)),
        ("kind", J::Str(d.kind.clone())),
    ];
    fields.extend(stale.then_some(("stale", J::Bool(true))));
    J::Obj(fields)
}

/// A candidate row as text shows it, with the mark of a changed file.
pub(crate) fn marked_row(row: String, stale: bool) -> String {
    row + &crate::render::source_suffix("", stale)
}

// One member candidate as the refusal's own JSON object.
pub(crate) fn member_candidate_object(c: &query::MemberCandidate, stale: bool) -> J {
    let mut fields = vec![
        ("owner", crate::query::json::identifier_json(&c.owner)),
        ("name", J::Str(c.name.clone())),
        ("file", crate::query::json::path_json(&c.file)),
        ("line", J::UInt(c.line as u64)),
    ];
    fields.extend(stale.then_some(("stale", J::Bool(true))));
    J::Obj(fields)
}

// Shared by the four graph-reading verbs -- the "never guess" house rule: name
// every candidate's `{id, def site, kind}` and exit 1. `--compact` is inert here
// (a candidate list has no wide form to narrow); `--json` carries the same facts
// under `member_ambiguous_out`'s own keys.
pub(crate) fn ambiguous_candidates_out(
    index: &query::GraphIndex,
    q: &str,
    ids: &[String],
    json: bool,
    cache: &mut query::LineCache,
) -> (i32, String) {
    let ordered = query::type_candidates_in_refusal_order(index, ids);
    if json {
        let candidates = ordered
            .iter()
            .map(|id| {
                let file = &query::candidate_def(index, id).file;
                type_candidate_object(index, id, cache.place_changed(&index.root, file))
            })
            .collect();
        return (EXIT_FAILURE, ambiguous_json(q, candidates));
    }
    let mut out = vec![format!(
        "ambiguous symbol \"{}\" — {} candidates:",
        inline(q),
        ordered.len()
    )];
    out.extend(ordered.iter().map(|id| {
        let d = query::candidate_def(index, id);
        let stale = cache.place_changed(&index.root, &d.file);
        marked_row(query::type_candidate_row(id, d), stale)
    }));
    (EXIT_FAILURE, out.join("\n"))
}

// Renders a member-ambiguous outcome (`RefsResult::MemberAmbiguous` and its
// mirrors on `read`/`impact`/`tests`): one row per candidate, its declaring
// type, file and line -- NEVER the bare `{id, def site, kind}` list
// `ambiguous_candidates_out` renders for an ambiguous TYPE name. Both outcomes
// answer under the same JSON keys, so a caller branching on `outcome` reads
// either without knowing which kind of name it asked about.
pub(crate) fn member_ambiguous_out(
    root: &Path,
    q: &str,
    candidates: &[query::MemberCandidate],
    json: bool,
    cache: &mut query::LineCache,
) -> (i32, String) {
    let mut changed = |c: &query::MemberCandidate| cache.place_changed(root, &c.file);
    if json {
        let rows = candidates
            .iter()
            .map(|c| member_candidate_object(c, changed(c)))
            .collect();
        return (EXIT_FAILURE, ambiguous_json(q, rows));
    }
    let mut out = vec![format!(
        "ambiguous member \"{}\" — {} candidates:",
        inline(q),
        candidates.len()
    )];
    out.extend(
        candidates
            .iter()
            .map(|c| marked_row(query::member_candidate_row(c), changed(c))),
    );
    (EXIT_FAILURE, out.join("\n"))
}

/// The text answer for a seed that names nothing in the graph.
pub(crate) fn no_symbol_text(q: &str) -> String {
    format!("no symbol matches \"{}\"", inline(q))
}

// Renders a fully-unresolved query (`NotFound` on every one of `refs`/`read`/
// `impact`/`tests`): `plain` unchanged under text/`--compact` -- the exact
// bytes these verbs always printed here -- and, only under `--json`, a small
// object naming the outcome. No JSON shape existed for this case before, so
// this is additive the same way `member_ambiguous_out`'s JSON arm is.
pub(crate) fn fallback_advised_out(q: &str, json: bool, plain: String) -> (i32, String) {
    if json {
        let out = J::Obj(vec![
            ("schema_version", J::UInt(query::SCHEMA_VERSION)),
            (
                "outcome",
                J::Str(query::Outcome::FallbackAdvised.as_str().to_string()),
            ),
            ("query", J::Str(q.to_string())),
        ])
        .to_json_string();
        (EXIT_NO_RESULT, out)
    } else {
        (EXIT_NO_RESULT, plain)
    }
}

// `freshness`'s own JSON shape: `state` first (`"fresh"`/`"stale"`/
// `"unknown"`), then the fields that state alone carries. `Stale`'s
// `indexedHead`/`currentHead` mirror `freshness_warning`'s own truncated
// stderr wording in spirit but are written full-length here -- a
// programmatic consumer should not have to guess where a short hash was cut.
// `pub(crate)`: the fact export states the same freshness the queries answer
// with, through this one renderer, so the two can never drift apart.
pub(crate) fn freshness_json(state: &FreshnessState) -> J {
    match state {
        FreshnessState::Fresh => J::Obj(vec![("state", J::Str("fresh".to_string()))]),
        FreshnessState::Stale {
            indexed_head,
            current_head,
            changed_files,
        } => J::Obj(vec![
            ("state", J::Str("stale".to_string())),
            ("indexedHead", J::Str(indexed_head.clone())),
            ("currentHead", J::Str(current_head.clone())),
            ("changedFiles", J::UInt(*changed_files as u64)),
        ]),
        FreshnessState::Unknown { reason } => J::Obj(vec![
            ("state", J::Str("unknown".to_string())),
            ("reason", J::Str(reason.as_str().to_string())),
        ]),
    }
}

// Appends the `next:` trailer to a rendered answer, or returns it untouched
// when nothing survived the suggestion list's own resolve check. The trailer
// is stdout's last line, so a renderer never has to know it exists -- and
// `--json`, which carries the same suggestions as a key instead, never calls
// this.
pub(crate) fn with_next_trailer(out: String, next: &[Vec<String>]) -> String {
    match crate::render::next_line(next) {
        Some(line) => format!("{out}\n{line}"),
        None => out,
    }
}

// Splices a top-level key onto an already-rendered `--json` answer, as its
// new last key -- `freshness` after `outcome`, then `indexCoverage` -- string surgery on the
// finished object rather than a second pass through the `J` tree, because
// every caller here already rendered a complete, correct object of its own
// and re-building it from scratch risks a byte drift the existing builders
// do not have today. Safe because every `--json` answer this crate renders
// is exactly one top-level object (`J::Obj(...).to_json_string()`), which
// always ends in exactly one `}` and never in trailing whitespace.
pub(super) fn append_key(out: &str, key: &str, value: &J) -> String {
    debug_assert!(
        out.ends_with('}'),
        "a --json answer must be exactly one top-level object: {out}"
    );
    let mut spliced = out.strip_suffix('}').unwrap_or(out).to_string();
    spliced.push_str(&format!(",\"{key}\":"));
    spliced.push_str(&value.to_json_string());
    spliced.push('}');
    spliced
}

// The stdout line of a text answer from an index that files have moved away
// from. A reader of stdout alone would take the rows for current; `--json`
// says the same in its `freshness` key.
fn stale_note(state: &FreshnessState) -> Option<String> {
    match state {
        FreshnessState::Stale { changed_files, .. } if *changed_files > 0 => {
            let files = if *changed_files == 1 { "file" } else { "files" };
            Some(format!(
                "index is stale: {changed_files} {files} changed since map; rebuild with devscout map"
            ))
        }
        _ => None,
    }
}

// The one telemetry call every query verb makes, taking the rendered answer
// whole: the outcome and count recorded are the ones that answer carries, so a
// record can never describe a different answer than the caller was handed.
// `json` gates the `freshness` splice: only a `--json` answer is a single
// top-level object this can safely append to, and `find` (which never
// produces one) always passes `false`. A text answer states a stale index in
// one line instead. The note on what the index leaves out goes in here too, for
// every verb and both modes. All of them are added BEFORE the
// telemetry call so `result_bytes` counts what is actually printed.
pub(crate) fn finish_query(
    root: &Path,
    verb: &'static str,
    seed: &str,
    start: Instant,
    json: bool,
    coverage: &IndexCoverage,
    answer: SectionAnswer,
) -> (i32, String) {
    let mut out = answer.out;
    let state = session::validation_for(root)
        .unwrap_or_else(|| session::fallback_validation(root, root))
        .state;
    if json {
        out = append_key(&out, "freshness", &freshness_json(&state));
        if let Some(note) = index_coverage::json_value(coverage, &answer.subject) {
            out = append_key(&out, "indexCoverage", &note);
        }
    } else {
        out = index_coverage::with_text_note(out, stale_note(&state));
        let note = index_coverage::text_line(coverage, &answer.subject);
        out = index_coverage::with_text_note(out, note);
    }
    telemetry::record(
        root,
        &telemetry::QueryEvent {
            verb,
            seed,
            outcome: answer.outcome,
            candidate_count: answer.count,
        },
        start.elapsed(),
        out.len(),
    );
    (answer.code, out)
}
