use crate::printable::inline;
use crate::query;

use super::blocks::{compact_block, ref_kind_block, ref_kind_block_if_any};
use super::markers::{
    compact_marker, count_suffix, heuristic_suffix, source_suffix, stale_marker, BUS_HOP_UNVERIFIED,
};
use super::ts_tables;

// The first line both `refs` renderers open with: the resolved symbol, its
// kind, and how many inbound references the answer counted against how many it
// printed. `read` splices its own `def:` line in below this one, so the count
// reaches that verb too.
fn refs_head_line(model: &query::RefsModel) -> String {
    let (total, shown) = query::inbound_reference_counts(&model.inbound);
    let label = if model.interface_callers.is_empty() {
        "inbound"
    } else {
        "direct inbound"
    };
    let possible = if model.interface_callers.is_empty() {
        String::new()
    } else {
        let (total, shown, _) = model.possible_caller_counts();
        count_suffix("possible callers", total, shown)
    };
    format!(
        "{}  ({}){}{}",
        crate::repo_path::human_identifier(&model.id),
        inline(&model.kind),
        count_suffix(label, total, shown),
        possible
    )
}

/// One declaring site as a `def:` line shows it.
pub(super) fn site_text(site: &query::DefSite) -> String {
    format!(
        "{}:{}{}",
        crate::repo_path::human_path(&site.file),
        site.line,
        source_suffix("", site.stale)
    )
}

fn sites_text(sites: &[query::DefSite]) -> String {
    sites.iter().map(site_text).collect::<Vec<_>>().join("  ")
}

// The one line that splits an enum's inbound member edges by which MEMBER they
// land on. `refs Toggles` already counted them all under `uses-member`; this
// says how many of that total were member-level and which members carried them,
// which is the half of the answer a caller otherwise has to run a second query
// (or a grep) to get. Printed only for an enum with at least one member-level
// reference, so no other symbol's output moves.
fn member_refs_line(m: &query::MemberRefs) -> String {
    let named = m
        .members
        .iter()
        .map(|e| format!("{} {}", inline(&e.name), e.count))
        .collect::<Vec<_>>()
        .join(", ");
    let more = if m.dropped != 0 {
        format!(" +{} more", m.dropped)
    } else {
        String::new()
    };
    format!(
        "member refs: {} across {} member(s): {named}{more}",
        m.total, m.member_count
    )
}

// One `bus-hop` provenance row: publisher (`file:line`), direction, the
// resolved message, the handler (`to`/`to_file`), the evidence word, and how
// many handlers the message reaches in all -- every fact a bus-hop row must
// show, regardless of which side of the edge the queried symbol sits on (see
// `BusHopRow`'s own doc comment). `handlers` is what separates one route
// from one shared contract every publisher appears to reach. `pub(super)` so
// `render::coverage`'s own `tests` bus table reuses this verbatim rather
// than respelling the disclosure a second time.
pub(super) fn bus_hop_line(r: &query::BusHopRow) -> String {
    format!(
        "{}:{}  {}  message={}  handler={}  handlerFile={}  evidence={}  handlers={}  \
         ({BUS_HOP_UNVERIFIED})",
        crate::repo_path::human_path(&r.file),
        r.line,
        r.direction.as_str(),
        inline(&r.message),
        crate::repo_path::human_identifier(&r.to),
        crate::repo_path::human_path(&r.to_file),
        inline(&r.evidence),
        r.message_handlers
    )
}

