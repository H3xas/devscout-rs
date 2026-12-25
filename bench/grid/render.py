"""Generated sections of the results document, from the grid JSON only.

`sections(grid, reg)` returns {marker name: Markdown body}; `markers.replace` writes them and
`markers.check` compares them byte for byte, so no generated table can be hand-trimmed.

"Where peers win": one line per band naming the leading arm for each metric. Band figures are
the mean over the band's two tasks. An arm leads a band metric only when every task of the band
is graded for it; arms with a `not_attempted` or `not_run` task in the band are named as such
and never lead. Ties list every tied arm.
"""

from statistics import mean

BANDS = [("locate", ["L1", "L2"]), ("references", ["R1", "R2"]), ("impact", ["I1", "I2"]),
         ("e2e-retrieval", ["E1", "E2"])]
SCORE = {"correct": 2, "partial": 1, "wrong": 0}


def f3(x):
    return "—" if x is None else f"{x:.3f}"


def f1(x):
    return "—" if x is None else f"{x:.1f}"


def cell_map(grid):
    return {(c["task"], c["arm"]): c for c in grid["cells"]}


def grade_text(g):
    if g is None:
        return "—"
    if g.get("recall") is None:
        return g["grade"] + (" (carried)" if g.get("carried") else "")
    return f"{g['grade']} {f3(g['recall'])}/{f3(g['precision'])}"


def state_text(c):
    if c["state"] == "not_attempted":
        return "not attempted"
    if c["state"] == "not_run":
        return "not run"
    return ""


def environment(grid):
    env = grid["environment"]
    lines = ["```"]
    for k, v in env["block"]:
        lines.append(f"{k:<15} {v}")
    lines.append("```")
    lines.append("")
    lines.append("| Arm | Project | Version | State |")
    lines.append("| --- | --- | --- | --- |")
    for a in grid["arms"]:
        e = env["arms"][a]
        state = "run" if e["state"] == "run" else f"not run: {e['reason']}"
        lines.append(f"| `{a}` | {e.get('url', '—')} | {e.get('version', '—')} | {state} |")
    if "release" in grid:
        release = grid["release"]
        lines.extend(["",
                      f"devscout {release['version']} at {release['commit']}, on MassTransit {release['corpus']}.",
                      "CRG references report callers and inheritors. Ripwire impact reports the two-hop "
                      "reverse call graph from symbols in the seed file. The calls use the peer defaults.",
                      "Caps, ambiguous targets and explicit empty results are recorded per cell."])
    net = env.get("network") or {}
    if net:
        lines.append("")
        lines.append(f"Network: {net.get('unlock', '')}. Setup-only fetches, each before the measured invocations that needed it:")
        lines.append("")
        for f in net.get("fetched", []):
            lines.append(f"- {f['what']} ({f['utc']})")
        if net.get("not_fetched"):
            lines.append(f"- Not fetched: {net['not_fetched']}.")
    if env.get("deviations"):
        lines.append("")
        lines.append("Deviations:")
        lines.append("")
        for d in env["deviations"]:
            lines.append(f"- {d}")
    return "\n".join(lines) + "\n"


def setup_table(grid):
    release = "release" in grid
    heading = "Break-even (average across shared tasks)" if release else "Break-even"
    lines = [f"| Arm | Setup step | Wall time | On-disk bytes | {heading} |", "| --- | --- | --- | --- | --- |"]
    for row in grid["environment"]["setup"]:
        break_even = row.get("break_even", "not computed")
        if release and break_even == "never here (slower than rg per task)":
            break_even = "No break-even at the observed mean"
        lines.append(f"| `{row['arm']}` | {row['step']} | {row['time']} | {row.get('bytes', '—')} | "
                     f"{break_even} |")
    return "\n".join(lines) + "\n"


