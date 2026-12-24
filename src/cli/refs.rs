// The `refs` verb: usage text, argument parsing, and the outcome-to-answer
// mapping every one of its result shapes renders through. `member_models_out`
// and `refs_model_row_count` are shared with `read`, whose own bare-member
// answer is refs' own, unchanged.

use std::path::Path;
use std::time::Instant;

use crate::exit::{EXIT_FAILURE, EXIT_NO_RESULT, EXIT_OK, EXIT_USAGE};
use crate::index_coverage::{Seed, Subject, SymbolKind};
use crate::query;
use crate::render;
use crate::usage::REFS_USAGE;

use super::answer::{
    ambiguous_candidates_out, fallback_advised_out, finish_query, member_ambiguous_out,
    no_symbol_text, with_next_trailer, ZERO_HIT_REFS,
};
use super::args::{first_positional, index_options, output_flags, parse_pick};
use super::root::{require_graph, require_repo};
use super::sections::{self, SectionAnswer};
use super::session::{self, begin_validation};

// The row count `refs`/`read` telemetry reports for a resolved answer: every
// inbound row plus, under `--out`, every outbound row -- the same rows the
// text/JSON renderers already walk, counted here once rather than re-parsed
// out of the rendered answer. The TS tables count too, so a TypeScript answer
// never reports zero rows beside a non-empty table.
pub(crate) fn refs_model_row_count(model: &query::RefsModel) -> usize {
    let mut n = model.inbound.inherits.rows.len()
        + model.inbound.uses_type.rows.len()
        + model.inbound.uses_member.rows.len()
        + ts_row_count(&model.inbound.ts)
        + model.possible_caller_counts().1;
    if let Some(ob) = &model.outbound {
        n += ob.inherits.rows.len()
            + ob.uses_type.rows.len()
            + ob.uses_member.rows.len()
            + ob.imports.rows.len()
            + ts_row_count(&ob.ts);
    }
    n
}

/// Whether an answer of `models` has a row, for the note on what the index
/// leaves out.
pub(crate) fn refs_subject(models: &[query::RefsModel]) -> Subject {
    let declared = models.first().and_then(|model| model.sites.first());
    let kind = models.first().map_or(SymbolKind::Any, |model| {
        SymbolKind::of_declaration(&model.kind)
    });
    Subject::of(
        models.iter().map(query::RefsModel::row_total).sum(),
        Seed::Declared(declared.map(|site| site.file.as_str()), kind),
    )
}

fn ts_row_count<R>(tables: &query::TsTables<R>) -> usize {
    tables.named().iter().map(|(_, t)| t.rows.len()).sum()
}

// The rows of a member answer whose owner is a TypeScript class come from
// Angular templates alone, because the index reads no TypeScript member
// access. The answer says so, so that zero rows never reads as "unused".
const TEMPLATE_READS_NOTE: &str =
    "note: rows are Angular template reads only. TypeScript member reads are not indexed.";

fn template_reads_only(index: &query::GraphIndex, model: &query::RefsModel) -> bool {
    model
        .id
        .rsplit_once('.')
        .and_then(|(owner, _)| index.by_id.get(owner))
        .is_some_and(|&i| crate::parse::ts_grammar_for(&index.graph.defs[i].file).is_some())
}

// A bare member answers with one ordinary refs model per declaring type, so
// each block renders through the very renderer a type uses and `--json` wraps
// those same objects in an array rather than reshaping them. A member the
// graph declares but no verified edge reaches is that same answer with its
// tables empty: the seed resolved, so this is `refs`' own zero hit and not the
// unresolved case `fallback_advised_out` renders.
pub(crate) fn member_models_out(
    index: &query::GraphIndex,
    q: &str,
    json: bool,
    compact: bool,
    models: &[query::RefsModel],
) -> SectionAnswer {
    let (code, outcome) = if models
        .iter()
        .all(|m| m.inbound.uses_member.total == 0 && m.possible_caller_counts().0 == 0)
    {
        (EXIT_NO_RESULT, query::Outcome::ZeroHit)
    } else {
        (EXIT_OK, query::Outcome::Hit)
    };
    // Each member answers for itself; the union is what the answer as a whole
    // suggests, and it is what the text trailer states once, after every block.
    let member_next: Vec<Vec<query::NextArgv>> =
        models.iter().map(|m| query::refs_next(index, m)).collect();
    let union = query::merge_suggestions(member_next.clone());
    let template_only: Vec<bool> = models
        .iter()
        .map(|m| template_reads_only(index, m))
        .collect();
    let out = if json {
        query::json::member_refs_to_json_with_next(
            q,
            models,
            outcome,
            &member_next,
            &union,
            &template_only,
        )
    } else {
        let render: fn(&query::RefsModel) -> String = if compact {
            render::render_refs_compact
        } else {
            render::render_refs_text
        };
        let mut body = models.iter().map(render).collect::<Vec<_>>().join("\n");
        if template_only.contains(&true) {
            body = format!("{}\n{TEMPLATE_READS_NOTE}", body.trim_end_matches('\n'));
        }
        with_next_trailer(body, &union)
    };
    let count = models.iter().map(refs_model_row_count).sum();
    SectionAnswer::new(code, out, outcome, count, union).with_subject(refs_subject(models))
}