/// Renders a reference-query model as human-readable text.
#[allow(
    clippy::too_many_lines,
    reason = "one ordered pass emitting every section of the refs model in the fixed order the text output promises"
)]
pub fn render_refs_text(model: &query::RefsModel) -> String {
    let mut out: Vec<String> = Vec::new();
    out.push(refs_head_line(model));
    out.push(format!("def: {}", sites_text(&model.sites)));

    out.push("inbound:".to_string());
    ref_kind_block(
        &mut out,
        "inherits",
        Some(&model.inbound.inherits),
        |r: &query::InboundRow| {
            format!(
                "{}:{}  inherits{}{}",
                crate::repo_path::human_path(&r.file),
                r.line,
                heuristic_suffix(r.heuristic, r.tier),
                source_suffix(&r.source, r.stale)
            )
        },
    );
    ref_kind_block(
        &mut out,
        "uses-type",
        Some(&model.inbound.uses_type),
        |r: &query::InboundRow| {
            format!(
                "{}:{}  uses-type{}{}",
                crate::repo_path::human_path(&r.file),
                r.line,
                heuristic_suffix(r.heuristic, r.tier),
                source_suffix(&r.source, r.stale)
            )
        },
    );
    ref_kind_block(
        &mut out,
        "uses-member",
        Some(&model.inbound.uses_member),
        |r: &query::InboundRow| {
            format!(
                "{}:{}  uses-member{}{}",
                crate::repo_path::human_path(&r.file),
                r.line,
                heuristic_suffix(r.heuristic, r.tier),
                source_suffix(&r.source, r.stale)
            )
        },
    );
    ref_kind_block_if_any(
        &mut out,
        "implements",
        &model.inbound.implements,
        |r: &query::InboundRow| {
            format!(
                "{}:{}  implements{}",
                crate::repo_path::human_path(&r.file),
                r.line,
                source_suffix(&r.source, r.stale)
            )
        },
    );
    ref_kind_block_if_any(
        &mut out,
        "overrides",
        &model.inbound.overrides,
        |r: &query::InboundRow| {
            format!(
                "{}:{}  overrides{}",
                crate::repo_path::human_path(&r.file),
                r.line,
                source_suffix(&r.source, r.stale)
            )
        },
    );
    ts_tables::inbound_blocks(&mut out, &model.inbound.ts);
    // One trailer for every inbound kind, because they share one cap: the
    // per-kind headers say how much each kind lost, this says what the call as
    // a whole did not return. `--all` lifts this cap too, the same lever the
    // outbound trailer below names, but the text here already reports the true
    // drop count and is unchanged whether or not `--all` is set.
    let inbound_dropped = model.inbound.inherits.dropped
        + model.inbound.uses_type.dropped
        + model.inbound.uses_member.dropped
        + model.inbound.implements.dropped
        + model.inbound.overrides.dropped
        + ts_tables::sums(&model.inbound.ts).2;
    if inbound_dropped != 0 {
        out.push(format!("  +{inbound_dropped} more"));
    }
    if let Some(m) = &model.member_refs {
        out.push(member_refs_line(m));
    }
    // Prints only when the symbol carries at least one bus-hop row -- the
    // same present-only-when-non-empty rule `implements`/`overrides` follow,
    // so a symbol untouched by a bus hop renders exactly as it did before
    // this section existed.
    ref_kind_block_if_any(&mut out, "bus-hop", &model.bus, bus_hop_line);

    if let Some(ob) = &model.outbound {
        out.push("outbound:".to_string());
        ref_kind_block(
            &mut out,
            "inherits",
            Some(&ob.inherits),
            |r: &query::OutboundRow| {
                format!(
                    "{}:{}  inherits  -> {}{}{}",
                    crate::repo_path::human_path(&r.file),
                    r.line,
                    crate::repo_path::human_path(&r.to_file),
                    heuristic_suffix(r.heuristic, r.tier),
                    source_suffix(&r.source, r.stale)
                )
            },
        );
        ref_kind_block(
            &mut out,
            "uses-type",
            Some(&ob.uses_type),
            |r: &query::OutboundRow| {
                format!(
                    "{}:{}  uses-type  -> {}{}{}",
                    crate::repo_path::human_path(&r.file),
                    r.line,
                    crate::repo_path::human_path(&r.to_file),
                    heuristic_suffix(r.heuristic, r.tier),
                    source_suffix(&r.source, r.stale)
                )
            },
        );
        ref_kind_block(
            &mut out,
            "uses-member",
            Some(&ob.uses_member),
            |r: &query::OutboundRow| {
                format!(
                    "{}:{}  uses-member  -> {}{}{}",
                    crate::repo_path::human_path(&r.file),
                    r.line,
                    crate::repo_path::human_path(&r.to_file),
                    heuristic_suffix(r.heuristic, r.tier),
                    source_suffix(&r.source, r.stale)
                )
            },
        );
        ref_kind_block_if_any(
            &mut out,
            "implements",
            &ob.implements,
            |r: &query::OutboundRow| {
                format!(
                    "{}:{}  implements  -> {}{}",
                    crate::repo_path::human_path(&r.file),
                    r.line,
                    crate::repo_path::human_path(&r.to_file),
                    source_suffix(&r.source, r.stale)
                )
            },
        );
        ref_kind_block_if_any(
            &mut out,
            "overrides",
            &ob.overrides,
            |r: &query::OutboundRow| {
                format!(
                    "{}:{}  overrides  -> {}{}",
                    crate::repo_path::human_path(&r.file),
                    r.line,
                    crate::repo_path::human_path(&r.to_file),
                    source_suffix(&r.source, r.stale)
                )
            },
        );
        ref_kind_block(
            &mut out,
            "imports",
            Some(&ob.imports),
            |r: &query::ImportRow| {
                format!(
                    "{}:{}  imports  -> {}{}",
                    crate::repo_path::human_path(&r.file),
                    r.line,
                    inline(&r.target),
                    source_suffix(&r.source, r.stale)
                )
            },
        );
        ts_tables::outbound_blocks(&mut out, &ob.ts);
        // One trailer for every outbound kind, because they share one cap
        // (mirrors the inbound trailer above). Printing only ever happens when
        // `--all` would actually return more rows, so the hint is never dead
        // advice -- true of the inbound trailer above too, which is why that one
        // stays text-only rather than gaining the same hint.
        let outbound_dropped = ob.inherits.dropped
            + ob.uses_type.dropped
            + ob.uses_member.dropped
            + ob.implements.dropped
            + ob.overrides.dropped
            + ob.imports.dropped
            + ts_tables::sums(&ob.ts).2;
        if outbound_dropped != 0 {
            out.push(format!("  +{outbound_dropped} more, use --all"));
        }
    }

    let amb_in = &model.ambiguous.inbound;
    let amb_out = &model.ambiguous.outbound;
    if amb_in.total != 0 || amb_out.total != 0 {
        out.push("ambiguous:".to_string());
        let amb_row = |r: &query::AmbiguousRow| {
            format!(
                "{}:{}  {}  raw=\"{}\"  candidates={}",
                crate::repo_path::human_path(&r.file),
                r.line,
                crate::repo_path::human_identifier(&r.origin),
                inline(&r.raw),
                r.candidate_count
            )
        };
        if amb_in.total != 0 {
            ref_kind_block(&mut out, "inbound", Some(amb_in), amb_row);
        }
        if amb_out.total != 0 {
            ref_kind_block(&mut out, "outbound", Some(amb_out), amb_row);
        }
    }

    if model.manifest_gap != 0 {
        out.push(format!(
            "manifest gap: {} graph file(s) not in manifest",
            model.manifest_gap
        ));
    }
    interface_caller_blocks(&mut out, model, false);
    query::reference_coverage::text(model, &mut out);
    out.join("\n")
}