def every_cell(grid):
    lines = ["| Task | Arm | Text grade rec/prec | Oracle grade rec/prec | Files | Payload bytes (tokens) "
             "| Cold / warm ms | Calls | Reach |",
             "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"]
    cm = cell_map(grid)
    for tid in grid["task_order"]:
        for a in grid["arms"]:
            c = cm[(tid, a)]
            if c["state"] != "graded":
                why = c.get("quote") or c.get("reason")
                lines.append(f"| {tid} | `{a}` | {state_text(c)}: {why} | — | — | — | — | — | — |")
                continue
            o = c.get("oracle")
            extra = ""
            if o and o.get("hop1_recall") is not None:
                extra = f"; hop 1 {f3(o['hop1_recall'])}, hop 2 {f3(o.get('hop2_recall'))}"
            observed = grade_text(c["text"])
            if "release" in grid:
                notes = list(c.get("observations", []))
                if not c["files"]:
                    notes.append("We did not observe a matching answer in this run.")
                if notes:
                    observed += " (" + ", ".join(notes) + ")"
            lines.append(
                f"| {tid} | `{a}` | {observed} | {grade_text(o)}{extra} | {len(c['files'])} | "
                f"{c['payload_bytes']} ({c['tokens']}) | {f1(c['cold_ms'])} / {f1(c['warm_ms'])} | "
                f"{c['tool_calls']} | {'yes' if c['reach'] else 'no'} |")
    return "\n".join(lines) + "\n"


def totals_table(grid):
    from grid.gridfile import totals
    t, o = totals(grid, grid["arms"], "text"), totals(grid, grid["arms"], "oracle")
    lines = ["| Arm | Text: correct / partial / wrong | Oracle (references, impact): correct / partial / wrong "
             "| Not attempted | Not run |", "| --- | --- | --- | --- | --- |"]
    for a in grid["arms"]:
        lines.append(f"| `{a}` | {t[a]['correct']} / {t[a]['partial']} / {t[a]['wrong']} | "
                     f"{o[a]['correct']} / {o[a]['partial']} / {o[a]['wrong']} | {t[a]['not_attempted']} | "
                     f"{t[a]['not_run']} |")
    return "\n".join(lines) + "\n"


def band_values(grid, band_tasks, arm):
    cm = cell_map(grid)
    cells = [cm[(t, arm)] for t in band_tasks]
    states = {c["state"] for c in cells}
    if states != {"graded"}:
        return None, ("not_run" if "not_run" in states else "not_attempted")
    oracle = [c.get("oracle") for c in cells]
    prec = [c["text"].get("precision") for c in cells]
    return {
        "correctness by text grade": sum(SCORE[c["text"]["grade"]] for c in cells),
        "correctness by oracle grade": sum(SCORE[g["grade"]] for g in oracle) if all(oracle) else None,
        "precision": mean(prec) if all(p is not None for p in prec) else None,
        "payload bytes": mean(c["payload_bytes"] for c in cells),
        "warm wall time": mean(c["warm_ms"] for c in cells),
        "tool calls": mean(c["tool_calls"] for c in cells),
        "reach": sum(1 for c in cells if c["reach"]) / len(cells),
    }, None


HIGHER = {"correctness by text grade", "correctness by oracle grade", "precision", "reach"}
METRICS = ["correctness by text grade", "correctness by oracle grade", "precision", "payload bytes",
           "warm wall time", "tool calls", "reach"]


def leaders(values, metric):
    vals = {a: v[metric] for a, v in values.items() if v[metric] is not None}
    if not vals:
        return None
    best = max(vals.values()) if metric in HIGHER else min(vals.values())
    top = sorted(a for a, v in vals.items() if v == best)
    if len(top) == len(vals) and len(top) > 1:
        return "tie, every graded arm (" + ", ".join(top) + ")"
    return ", ".join(top) + (" (tie)" if len(top) > 1 else "")


def where_peers_win(grid):
    out = []
    for band, tasks in BANDS:
        values, excluded = {}, {"not_attempted": [], "not_run": []}
        for a in grid["arms"]:
            v, why = band_values(grid, tasks, a)
            if v is None:
                excluded[why].append(a)
            else:
                values[a] = v
        parts = []
        for m in METRICS:
            who = leaders(values, m) if values else None
            if who is not None:
                parts.append(f"{m} {who}")
        tail = []
        if excluded["not_attempted"]:
            tail.append("not attempted: " + ", ".join(excluded["not_attempted"]))
        if excluded["not_run"]:
            tail.append("not run: " + ", ".join(excluded["not_run"]))
        line = f"- **{band}** — " + ("; ".join(parts) if parts else "no arm graded")
        if tail:
            line += "; " + "; ".join(tail)
        out.append(line + ".")
    return "\n".join(out) + "\n"