// `refs`. Check order: `--compact`+`--json` conflict, then missing query, THEN
// `require_repo`, THEN the graph-present check -- a query run with no repo
// present reports the missing-repo error even if the query itself is also
// absent-adjacent.
pub(crate) fn cmd_refs(
    cwd: &Path,
    args: &[String],
) -> (
    i32,
    String,
    Option<super::external_type_hint::ZeroHitAdvice>,
) {
    let start = Instant::now();
    let (json, compact) = match output_flags("refs", args) {
        Ok(v) => v,
        Err((code, out)) => return (code, out, None),
    };
    let Ok(pick) = parse_pick(args) else {
        return (EXIT_USAGE, REFS_USAGE.to_string(), None);
    };
    let Some(q) = first_positional(args) else {
        return (EXIT_USAGE, REFS_USAGE.to_string(), None);
    };
    let out = args.iter().any(|a| a == "--out");
    // Possible callers have their own budget, lifted by the same existing flag.
    let all_out = args.iter().any(|a| a == "--all");
    let root = match require_repo(cwd) {
        Ok(r) => r,
        Err(e) => return (EXIT_FAILURE, format!("error: {e}"), None),
    };
    // One validation per invocation, opened before any index artifact is read.
    begin_validation(&root, cwd);
    let g = match require_graph(&root) {
        Ok(g) => g,
        Err((code, out)) => return (code, out, None),
    };
    let index = session::index(&root, &g, index_options(args));
    // One cache for the whole answer, so its sections read a file once.
    let mut cache = query::LineCache::for_index(&index);

    let limits = query::RefsLimits {
        out,
        cap: query::DEFAULT_CAP,
        inbound: query::INBOUND_CAP,
        outbound: query::OUTBOUND_CAP,
        all: all_out,
    };
    // A `--pick` answer narrows ONE candidate of an ambiguous seed: a member
    // name several types declare, or a type name several defs carry. Both
    // `--pick <n>` and a `--pick all` section go through the same per-candidate
    // builder below, so the two cannot disagree about a candidate. Without
    // `--pick`, an ambiguous seed still refuses and lists its candidates.
    let answer = match (
        pick,
        query::build_refs_model_in(&index, q, limits, &mut cache),
    ) {
        (Some(pick), query::RefsResult::MemberAmbiguous(candidates)) => {
            let picked = sections::narrow(
                sections::Candidates::from_members(q, &index, &candidates, pick, &mut cache),
                pick,
                json,
                REFS_USAGE,
                |picked| refs_candidate_out(&index, q, json, compact, picked, limits, &mut cache),
            );
            match picked {
                Ok(a) => a,
                Err(e) => return (e.0, e.1, None),
            }
        }
        (Some(pick), query::RefsResult::Ambiguous(ids)) => {
            let picked = sections::narrow(
                sections::Candidates::from_types(q, &index, &ids, pick, &mut cache),
                pick,
                json,
                REFS_USAGE,
                |picked| refs_candidate_out(&index, q, json, compact, picked, limits, &mut cache),
            );
            match picked {
                Ok(a) => a,
                Err(e) => return (e.0, e.1, None),
            }
        }
        (_, result) => refs_answer(&index, q, json, compact, result, &mut cache),
    };

    session::settle(&root, &cache);
    let note = (answer.outcome != query::Outcome::ZeroHit)
        .then(|| super::external_type_hint::advice(&root, &g, q, answer.outcome, ZERO_HIT_REFS));
    let (code, out) = finish_query(&root, "refs", q, start, json, &index.coverage, answer);
    (code, out, note)
}

