"""Lane records (schema lane-record/1): one committed JSON file per lane.

A record holds numbers, tool names, file lists, hunk ranges and digests only; full streams
and diffs stay in the bench root. A record exists only in a final state, and it is written to
a temporary file and renamed into place, so a crash leaves either the previous record or none,
never a partial one that a resumed batch would mistake for a finished lane.
"""

import json
import os
import tempfile
from pathlib import Path

SCHEMA = "lane-record/1"
FINAL_STATES = ("completed", "stopped", "unfinished")
ARMS = ("index", "none", "void")

REQUIRED = ("schema", "lane", "ticket", "arm", "run", "base", "state", "stop_reason", "attempts",
            "started_at", "ended_at", "init", "turns", "usage", "context_total", "output_total",
            "tool_uses", "index_build_ms", "touched_files", "hunks", "diff_sha256", "stream_sha256",
            "integrity")


def build(*, lane, ticket, arm, run, base, state, stop_reason, attempts, init, summary,
          index_build_ms, touched_files, hunks, diff_sha256, stream_sha256, outside_paths,
          void_answer=None):
    last = attempts[-1] if attempts else {}
    r = {
        "schema": SCHEMA, "lane": lane, "ticket": ticket, "arm": arm, "run": run, "base": base,
        "state": state, "stop_reason": stop_reason, "attempts": [dict(a) for a in attempts],
        "started_at": last.get("started_at"), "ended_at": last.get("ended_at"),
        "init": init, "turns": len(summary.get("turns", [])),
        "usage": [{k: t[k] for k in ("input", "cache_read", "cache_creation", "context", "output")}
                  for t in summary.get("turns", [])],
        "context_total": summary.get("context_total", 0), "output_total": summary.get("output_total", 0),
        "tool_uses": dict(sorted((summary.get("tool_uses") or {}).items())),
        "index_build_ms": index_build_ms,
        "touched_files": sorted(touched_files),
        "hunks": {f: [list(h) for h in hs] for f, hs in sorted(hunks.items())},
        "diff_sha256": diff_sha256, "stream_sha256": stream_sha256,
        "integrity": {"outside_paths": outside_paths},
    }
    if arm == "void" or void_answer is not None:
        r["void_answer"] = list(void_answer or [])
    return r


def _abs_strings(obj, where="record"):
    if isinstance(obj, str):
        if obj.startswith("/") or obj.startswith("~") or (len(obj) > 2 and obj[1:3] == ":\\"):
            yield where
    elif isinstance(obj, dict):
        for k, v in obj.items():
            yield from _abs_strings(k, where)
            yield from _abs_strings(v, f"{where}.{k}")
    elif isinstance(obj, list):
        for i, v in enumerate(obj):
            yield from _abs_strings(v, f"{where}[{i}]")


def validate(r):
    problems = [f"missing field {k}" for k in REQUIRED if k not in r]
    if problems:
        return problems
    if r["schema"] != SCHEMA:
        problems.append(f"schema {r['schema']!r}")
    if r["state"] not in FINAL_STATES:
        problems.append(f"state {r['state']!r} is not final")
    if r["arm"] not in ARMS:
        problems.append(f"arm {r['arm']!r}")
    if r["arm"] == "void" and not isinstance(r.get("void_answer"), list):
        problems.append("void lane without void_answer")
    if not r["attempts"]:
        problems.append("no attempts")
    if r["turns"] != len(r["usage"]):
        problems.append("turns differs from usage rows")
    integrity = r["integrity"]
    if (not isinstance(integrity, dict) or type(integrity.get("outside_paths")) is not int
            or integrity["outside_paths"] < 0
            or type(integrity.get("classifier_error", False)) is not bool
            or (integrity.get("classifier_error") and integrity["outside_paths"] != 1)):
        problems.append("invalid integrity result")
    for where in _abs_strings(r):
        problems.append(f"absolute path at {where}")
    return problems


def dumps(r):
    return json.dumps(r, indent=1, sort_keys=True, ensure_ascii=False) + "\n"


def write(directory, r):
    problems = validate(r)
    if problems:
        raise ValueError(f"lane record {r.get('lane')}: " + "; ".join(problems))
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=True)
    final = directory / f"{r['lane']}.json"
    fd, tmp = tempfile.mkstemp(prefix=f".{r['lane']}.", suffix=".tmp", dir=directory)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(dumps(r))
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, final)
    except BaseException:
        try:
            os.unlink(tmp)
        except FileNotFoundError:
            pass
        raise
    return final


def load_round(directory):
    """-> {lane: record} for every record file; a file that does not parse or validate is an error."""
    directory = Path(directory)
    out = {}
    if not directory.is_dir():
        return out
    for p in sorted(directory.glob("*.json")):
        if p.name.startswith("."):
            continue
        try:
            r = json.loads(p.read_text(encoding="utf-8"))
        except ValueError as e:
            raise ValueError(f"{p.name}: unreadable lane record: {e}") from None
        problems = validate(r)
        if problems:
            raise ValueError(f"{p.name}: " + "; ".join(problems))
        if f"{r['lane']}.json" != p.name:
            raise ValueError(f"{p.name}: names lane {r['lane']}")
        out[r["lane"]] = r
    return out


def classify(r):
    return "missing" if r is None else r["state"]


def classifier_flags(records):
    counts = dict.fromkeys(ARMS, 0)
    for row in records:
        counts[row["arm"]] += bool(row["integrity"].get("classifier_error"))
    return counts
