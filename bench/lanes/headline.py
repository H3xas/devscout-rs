"""Agent-outcome headline: coverage, cost, judge verdicts and registered predictions.

Inputs are the preregistration, the sealed truth per ticket, one lane record per registered
lane and the unblinded judge verdicts. Every registered lane must have a record and every
non-void lane a verdict; a lane whose recorded session start (model, tool set, MCP servers)
differs from its registered arm is refused rather than graded. Only the registered agentic
arms (`index`, `none`, plus the void control) are accepted, so no scripted-grid arm can enter
these tables, and no payload-byte figure is computed or rendered here: cost is the session's
own context-token counter.

Per lane: file coverage (share of sealed change-site files the final diff touches), hunk
coverage, graph-only coverage, context tokens summed over turns, turns, median context per
turn. Stopped lanes are graded like any other and counted. A lane whose tools reached outside
its clone is an integrity breach: reported, and left out of every aggregate. A lane whose commands
the classifier could not read is left out in the same way, with a count per arm. A ticket whose void
run reaches the registered void threshold is reported apart and left out of the headline.

Prediction predicates (machine-readable, evaluated over the included tickets):

Comparative form:
    {"metric": M, "stat": "median", "scope": "each_ticket" | "at_least_n_tickets", "n": N,
     "compare": {"arm_a": A, "arm_b": B, "op": OP, "margin": X, "mode": "abs" | "ratio"}}
  Per ticket, a = the ticket's median of M for arm A and b for arm B (for
  judge_correct_or_partial, the count of correct or partial runs). mode "abs" tests
  (a - b) OP X; mode "ratio" tests (a / b) OP X, with a / 0 read as 1 when a is 0 and as
  infinity otherwise. "each_ticket" holds when every ticket with both values holds (and at
  least one has them); "at_least_n_tickets" holds when at least N tickets hold.

Absolute form:
    {"metric": M, "arm": A, "ticket": T (optional), "op": OP, "value": X}
  With T, the value is that ticket's median of M for arm A. Without it, the median over every
  run of A in the included tickets (for judge_correct_or_partial, the total count).

M is one of file_coverage, hunk_coverage, graph_only_coverage, context_total, turns,
judge_correct_or_partial; OP is one of >, >=, <, <=. A value that cannot be computed makes the
predicate MISS.
"""

import json
import math
import operator
import statistics

import markers
from lanes import coverage, record

SCHEMA = "headline/1"
AGENTIC_ARMS = ("index", "none")
METRICS = ("file_coverage", "hunk_coverage", "graph_only_coverage", "context_total", "turns",
           "judge_correct_or_partial")
OPS = {">": operator.gt, ">=": operator.ge, "<": operator.lt, "<=": operator.le}
SECTIONS = ("agent-outcome-headline", "agent-outcome-per-ticket", "agent-outcome-predictions",
            "agent-outcome-void", "agent-outcome-judge")


class HeadlineError(ValueError):
    pass


def _lane_arm(prereg, rec):
    arm = rec.get("arm")
    if arm not in tuple(prereg["arms"]) + ("void",):
        raise HeadlineError(f"{rec.get('lane')}: arm {arm!r} is not a registered agentic arm")
    return arm


def _check_init(prereg, rec, arm):
    init = rec.get("init")
    if not isinstance(init, dict):
        raise HeadlineError(f"{rec['lane']}: no session start event")
    want = prereg["arm_tools"][arm]["tools"]
    if init.get("model") != prereg["model"]:
        raise HeadlineError(f"{rec['lane']}: model {init.get('model')!r} is not the registered model")
    if set(init.get("tools") or []) != set(want):
        raise HeadlineError(f"{rec['lane']}: tools {sorted(init.get('tools') or [])} differ from the "
                            f"registered {sorted(want)}")
    if init.get("mcp_servers"):
        raise HeadlineError(f"{rec['lane']}: MCP servers present at session start")


def _lane_metrics(rec, truth, verdict):
    touched = rec.get("touched_files") or []
    usage = rec.get("usage") or []
    return {
        "lane": rec["lane"],
        "file_coverage": coverage.file_coverage(truth["files"], touched),
        "hunk_coverage": coverage.hunk_coverage(truth["hunks"], rec.get("hunks") or {}),
        "graph_only_coverage": coverage.subset_coverage(truth["graph_only"], touched),
        "context_total": rec.get("context_total"),
        "turns": rec.get("turns"),
        "context_per_turn": statistics.median([u["context"] for u in usage]) if usage else None,
        "stopped": rec.get("state") == "stopped",
        "verdict": verdict,
    }