fn compact_line(
    line: usize,
    heuristic: bool,
    tier: Option<crate::graph::HeuristicTier>,
    stale: bool,
) -> String {
    format!(
        "{line}{}{}",
        compact_marker(heuristic, tier),
        stale_marker(stale)
    )
}

/// `--compact` `refs` rendering.
#[allow(
    clippy::too_many_lines,
    reason = "one ordered pass mirroring render_refs_text's section order in the compact shape"
)]
pub fn render_refs_compact(model: &query::RefsModel) -> String {
    let mut out: Vec<String> = Vec::new();
    out.push(refs_head_line(model));
    out.push(format!("def: {}", sites_text(&model.sites)));

    // `file_of_*` are explicitly typed as `fn(&R) -> &str` (not left to
    // inference) so the closure is assigned its higher-ranked signature
    // (`for<'a> fn(&'a R) -> &'a str`) at the point of declaration --
    // without the annotation, an unannotated `let` binds the closure to
    // one concrete (non-reusable) lifetime instead, which then fails to
    // coerce back down at `compact_block`'s `fn` parameter on the second
    // and later call sites below.
    // The one-character marker is `compact_marker`'s (`x` extension, `h`
    // guess) or `stale_marker`'s (`s`); none collides with a line number, and the run-length collapse
    // treats `5`, `5h` and `5x` as the three distinct entries they are -- a `5x`
    // seen twice reads `5xx2`.
    //
    // Compact groups a file's hits into one `path:line,line` entry, which
    // leaves no slot for a per-hit source line -- the snippet is a
    // default-renderer and `--json` affordance only.
    let file_of_ib: fn(&query::InboundRow) -> &str = |r| r.file.as_str();
    let line_ib = |r: &query::InboundRow| compact_line(r.line, r.heuristic, r.tier, r.stale);
    compact_block(
        &mut out,
        "in:inherits",
        Some(&model.inbound.inherits),
        file_of_ib,
        line_ib,
    );
    compact_block(
        &mut out,
        "in:uses-type",
        Some(&model.inbound.uses_type),
        file_of_ib,
        line_ib,
    );
    compact_block(
        &mut out,
        "in:uses-member",
        Some(&model.inbound.uses_member),
        file_of_ib,
        line_ib,
    );
    compact_block(
        &mut out,
        "in:implements",
        Some(&model.inbound.implements),
        file_of_ib,
        line_ib,
    );
    compact_block(
        &mut out,
        "in:overrides",
        Some(&model.inbound.overrides),
        file_of_ib,
        line_ib,
    );
    ts_tables::compact_blocks(&mut out, "in", &model.inbound.ts, file_of_ib, line_ib);
    // The direction letter ('i'/'o') stands in for the full `in`/`out` word --
    // compact strips message/evidence to the same terse shape every other
    // block here already takes. The trailing '?' is the possible-route
    // marker: every bus-hop row is unverified, and compact mode has no room
    // for the full disclosure text, only a marker plus where to find it.
    let file_of_bus: fn(&query::BusHopRow) -> &str = |r| r.file.as_str();
    let line_bus = |r: &query::BusHopRow| format!("{}{}?", r.line, &r.direction.as_str()[..1]);
    compact_block(
        &mut out,
        "bus-hop (? = possible route, rerun without --compact for the full row)",
        Some(&model.bus),
        file_of_bus,
        line_bus,
    );

    if let Some(ob) = &model.outbound {
        let file_of_ob: fn(&query::OutboundRow) -> &str = |r| r.file.as_str();
        let line_ob = |r: &query::OutboundRow| compact_line(r.line, r.heuristic, r.tier, r.stale);
        compact_block(
            &mut out,
            "out:inherits",
            Some(&ob.inherits),
            file_of_ob,
            line_ob,
        );
        compact_block(
            &mut out,
            "out:uses-type",
            Some(&ob.uses_type),
            file_of_ob,
            line_ob,
        );
        compact_block(
            &mut out,
            "out:uses-member",
            Some(&ob.uses_member),
            file_of_ob,
            line_ob,
        );
        compact_block(
            &mut out,
            "out:implements",
            Some(&ob.implements),
            file_of_ob,
            line_ob,
        );
        compact_block(
            &mut out,
            "out:overrides",
            Some(&ob.overrides),
            file_of_ob,
            line_ob,
        );

        let file_of_imp: fn(&query::ImportRow) -> &str = |r| r.file.as_str();
        let line_imp = |r: &query::ImportRow| compact_line(r.line, false, None, r.stale);
        compact_block(
            &mut out,
            "out:imports",
            Some(&ob.imports),
            file_of_imp,
            line_imp,
        );
        ts_tables::compact_blocks(&mut out, "out", &ob.ts, file_of_ob, line_ob);
    }

    let amb_in = &model.ambiguous.inbound;
    let amb_out = &model.ambiguous.outbound;
    let file_of_amb: fn(&query::AmbiguousRow) -> &str = |r| r.file.as_str();
    let line_amb =
        |r: &query::AmbiguousRow| format!("{}(candidates={})", r.line, r.candidate_count);
    compact_block(&mut out, "amb:in", Some(amb_in), file_of_amb, line_amb);
    compact_block(&mut out, "amb:out", Some(amb_out), file_of_amb, line_amb);

    // The missing-table tolerance documented at the top of this file is what an
    // absent `outbound` falls through here: the three outbound tables plus
    // imports contribute nothing to any of the three sums when the caller did not
    // ask for them.
    let ob = model.outbound.as_ref();
    let ob_sum = |f: fn(&query::OutboundTables) -> usize| ob.map_or(0, f);
    let (ts_total, ts_shown, ts_dropped) = ts_tables::sums(&model.inbound.ts);
    let edges = ts_total
        + model.inbound.inherits.total
        + model.inbound.uses_type.total
        + model.inbound.uses_member.total
        + model.inbound.implements.total
        + model.inbound.overrides.total
        + model.bus.total
        + ob_sum(|o| {
            o.inherits.total
                + o.uses_type.total
                + o.uses_member.total
                + o.implements.total
                + o.overrides.total
                + o.imports.total
                + ts_tables::sums(&o.ts).0
        });
    let shown = ts_shown
        + model.inbound.inherits.rows.len()
        + model.inbound.uses_type.rows.len()
        + model.inbound.uses_member.rows.len()
        + model.inbound.implements.rows.len()
        + model.inbound.overrides.rows.len()
        + model.bus.rows.len()
        + ob_sum(|o| {
            o.inherits.rows.len()
                + o.uses_type.rows.len()
                + o.uses_member.rows.len()
                + o.implements.rows.len()
                + o.overrides.rows.len()
                + o.imports.rows.len()
                + ts_tables::sums(&o.ts).1
        });
    let dropped = ts_dropped
        + model.inbound.inherits.dropped
        + model.inbound.uses_type.dropped
        + model.inbound.uses_member.dropped
        + model.inbound.implements.dropped
        + model.inbound.overrides.dropped
        + model.bus.dropped
        + ob_sum(|o| {
            o.inherits.dropped
                + o.uses_type.dropped
                + o.uses_member.dropped
                + o.implements.dropped
                + o.overrides.dropped
                + o.imports.dropped
                + ts_tables::sums(&o.ts).2
        });
    let ambiguous = amb_in.total + amb_out.total;
    let gap = if model.manifest_gap != 0 {
        format!(" gap={}", model.manifest_gap)
    } else {
        String::new()
    };
    // Same fact as the default renderer's line, spelled the way every other
    // compact block is: `name=count`, no prose, and absent entirely when there is
    // nothing to say.
    if let Some(m) = &model.member_refs {
        let named = m
            .members
            .iter()
            .map(|e| format!("{}={}", inline(&e.name), e.count))
            .collect::<Vec<_>>()
            .join(",");
        let more = if m.dropped != 0 {
            format!(",+{}", m.dropped)
        } else {
            String::new()
        };
        out.push(format!("mem: {named}{more}"));
    }
    out.push(format!(
        "summary: edges={edges} shown={shown} dropped={dropped} ambiguous={ambiguous}{gap}"
    ));
    interface_caller_blocks(&mut out, model, true);
    query::reference_coverage::text(model, &mut out);
    out.join("\n")
}

fn interface_caller_blocks(out: &mut Vec<String>, model: &query::RefsModel, compact: bool) {
    if model.interface_callers.is_empty() {
        return;
    }
    for group in &model.interface_callers {
        out.push(format!(
            "interface member: {}",
            crate::repo_path::human_identifier(&group.interface_member)
        ));
        out.push(format!("  def: {}", sites_text(&group.sites)));
        let t = &group.callers;
        out.push(format!(
            "  possible callers: total={} shown={} dropped={}",
            t.total,
            t.rows.len(),
            t.dropped
        ));
        if compact {
            compact_block(
                out,
                "possible:uses-member",
                Some(t),
                |r| &r.file,
                |r| compact_line(r.line, r.heuristic, r.tier, r.stale),
            );
        } else {
            for r in &t.rows {
                out.push(format!(
                    "    {}:{}  possible uses-member{}{}",
                    crate::repo_path::human_path(&r.file),
                    r.line,
                    heuristic_suffix(r.heuristic, r.tier),
                    source_suffix(&r.source, r.stale)
                ));
            }
        }
    }
    let (total, shown, dropped) = model.possible_caller_counts();
    out.push(format!(
        "possible callers summary: total={total} shown={shown} dropped={dropped}"
    ));
}