def band_table(grid):
    lines = ["| Band | Arm | Mean warm ms | Mean payload bytes | Mean tool calls | Reach |",
             "| --- | --- | --- | --- | --- | --- |"]
    for band, tasks in BANDS:
        for a in grid["arms"]:
            v, why = band_values(grid, tasks, a)
            if v is None:
                lines.append(f"| {band} | `{a}` | {why.replace('_', ' ')} | — | — | — |")
            else:
                lines.append(f"| {band} | `{a}` | {v['warm wall time']:.1f} | {v['payload bytes']:.0f} | "
                             f"{v['tool calls']:.1f} | {v['reach']:.0%} |")
    return "\n".join(lines) + "\n"


def actual_label(c, which):
    if c["state"] != "graded":
        return c["state"]
    g = c.get(which)
    return g["grade"] if g else None


def predictions(grid, reg):
    cm = cell_map(grid)
    lines = ["| Cell | Predicted text / oracle | Actual text / oracle | Verdict |", "| --- | --- | --- | --- |"]
    hold = miss = 0
    for key in sorted(reg["predictions"]["cells"], key=lambda k: (grid["task_order"].index(k.split(".")[0]),
                                                                    grid["arms"].index(k.split(".")[1]))):
        p = reg["predictions"]["cells"][key]
        tid, arm = key.split(".")
        c = cm[(tid, arm)]
        act = (actual_label(c, "text"), actual_label(c, "oracle") if p.get("oracle") else None)
        pred = (p["text"], p.get("oracle"))
        ok = act == pred
        hold += ok
        miss += not ok
        fmt = lambda t: t[0] + (f" / {t[1]}" if t[1] else "")
        lines.append(f"| {key} | {fmt(pred)} | {fmt(act)} | **{'HOLD' if ok else 'MISS'}** |")
    lines.append("")
    lines.append(f"{hold} HOLD, {miss} MISS.")
    return "\n".join(lines) + "\n"


def sections(grid, reg):
    return {
        "grid-environment": environment(grid),
        "grid-setup": setup_table(grid),
        "grid-cells": every_cell(grid),
        "grid-totals": totals_table(grid),
        "grid-bands": band_table(grid),
        "grid-predictions": predictions(grid, reg),
        "where-peers-win": where_peers_win(grid),
    }


def registered(reg):
    """The registration as published before any measurement: invocations and predictions."""
    lines = ["| Cell | Invocation (registered) | Predicted text / oracle | Rationale |",
             "| --- | --- | --- | --- |"]
    preds = reg["predictions"]["cells"]
    for c in reg["cells"]:
        key = f"{c['task']}.{c['arm']}"
        p = preds.get(key, {})
        if c["state"] == "run":
            inv = "; ".join(describe_call(x) for x in c["calls"])
        else:
            inv = f"{c['state'].replace('_', ' ')}: {c.get('quote') or c.get('reason')}"
        pred = p.get("text", "—") + (f" / {p['oracle']}" if p.get("oracle") else "")
        lines.append(f"| {key} | {inv} | {pred} | {c.get('rationale', '')} |")
    return "\n".join(lines) + "\n"


def describe_call(x):
    k = x["kind"]
    if k == "argv":
        return "`" + " ".join(x["argv"]).replace("|", "\\|") + "`"
    if k == "mcp":
        import json
        return f"`{x['tool']}` `{json.dumps(x['arguments'], sort_keys=True)}`".replace("|", "\\|")
    if k == "repomap":
        size = f"{x['map_tokens']} map tokens" if x.get("map_tokens") else "aider's default map size for that model"
        return (f"`get_repo_map` chat {x.get('chat_files', [])}, idents {x.get('mentioned_idents', [])}, "
                f"token counter of model `{x['model']}`, {size}")
    return f"{k} `{x.get('seed') or x.get('symbol')}`"