def _judge_counts(runs):
    return {v: sum(1 for r in runs if r["verdict"] == v) for v in ("correct", "partial", "wrong")}


def _arm_summary(runs):
    return {
        "runs": len(runs),
        "file_coverage": coverage.summarize([r["file_coverage"] for r in runs]),
        "hunk_coverage": coverage.summarize([r["hunk_coverage"] for r in runs]),
        "graph_only_coverage": coverage.summarize([r["graph_only_coverage"] for r in runs]),
        "context_total": coverage.summarize([r["context_total"] for r in runs]),
        "turns": coverage.summarize([r["turns"] for r in runs]),
        "context_per_turn": coverage.summarize([r["context_per_turn"] for r in runs]),
        "stopped": sum(1 for r in runs if r["stopped"]),
        "judge": _judge_counts(runs),
    }


def build(prereg, truths, records, verdicts):
    bad = [a for a in prereg["arms"] if a not in AGENTIC_ARMS]
    if bad:
        raise HeadlineError(f"arms {bad} are not agentic arms")
    by_lane = {}
    for rec in records:
        if rec.get("lane") in by_lane:
            raise HeadlineError(f"{rec.get('lane')}: two records")
        arm = _lane_arm(prereg, rec)
        if rec.get("ticket") not in prereg["tickets"]:
            raise HeadlineError(f"{rec.get('lane')}: ticket {rec.get('ticket')!r} is not registered")
        _check_init(prereg, rec, arm)
        by_lane[rec["lane"]] = rec
    missing = [l for l in prereg["lane_order"] if l not in by_lane]
    extra = sorted(set(by_lane) - set(prereg["lane_order"]))
    if missing or extra:
        raise HeadlineError(f"lane records missing {missing}, unregistered {extra}")

    per_ticket, void, breaches = {}, {}, []
    for g in prereg["tickets"]:
        truth = truths[g]
        arms = {a: [] for a in prereg["arms"]}
        for lane in prereg["lane_order"]:
            rec = by_lane[lane]
            if rec["ticket"] != g:
                continue
            if (rec.get("integrity") or {}).get("classifier_error"):
                breaches.append(lane)
                if rec["arm"] == "void":
                    void[g] = {"lane": lane, "coverage": None, "threshold": prereg["void_threshold"],
                               "excluded": False}
                continue
            if rec["arm"] == "void":
                cov = coverage.void_coverage(truth["files"], rec.get("void_answer") or [])
                void[g] = {"lane": lane, "coverage": cov, "threshold": prereg["void_threshold"],
                           "excluded": cov is not None and cov >= prereg["void_threshold"]}
                continue
            if lane not in verdicts:
                raise HeadlineError(f"{lane}: no judge verdict")
            if (rec.get("integrity") or {}).get("outside_paths", 0) > 0:
                breaches.append(lane)
                continue
            arms[rec["arm"]].append(_lane_metrics(rec, truth, verdicts[lane]["verdict"]))
        summaries = {a: _arm_summary(runs) for a, runs in arms.items()}
        paired = {}
        if "index" in arms and "none" in arms:
            for m in ("file_coverage", "hunk_coverage", "graph_only_coverage", "context_total"):
                a, b = summaries["index"][m]["median"], summaries["none"][m]["median"]
                paired[m] = None if a is None or b is None else a - b
        per_ticket[g] = {"arms": summaries, "paired": paired, "_runs": arms}
        void.setdefault(g, {"lane": None, "coverage": None, "threshold": prereg["void_threshold"],
                            "excluded": False})

    included = [g for g in prereg["tickets"] if not void[g]["excluded"]]
    pooled = {a: [r for g in included for r in per_ticket[g]["_runs"][a]] for a in prereg["arms"]}
    arms_out = {}
    for a, runs in pooled.items():
        s = _arm_summary(runs)
        s["tickets_included"] = len(included)
        arms_out[a] = s

    predictions = [_evaluate(p, per_ticket, pooled, included) for p in prereg.get("predictions", [])]
    for g in per_ticket:
        per_ticket[g].pop("_runs")
    result = {
        "schema": SCHEMA,
        "tree": prereg["tree"], "model": prereg["model"], "effort": prereg["effort"],
        "cli_version": prereg.get("cli_version"),
        "tickets": per_ticket, "void": void, "included_tickets": included,
        "excluded_tickets": [g for g in prereg["tickets"] if void[g]["excluded"]],
        "integrity_breaches": sorted(breaches),
        "arms": arms_out, "predictions": predictions,
    }
    if prereg.get("classifier_rule") or any((rec.get("integrity") or {}).get("classifier_error")
                                            for rec in by_lane.values()):
        result["classifier_flags_by_arm"] = record.classifier_flags(by_lane.values())
    return result


