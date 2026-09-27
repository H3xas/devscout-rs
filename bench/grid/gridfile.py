"""The committed grid JSON (`"schema": "peer-grid/1"`): assembly from stored streams and
validation.

Cell states:
- `graded`: the arm ran the task; text grade (and, for references and impact, oracle grade),
  raw recall and precision, payload, times, calls and reach are all present.
- `not_attempted`: the arm's own documentation says it cannot express the task; the quote is
  stored. Excluded from the arm's denominators and counted in its own column.
- `not_run`: the arm could not be run (install, network, workspace load, service); the reason
  is stored. Excluded from denominators and counted in its own column.
"""

import math

from grid import grade, parse

SCHEMA = "peer-grid/1"
STATES = ("graded", "not_attempted", "not_run")
GRADED_FIELDS = ("text", "files", "rows", "reach", "payload_bytes", "tokens", "cold_ms", "warm_ms",
                 "warm_samples_ms", "tool_calls", "stream_sha256", "captured_at")
ORACLE_KINDS = ("references", "impact")


class GridError(ValueError):
    pass


def text_truth(task, tfiles):
    """Text truth for one task from the registration's text sets."""
    return set(tfiles.get(task["truth"], [])) if task.get("truth") else set()


def grade_cell(task, fs, rows, truth_text, oracle_sets, tid, carried=None, stream_sha=None):
    kind = task["kind"]
    if kind in ("locate", "e2e-retrieval"):
        text = grade.locate(fs, task["primary"], task.get("credited", []))
        if carried and stream_sha in carried:
            text = dict(text, grade=carried[stream_sha], carried=True)
        return text, None
    if kind == "references":
        text = grade.references(fs, truth_text, task.get("declaring", []), task.get("admissible", []))
        o = oracle_sets[task.get("oracle", tid)]
        orc = grade.references(fs, o["core"], o["declaring"], truth_text)
        return text, orc
    if kind == "impact":
        text = grade.impact(fs, rows, truth_text)
        o = oracle_sets[task.get("oracle", tid)]
        orc = grade.impact(fs, rows, o["graded"], truth_text)
        orc["hop1_recall"] = grade.hop_recall(fs, o["hop1"])
        orc["hop2_recall"] = grade.hop_recall(fs, o["hop2"])
        return text, orc
    raise GridError(f"unknown task kind {kind!r}")


def parse_cell(arm, kind, stdout_text, answer):
    if arm in parse.CLI:
        return parse.CLI[arm](kind, stdout_text)
    if arm in parse.MCP:
        return parse.MCP[arm](kind, answer or [])
    if arm == "repomap":
        return parse.repomap(kind, stdout_text)
    raise GridError(f"no parser for arm {arm!r}")


def build_cell(reg_cell, task, measured, stdout_text, answer, truth_text, oracle_sets, carried):
    tid, arm = reg_cell["task"], reg_cell["arm"]
    base = {"task": tid, "arm": arm, "kind": task["kind"], "calls": reg_cell.get("calls", [])}
    if reg_cell["state"] != "run":
        return dict(base, state=reg_cell["state"], reason=reg_cell.get("reason", ""),
                    quote=reg_cell.get("quote"))
    if measured is None or "error" in measured:
        why = measured.get("error") if measured else "no measurement recorded"
        return dict(base, state="not_run", reason=f"run failed: {why}")
    fs, rows, reach = parse_cell(arm, task["kind"], stdout_text, answer)
    text, orc = grade_cell(task, fs, rows, truth_text, oracle_sets, tid, carried, measured["stream_sha256"])
    return dict(base, state="graded", text=text, oracle=orc, files=sorted(fs), rows=rows, reach=reach,
                payload_bytes=measured["payload_bytes"], tokens=math.ceil(measured["payload_bytes"] / 4),
                cold_ms=measured["cold_ms"], warm_ms=measured["warm_ms"],
                warm_samples_ms=measured["warm_samples_ms"], tool_calls=measured["tool_calls"],
                stream_sha256=measured["stream_sha256"], captured_at=measured["captured_at"],
                stable_output=measured.get("stable_output"))


def validate(grid, arms, tasks):
    if grid.get("schema") != SCHEMA:
        raise GridError(f"schema is {grid.get('schema')!r}, expected {SCHEMA}")
    seen = {}
    for c in grid.get("cells", []):
        key = (c.get("task"), c.get("arm"))
        if key in seen:
            raise GridError(f"cell {key} appears twice")
        seen[key] = c
        st = c.get("state")
        if st not in STATES:
            raise GridError(f"cell {key}: state {st!r}")
        if st in ("not_attempted", "not_run") and not c.get("reason"):
            raise GridError(f"cell {key}: {st} without a reason")
        if st == "not_attempted" and not c.get("quote"):
            raise GridError(f"cell {key}: not_attempted without the tool's own words")
        if st == "graded":
            missing = [f for f in GRADED_FIELDS if f not in c]
            if missing:
                raise GridError(f"cell {key}: missing {', '.join(missing)}")
            if c.get("kind") in ORACLE_KINDS and not c.get("oracle"):
                raise GridError(f"cell {key}: references or impact cell without its oracle grade")
    want = {(t, a) for t in tasks for a in arms}
    absent = sorted(want - set(seen))
    if absent:
        raise GridError(f"missing cells: {absent}")
    for a, env in grid.get("environment", {}).get("arms", {}).items():
        if env.get("state") == "run" and not (env.get("url") and env.get("version")):
            raise GridError(f"arm {a}: run without a pinned URL and version")
        if env.get("state") == "not_run" and not env.get("reason"):
            raise GridError(f"arm {a}: not_run without a reason")
    return True


def totals(grid, arms, which="text"):
    out = {a: {"correct": 0, "partial": 0, "wrong": 0, "not_attempted": 0, "not_run": 0, "graded": 0}
           for a in arms}
    for c in grid["cells"]:
        t = out[c["arm"]]
        if c["state"] != "graded":
            t[c["state"]] += 1
            continue
        g = c.get(which)
        if g is None:
            continue
        t["graded"] += 1
        t[g["grade"]] += 1
    return out
