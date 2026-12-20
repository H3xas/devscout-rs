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
import re

import peer_release
from grid import grade, parse, peer_calls, tasks

SCHEMA = "peer-grid/1"
RELEASE_REGISTRATION = "grid-registration/2"
STATES = ("graded", "not_attempted", "not_run")
GRADED_FIELDS = ("text", "files", "rows", "reach", "payload_bytes", "tokens", "cold_ms", "warm_ms",
                 "warm_samples_ms", "tool_calls", "stream_sha256", "captured_at")
ORACLE_KINDS = ("references", "impact")


class GridError(ValueError):
    pass


def validate_registration(reg, previous):
    if not isinstance(reg, dict) or reg.get("schema") not in (None, "grid-registration/1", RELEASE_REGISTRATION):
        raise GridError("unknown grid registration format")
    if reg.get("schema") != RELEASE_REGISTRATION:
        legacy_arms = set(reg.get("arms", ())) | set(reg.get("arm_order", ()))
        if legacy_arms & peer_calls.CALLS.keys():
            raise GridError("the added peers require the release registration")
        return
    peer_release.validate_tree(reg.get("tree"))
    old_arms = previous["arm_order"]
    order = old_arms + list(peer_calls.CALLS)
    if reg.get("arm_order") != order or set(reg.get("arms", ())) != set(order):
        raise GridError("release registration must contain the nine arms in order")
    if reg.get("corpus") != previous["corpus"] or reg.get("extra_cells") != previous["extra_cells"]:
        raise GridError("the corpus pin or the plain reference control differs")
    if reg.get("carried_grades"):
        raise GridError("a release run must score its own returned answers")
    for arm in old_arms:
        expected = dict(previous["arms"][arm])
        if arm == "devscout":
            expected["version"] = peer_release.RELEASE_VERSION
        if reg["arms"][arm] != expected:
            raise GridError(f"{arm}: historical arm metadata differs")
    for arm, expected in peer_calls.ARM_METADATA.items():
        if reg["arms"][arm] != expected:
            raise GridError(f"{arm}: release peer identity or setup differs")
    old_cells = {(c["task"], c["arm"]): c for c in previous["cells"]}
    expected_keys = {(task, arm) for task in tasks.ORDER for arm in order}
    seen = set()
    for c in reg.get("cells", []):
        key = c.get("task"), c.get("arm")
        if key in seen or key not in expected_keys:
            raise GridError(f"duplicate or unexpected registered cell {key}")
        seen.add(key)
        if "grade_as" in c:
            raise GridError("only the separate reference control may select another grader")
        task, arm = key
        old = old_cells.get(key)
        if old is not None:
            if any(c.get(field) != old.get(field) for field in ("state", "calls", "quote", "reason")):
                raise GridError(f"{key}: historical state or invocation differs")
        elif c.get("state") != "run" or c.get("calls") != peer_calls.CALLS[arm][task]:
            raise GridError(f"{key}: peer invocation differs")
        if c.get("state") in ("not_run", "not_attempted") and not c.get("reason"):
            raise GridError(f"{key}: unavailable cell without a reason")
    if seen != expected_keys:
        raise GridError("release registration does not cover all 72 cells")
    predicted = reg.get("predictions", {}).get("cells", {})
    if set(predicted) != {f"{t}.{a}" for t, a in expected_keys}:
        raise GridError("release registration needs a prediction for every cell")
    for c in reg["cells"]:
        key = f"{c['task']}.{c['arm']}"
        prediction = predicted[key]
        options = ("correct", "partial", "wrong") if c["state"] == "run" else (c["state"],)
        dual = tasks.TASKS[c["task"]]["kind"] in ORACLE_KINDS
        expected_oracle = options if dual else (None,)
        if (not isinstance(prediction, dict) or prediction.get("text") not in options
                or prediction.get("oracle") not in expected_oracle):
            raise GridError(f"{key}: incomplete or invalid prediction")
    if not isinstance(reg.get("skeleton"), str) or not re.fullmatch(r"[a-zA-Z0-9._-]+\.md", reg["skeleton"]):
        raise GridError("release registration needs a report skeleton beside it")
    if not all(peer_release.is_hex(reg.get(key), 64) for key in ("oracle_sha256", "skeleton_sha256")):
        raise GridError("release registration needs the oracle and skeleton digests")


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


def parse_cell(arm, kind, stdout_text, answer, *, root=None, calls=(), log=()):
    if arm == "crg":
        return parse.crg(kind, answer, root, calls)
    if arm == "ripwire":
        return parse.ripwire(kind, stdout_text, root, calls, log)
    if arm in parse.CLI:
        return parse.CLI[arm](kind, stdout_text)
    if arm in parse.MCP:
        return parse.MCP[arm](kind, answer or [])
    if arm == "repomap":
        return parse.repomap(kind, stdout_text)
    raise GridError(f"no parser for arm {arm!r}")


def build_cell(reg_cell, task, measured, stdout_text, answer, truth_text, oracle_sets, carried, *, root=None, log=()):
    tid, arm = reg_cell["task"], reg_cell["arm"]
    base = {"task": tid, "arm": arm, "kind": task["kind"], "calls": reg_cell.get("calls", [])}
    if reg_cell["state"] != "run":
        return dict(base, state=reg_cell["state"], reason=reg_cell.get("reason", ""),
                    quote=reg_cell.get("quote"))
    if measured is None or "error" in measured:
        why = measured.get("error") if measured else "no measurement recorded"
        return dict(base, state="not_run", reason=f"run failed: {why}")
    try:
        parsed = parse_cell(arm, task["kind"], stdout_text, answer, root=root, calls=base["calls"], log=log)
    except parse.PeerAnswerError as error:
        return dict(base, state="not_run", reason=str(error))
    if isinstance(parsed, parse.PeerAnswer):
        fs, rows, reach = parsed.grades()
        base.update(locations=parsed.locations, observations=sorted(parsed.observations))
    else:
        fs, rows, reach = parsed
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
    if set(seen) - want:
        raise GridError("grid contains unregistered cells")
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