def _ticket_value(per_ticket, g, arm, metric):
    runs = per_ticket[g]["_runs"].get(arm)
    if runs is None:
        return None
    if metric == "judge_correct_or_partial":
        return sum(1 for r in runs if r["verdict"] in ("correct", "partial"))
    return coverage.summarize([r[metric] for r in runs])["median"]


def _pooled_value(pooled, arm, metric):
    runs = pooled.get(arm)
    if runs is None:
        return None
    if metric == "judge_correct_or_partial":
        return sum(1 for r in runs if r["verdict"] in ("correct", "partial"))
    return coverage.summarize([r[metric] for r in runs])["median"]


def _ratio(a, b):
    if b == 0:
        return 1.0 if a == 0 else math.inf
    return a / b


def _evaluate(pred, per_ticket, pooled, included):
    p = pred.get("predicate") or {}
    metric = p.get("metric")
    if metric not in METRICS:
        raise HeadlineError(f"{pred.get('id')}: unknown metric {metric!r}")
    if "compare" in p:
        c = p["compare"]
        op = OPS.get(c.get("op"))
        if op is None or c.get("mode", "abs") not in ("abs", "ratio"):
            raise HeadlineError(f"{pred.get('id')}: bad comparison {c!r}")
        results = {}
        for g in included:
            a = _ticket_value(per_ticket, g, c["arm_a"], metric)
            b = _ticket_value(per_ticket, g, c["arm_b"], metric)
            if a is None or b is None:
                continue
            x = a - b if c.get("mode", "abs") == "abs" else _ratio(a, b)
            results[g] = {"a": a, "b": b, "value": "inf" if math.isinf(x) else x,
                          "holds": bool(op(x, c["margin"]))}
        holding = sum(1 for r in results.values() if r["holds"])
        scope = p.get("scope", "each_ticket")
        if scope == "each_ticket":
            ok = bool(results) and holding == len(results)
        elif scope == "at_least_n_tickets":
            ok = holding >= int(p["n"])
        else:
            raise HeadlineError(f"{pred.get('id')}: unknown scope {scope!r}")
        detail = f"{holding} of {len(results)} tickets hold"
        return {"id": pred["id"], "text": pred.get("text", ""), "verdict": "HOLD" if ok else "MISS",
                "detail": detail, "per_ticket": results}
    op = OPS.get(p.get("op"))
    if op is None or "arm" not in p or "value" not in p:
        raise HeadlineError(f"{pred.get('id')}: bad absolute predicate {p!r}")
    if p.get("ticket"):
        value = _ticket_value(per_ticket, p["ticket"], p["arm"], metric) if p["ticket"] in per_ticket else None
    else:
        value = _pooled_value(pooled, p["arm"], metric)
    ok = value is not None and bool(op(value, p["value"]))
    return {"id": pred["id"], "text": pred.get("text", ""), "verdict": "HOLD" if ok else "MISS",
            "detail": f"actual {_fmt(value)}", "per_ticket": {}}


def dumps(headline):
    return json.dumps(headline, indent=2, sort_keys=True, allow_nan=False) + "\n"


def _fmt(v, digits=3):
    if v is None:
        return "—"
    if isinstance(v, float) and math.isinf(v):
        return "inf"
    if isinstance(v, int) or (isinstance(v, float) and v.is_integer() and abs(v) >= 10):
        return str(int(v))
    return f"{v:.{digits}f}"


def _cov(s):
    if s["median"] is None:
        return "—"
    return f"{_fmt(s['median'])} ({_fmt(s['min'])}–{_fmt(s['max'])})"


def _judge(j):
    return f"{j['correct']} / {j['partial']} / {j['wrong']}"