// One `--pick` candidate's answer: the candidate's own seed run through the
// same model builder the typed seed uses.
fn refs_candidate_out(
    index: &query::GraphIndex,
    q: &str,
    json: bool,
    compact: bool,
    picked: &query::PickedSeed,
    limits: query::RefsLimits,
    cache: &mut query::LineCache,
) -> SectionAnswer {
    let result = query::pick_refs_in(index, picked, limits, cache);
    refs_answer(index, q, json, compact, result, cache)
}

// The rendering AND telemetry facts (`Outcome`, row count, suggestions) for a
// `refs` answer, derived together at the single point the answer is rendered
// so the telemetry line can never disagree with the bytes that went to stdout.
fn refs_answer(
    index: &query::GraphIndex,
    q: &str,
    json: bool,
    compact: bool,
    result: query::RefsResult,
    cache: &mut query::LineCache,
) -> SectionAnswer {
    let partial = match &result {
        query::RefsResult::Resolved(model) => model.reference_coverage_partial(),
        query::RefsResult::Members(models) => models.iter().any(|m| m.reference_coverage_partial()),
        query::RefsResult::Ambiguous(ids) => query::reference_coverage::applicable(index, q, ids),
        query::RefsResult::MemberAmbiguous(candidates) => candidates
            .iter()
            .any(|c| crate::parse::ts_grammar_for(&c.file).is_some()),
        query::RefsResult::NotFound => query::reference_coverage::applicable(index, q, &[]),
    };
    let answer = match result {
        query::RefsResult::NotFound => {
            let (code, out) = fallback_advised_out(q, json, no_symbol_text(q));
            let out = qualify(index, q, &[], out, json);
            SectionAnswer::new(code, out, query::Outcome::FallbackAdvised, 0, Vec::new())
                .with_subject(Subject::of(0, Seed::Unknown))
        }
        query::RefsResult::Ambiguous(ids) => {
            let count = ids.len();
            let (code, out) = ambiguous_candidates_out(index, q, &ids, json, cache);
            let out = qualify(index, q, &ids, out, json);
            SectionAnswer::new(code, out, query::Outcome::Ambiguous, count, Vec::new())
        }
        query::RefsResult::MemberAmbiguous(candidates) => {
            let count = candidates.len();
            let (code, out) = member_ambiguous_out(&index.root, q, &candidates, json, cache);
            let out = if partial {
                query::reference_coverage::qualify(out, json)
            } else {
                out
            };
            SectionAnswer::new(code, out, query::Outcome::Ambiguous, count, Vec::new())
        }
        query::RefsResult::Members(models) => {
            let format = query::Format::of(json, compact);
            compare_members(index, cache, &models, format);
            let mut answer = member_models_out(index, q, json, compact, &models);
            if partial && json {
                answer.out = query::reference_coverage::qualify(answer.out, true);
            }
            answer
        }
        query::RefsResult::Resolved(model) => {
            let format = query::Format::of(json, compact);
            let shown = model.shown_files(format);
            let next = query::refs_next(index, &model);
            session::compare_shown(&index.root, cache, format, &shown, &next);
            let count = refs_model_row_count(&model);
            let out = if json {
                query::json::refs_model_to_json_with_next(&model, &next)
            } else if compact {
                with_next_trailer(render::render_refs_compact(&model), &next)
            } else {
                with_next_trailer(render::render_refs_text(&model), &next)
            };
            let outcome = model.reference_outcome();
            let code = if outcome == query::Outcome::ZeroHit {
                EXIT_NO_RESULT
            } else {
                EXIT_OK
            };
            SectionAnswer::new(code, out, outcome, count, next)
                .with_subject(refs_subject(std::slice::from_ref(&model)))
        }
    };
    answer.with_reference_coverage(partial)
}

/// [`session::compare_shown`] for each owner of a member answer.
pub(crate) fn compare_members(
    index: &query::GraphIndex,
    cache: &mut query::LineCache,
    models: &[query::RefsModel],
    format: query::Format,
) {
    for model in models {
        let next = query::refs_next(index, model);
        session::compare_shown(
            &index.root,
            cache,
            format,
            &model.shown_files(format),
            &next,
        );
    }
}

fn qualify(
    index: &query::GraphIndex,
    q: &str,
    candidates: &[String],
    out: String,
    json: bool,
) -> String {
    if query::reference_coverage::applicable(index, q, candidates) {
        query::reference_coverage::qualify(out, json)
    } else {
        out
    }
}