def render_sections(h):
    arms = sorted(h["arms"])
    lines = [f"Measured tree `{h['tree']['ref']}`; included tickets: {', '.join(h['included_tickets']) or 'none'}.",
             "", "| Arm | Runs | File coverage, median (range) | Hunk coverage | Graph-only coverage | "
             "Context tokens per run, median | Turns, median | Context tokens per turn, median | "
             "Judge correct / partial / wrong | Stopped |",
             "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |"]
    for a in arms:
        s = h["arms"][a]
        lines.append(f"| `{a}` | {s['runs']} | {_cov(s['file_coverage'])} | {_fmt(s['hunk_coverage']['median'])} | "
                     f"{_fmt(s['graph_only_coverage']['median'])} | {_fmt(s['context_total']['median'])} | "
                     f"{_fmt(s['turns']['median'])} | {_fmt(s['context_per_turn']['median'])} | "
                     f"{_judge(s['judge'])} | {s['stopped']} |")
    headline_body = "\n".join(lines) + "\n"

    lines = ["| Ticket | Arm | File coverage, median (range) | Hunk coverage | Graph-only coverage | "
             "Context tokens per run, median (range) | Turns, median | Judge correct / partial / wrong | Stopped |",
             "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"]
    for g in sorted(h["tickets"]):
        for a in sorted(h["tickets"][g]["arms"]):
            s = h["tickets"][g]["arms"][a]
            lines.append(f"| {g} | `{a}` | {_cov(s['file_coverage'])} | {_fmt(s['hunk_coverage']['median'])} | "
                         f"{_fmt(s['graph_only_coverage']['median'])} | {_cov(s['context_total'])} | "
                         f"{_fmt(s['turns']['median'])} | {_judge(s['judge'])} | {s['stopped']} |")
    lines += ["", "Paired per-ticket differences of medians, `index` minus `none`:", "",
              "| Ticket | File coverage | Hunk coverage | Graph-only coverage | Context tokens per run |",
              "| --- | --- | --- | --- | --- |"]
    for g in sorted(h["tickets"]):
        d = h["tickets"][g]["paired"]
        lines.append(f"| {g} | {_fmt(d.get('file_coverage'))} | {_fmt(d.get('hunk_coverage'))} | "
                     f"{_fmt(d.get('graph_only_coverage'))} | {_fmt(d.get('context_total'))} |")
    per_ticket_body = "\n".join(lines) + "\n"

    lines = ["| Id | Prediction | Verdict | Detail |", "| --- | --- | --- | --- |"]
    for p in h["predictions"]:
        lines.append(f"| {p['id']} | {p['text']} | **{p['verdict']}** | {p['detail']} |")
    if not h["predictions"]:
        lines.append("| — | none registered | — | — |")
    predictions_body = "\n".join(lines) + "\n"

    lines = ["| Ticket | Void file coverage | Threshold | Outcome |", "| --- | --- | --- | --- |"]
    for g in sorted(h["void"]):
        v = h["void"][g]
        lines.append(f"| {g} | {_fmt(v['coverage'])} | {_fmt(v['threshold'])} | "
                     f"{'reported apart, left out of the headline' if v['excluded'] else 'in the headline'} |")
    lines += ["", "Integrity breaches (left out of every aggregate): "
              + (", ".join(h["integrity_breaches"]) if h["integrity_breaches"] else "none") + "."]
    if "classifier_flags_by_arm" in h:
        flags = h["classifier_flags_by_arm"]
        lines += ["", "Lanes left out after a classifier error, by arm: "
                  + ", ".join(f"`{arm}` {flags[arm]}" for arm in record.ARMS) + "."]
    void_body = "\n".join(lines) + "\n"

    lines = ["| Arm | Correct | Partial | Wrong | Stopped lanes (graded) |", "| --- | --- | --- | --- | --- |"]
    for a in arms:
        j = h["arms"][a]["judge"]
        lines.append(f"| `{a}` | {j['correct']} | {j['partial']} | {j['wrong']} | {h['arms'][a]['stopped']} |")
    judge_body = "\n".join(lines) + "\n"

    return {"agent-outcome-headline": headline_body, "agent-outcome-per-ticket": per_ticket_body,
            "agent-outcome-predictions": predictions_body, "agent-outcome-void": void_body,
            "agent-outcome-judge": judge_body}


def check(doc_text, headline):
    return markers.check(doc_text, render_sections(headline))
