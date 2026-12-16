"""python3 -m grid <command> — the scripted peer grid.

  oracle     --refs FILE --round R [--pin SHA --source-tree SHA]  build bench/results/R/oracle.json
  plan       --round R                           print every registered invocation (dry run)
  setup      --round R --arm A --config F        fresh clone + the arm's setup cost
  run        --round R --arm A --config F        measure the arm's cells (cold 1 + warm 5)
  continuity --round R --config F                text grader over devscout / rg / ast-grep streams
                                                 must reproduce the registered earlier cells
  grade      --round R --config F                assemble bench/results/R/grid.json
  render     --round R --doc FILE                write the generated sections of the results doc
  check      --round R --doc FILE                regenerate those sections and compare bytes

`setup` and `run` refuse to start unless bench/results/R/registration.json is committed and
unmodified. The bench config (a JSON file in the bench root, never committed) names the local
history source, binaries and server command lines.
"""

import argparse
import calendar
import json
import os
import subprocess
import sys
import time
from pathlib import Path

import benchmark_publication as publication
import gitutil
import markers
import peer_release
from grid import capture, gridfile, oracle, render, tasks

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent


def round_dir(r):
    if Path(r).name != r or r in ("", ".", ".."):
        raise gridfile.GridError("invalid round directory")
    return REPO / "bench" / "results" / r


def rel(p):
    return str(Path(p).resolve().relative_to(REPO))


def load_json(p):
    return json.loads(Path(p).read_text(encoding="utf-8"))


def dump_json(p, obj):
    Path(p).parent.mkdir(parents=True, exist_ok=True)
    Path(p).write_text(json.dumps(obj, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def cmd_oracle(a):
    out = oracle.build(a.refs, tasks.oracle_tasks(), a.pin, a.source_tree)
    dump_json(round_dir(a.round) / "oracle.json", out)
    for tid, s in out["sets"].items():
        sizes = {k: len(v) for k, v in s.items() if isinstance(v, list)}
        print(tid, sizes)
    print("input sha256", out["input"]["sha256"], out["input"]["records"], "records")


def registration(a):
    reg_rel = rel(round_dir(a.round) / "registration.json")
    reg = load_json(REPO / reg_rel)
    previous = load_json(round_dir("2026-09-28-0.8.0") / "registration.json") if (
        reg.get("schema") == gridfile.RELEASE_REGISTRATION) else None
    gridfile.validate_registration(reg, previous)
    if reg.get("round", a.round) != a.round:
        raise gridfile.GridError("registration round differs from its directory")
    return reg_rel, reg


def cmd_plan(a):
    _, reg = registration(a)
    print(render.registered(reg), end="")


def bench(a):
    reg_rel, _ = registration(a)
    return capture.Bench(REPO, reg_rel, a.bench_root, capture.load_config(a.config), getattr(a, "admission", None))


def cmd_setup(a):
    row = bench(a).setup(a.arm)
    print(json.dumps({k: v for k, v in row.items() if k != "ready_log"}, indent=1))


def cmd_run(a):
    b = bench(a)
    cells = b.registered_cells(a.arm)
    print(f"{a.arm}: {len(cells)} cells, host load {capture.host_load()}")
    b.run_arm(a.arm, cells)
    print(f"host load after {capture.host_load()}")


def text_truth_sets(b):
    """Text truth from the rg arm's clone, by the registered recipe."""
    rg = b.cfg["bins"]["rg"]
    out = {}
    arm_dir = b.arm_dir("rg")
    if b.release:
        setups = b.attempts("setup", "rg")
        if not setups:
            raise gridfile.GridError("release text truth requires the completed rg setup")
        arm_dir = setups[-1] / "arms" / "rg"
    for tid, recipe in tasks.TEXT_TRUTH.items():
        p = subprocess.run([rg, "-l", "-w", "-g", "*.cs", recipe["word"], "bench/corpora/csharp"],
                           cwd=arm_dir, capture_output=True, text=True, env=b.env("rg"))
        files = {line[len("bench/corpora/csharp/"):] for line in p.stdout.splitlines() if line}
        out[tid] = sorted(files - set(recipe["minus"]))
        if not out[tid]:
            raise SystemExit(f"text truth {tid} is empty")
    return out


def stored(b, tid, arm):
    out = capture.stream_path(b.out, tid, arm, "stdout")
    if not out.exists():
        return None, None
    text = out.read_bytes().decode("utf-8", "replace")
    cj = capture.stream_path(b.out, tid, arm, "calls.json")
    calls = load_json(cj) if cj.exists() else {}
    return text, [tuple(x) for x in calls.get("answer") or []]


def release_rows(b):
    rows = {}
    for arm in b.reg["arm_order"]:
        attempts = b.attempts("run", arm)
        if not attempts:
            continue
        attempt = attempts[-1]
        complete = load_json(attempt / "complete.json")
        setups = {p.name: p for p in b.attempts("setup", arm)}
        setup = setups.get(complete.get("setup_attempt"))
        if setup is None:
            raise gridfile.GridError("capture cites an unavailable setup attempt")
        root = setup / "arms" / arm / capture.arms.C
        want = {c["task"] for c in b.registered_cells(arm)}
        seen = set()
        for row in load_json(attempt / f"run.{arm}.json"):
            task = row.get("task")
            if row.get("arm") != arm or task not in want or task in seen:
                raise gridfile.GridError("capture contains an unexpected or duplicate row")
            seen.add(task)
            rows[(task, arm)] = (row, attempt, root)
        if seen != want:
            raise gridfile.GridError("completed capture has missing rows")
    return rows


def measured_rows(b):
    rows = {}
    for f in b.out.glob("run.*.json"):
        for r in load_json(f):
            rows[(r["task"], r["arm"])] = r
    return rows


def cmd_continuity(a):
    b = bench(a)
    expect = b.reg["continuity"]["expect"]
    truth = text_truth_sets(b)
    rows = measured_rows(b)
    bad = 0
    for key, exp in sorted(expect.items()):
        tid, arm = key.split(".")
        task = dict(tasks.TASKS[b.reg["continuity"].get("grade_as", {}).get(key, tid)])
        text, answer = stored(b, tid, arm)
        if text is None:
            print(f"{key}: no stored stream")
            bad += 1
            continue
        fs, n, reach = gridfile.parse_cell(arm, task["kind"], text, answer)
        carried = b.reg["continuity"].get("carried", {}).get(key)
        sha = rows.get((tid, arm), {}).get("stream_sha256")
        g = text_grade(task, fs, n, set(truth.get(task.get("truth"), [])), carried, sha)
        got = {"grade": g["grade"], "recall": g["recall"], "precision": g["precision"], "files": len(fs),
               "reach": reach}
        diff = {k: (exp[k], got[k]) for k in exp if k in got and not same(exp[k], got[k])}
        sha_note = ""
        if key in b.reg["continuity"].get("stream_sha256", {}):
            sha_note = " bytes identical" if sha == b.reg["continuity"]["stream_sha256"][key] else " bytes differ"
        print(f"{key}: {'OK' if not diff else 'DIFFERS ' + json.dumps(diff)}{sha_note}")
        bad += bool(diff)
    print("continuity", "holds" if not bad else f"fails on {bad} cell(s)")
    return 1 if bad else 0


def text_grade(task, fs, n, truth, carried, sha):
    if task["kind"] in ("locate", "e2e-retrieval"):
        g = gridfile.grade.locate(fs, task["primary"], task.get("credited", []))
        return dict(g, grade=carried[sha]) if carried and sha in carried else g
    if task["kind"] == "references":
        return gridfile.grade.references(fs, truth, task.get("declaring", []), task.get("admissible", []))
    return gridfile.grade.impact(fs, n, truth)


def epoch(utc):
    return calendar.timegm(time.strptime(utc, "%Y-%m-%dT%H:%M:%SZ"))


def same(x, y):
    if isinstance(x, float) or isinstance(y, float):
        return x is not None and y is not None and abs(x - y) < 0.0005
    return x == y


def cmd_grade(a):
    b = bench(a)
    reg_rel, reg = registration(a)
    oracle_path = round_dir(a.round) / "oracle.json"
    if b.release:
        peer_release.committed_registration(REPO, oracle_path, reg["oracle_sha256"])
    orc = load_json(oracle_path)
    truth = text_truth_sets(b)
    rows = release_rows(b) if b.release else measured_rows(b)
    carried = reg.get("carried_grades", {})
    cells = []
    for rc in reg["cells"] + reg.get("extra_cells", []):
        as_ = rc.get("grade_as", rc["task"])
        t = dict(tasks.TASKS[as_], oracle=as_)
        key = rc["task"], rc["arm"]
        m, root, call_log = rows.get(key), None, ()
        if b.release:
            text, answer = None, None
            if m:
                m, attempt, root = m
                if "error" not in m:
                    stream = capture.stream_path(attempt, *key, "stdout").read_bytes()
                    if capture.sha256(stream) != m["stream_sha256"]:
                        raise gridfile.GridError("stored answer stream differs from capture receipt")
                    text = stream.decode("utf-8", "replace")
                    calls_path = capture.stream_path(attempt, *key, "calls.json")
                    stderr_path = capture.stream_path(attempt, *key, "stderr")
                    if (peer_release.digest(calls_path) != m.get("calls_sha256")
                            or peer_release.digest(stderr_path) != m.get("stderr_sha256")):
                        raise gridfile.GridError("stored call log or diagnostic differs from capture receipt")
                    saved = load_json(calls_path)
                    answer, call_log = saved["answer"], saved["log"]
                    if key[1] == "crg":
                        replay = capture.arms.SEP.join(content.encode() for _, content in answer)
                        if stream != replay:
                            raise gridfile.GridError("stored CRG answer differs from its stream")
        else:
            text, answer = stored(b, *key)
        c = gridfile.build_cell(rc, t, m, text, answer, set(truth.get(t.get("truth"), [])),
                                orc["sets"], carried.get(f"{key[0]}.{key[1]}"), root=root, log=call_log)
        if rc in reg.get("extra_cells", []):
            c["extra"] = rc.get("label", True)
        cells.append(c)
    reg_info = (peer_release.committed_registration(REPO, REPO / reg_rel, b.registration_sha256)
                if b.release else gitutil.committed_clean(REPO, reg_rel))
    extra = notes(a)
    for c in cells:
        can_override = c["state"] == "not_run" if b.release else c["state"] != "not_attempted"
        if c["arm"] in extra.get("not_run", {}) and can_override:
            c.update(state="not_run", reason=extra["not_run"][c["arm"]])
            for k in gridfile.GRADED_FIELDS + ("oracle", "stable_output"):
                c.pop(k, None)
    setup = []
    sources = sorted(b.out.glob("setup.*.json"))
    if b.release:
        sources = [attempts[-1] / f"setup.{arm}.json" for arm in reg["arm_order"]
                   if (attempts := b.attempts("setup", arm))]
    for f in sources:
        setup.append({k: v for k, v in load_json(f).items() if k not in ("ready_log", "server")})
    grid = {"schema": gridfile.SCHEMA, "round": reg["round"], "arms": reg["arm_order"], "task_order": tasks.ORDER,
            "registration": {"path": reg_rel, "commit": reg_info["commit"],
                             "sha256": capture.sha256((REPO / reg_rel).read_bytes())},
            "oracle": {"path": rel(round_dir(a.round) / "oracle.json"), "input_sha256": orc["input"]["sha256"]},
            "text_truth": truth, "cells": [c for c in cells if "extra" not in c],
            "extra_cells": [c for c in cells if "extra" in c],
            "environment": environment(b, reg, setup, [c for c in cells if "extra" not in c], extra),
            "graded_at": capture.utc_now()}
    if b.release:
        grid["release"] = {"commit": reg["tree"]["commit"], "version": peer_release.RELEASE_VERSION,
                           "corpus": reg["corpus"]["sha"]}
    early = [c for c in grid["cells"] + grid["extra_cells"] if c.get("captured_at") and
             epoch(c["captured_at"]) <= reg_info["epoch"]]
    if early:
        raise SystemExit(f"cells captured before the registration commit: {[(c['task'], c['arm']) for c in early]}")
    main_cells = {"cells": grid["cells"], "schema": grid["schema"], "environment": grid["environment"]}
    gridfile.validate(main_cells, reg["arm_order"], tasks.ORDER)
    dump_json(round_dir(a.round) / "grid.json", grid)
    for arm, t in gridfile.totals(grid, reg["arm_order"]).items():
        print(arm, t)


def notes(a):
    """Setup facts recorded after registration (what was fetched, what could not run, deviations).
    They never change a registered invocation or prediction."""
    p = round_dir(a.round) / "setup-notes.json"
    return load_json(p) if p.exists() else {}


def setup_rows(setup, cells, arm_order):
    """One row per arm: its setup step, wall time, on-disk bytes and break-even against rg."""
    warm = {}
    for c in cells:
        if c["state"] == "graded":
            warm.setdefault(c["arm"], {})[c["task"]] = c["warm_ms"]
    rows = []
    by_arm = {r["arm"]: r for r in setup}
    for arm in arm_order:
        r = by_arm.get(arm)
        if r is None:
            continue
        if "build_s" in r:
            step, ms = "index build, median of 5 cold rebuilds", r["median_s"] * 1000
        elif "ready_ms" in r:
            step, ms = "server start and readiness calls", r["start_ms"] + r["ready_ms"]
        elif "map_ms" in r:
            step, ms = "first map (isolated cache)", r["map_ms"]
        elif "first_map_ms" in r:
            step, ms = "first map (tag cache build)", r["first_map_ms"]
        else:
            step, ms = "none", 0.0
        shared = [t for t in warm.get(arm, {}) if t in warm.get("rg", {})]
        if arm == "rg" or not shared or ms == 0:
            be = "n/a"
        else:
            saving = sum(warm["rg"][t] - warm[arm][t] for t in shared) / len(shared)
            be = "never here (slower than rg per task)" if saving <= 0 else f"{ms / saving:.0f} tasks"
        rows.append({"arm": arm, "step": step, "time": f"{ms / 1000:.3f} s" if ms else "—",
                     "bytes": f"{r['on_disk_bytes']:,}" if r.get("on_disk_bytes") else "—", "break_even": be})
    return rows


def environment(b, reg, setup, cells, extra):
    env = reg["environment"]
    arms_env = {}
    for arm in reg["arm_order"]:
        meta = reg["arms"][arm]
        states = {c["state"] for c in cells if c["arm"] == arm}
        entry = {"url": meta["url"], "version": meta["version"]}
        if arm in extra.get("not_run", {}) and (not b.release or "graded" not in states):
            entry.update(state="not_run", reason=extra["not_run"][arm])
        elif "graded" in states:
            entry.update(state="run")
        else:
            reasons = sorted({c.get("reason", "") for c in cells if c["arm"] == arm and c["state"] == "not_run"})
            entry.update(state="not_run", reason="; ".join(r for r in reasons if r) or "no cell ran")
        arms_env[arm] = entry
    block = [list(x) for x in env["block"]]
    for k, v in extra.get("block", {}).items():
        for row in block:
            if row[0] == k:
                row[1] = v
    network = dict(env["network"])
    network["fetched"] = list(network.get("fetched", [])) + list(extra.get("network_fetched", []))
    return {"block": block, "arms": arms_env, "network": network,
            "setup": setup_rows(setup, cells, reg["arm_order"]), "deviations": extra.get("deviations", [])}


def sections_for(a, reg_rel, reg):
    out = {"grid-registered": render.registered(reg)}
    gp = round_dir(a.round) / "grid.json"
    if gp.exists():
        grid = load_json(gp)
        if reg.get("schema") == gridfile.RELEASE_REGISTRATION:
            gridfile.validate(grid, reg["arm_order"], tasks.ORDER)
            if grid["registration"]["sha256"] != peer_release.digest(REPO / reg_rel):
                raise gridfile.GridError("rendered grid does not match the registration")
        out.update(render.sections(grid, reg))
    return out


def cmd_render(a):
    doc = Path(a.doc)
    reg_rel, reg = registration(a)
    text = publication.read_text(doc)
    present = markers.sections(text)
    bodies = {k: v for k, v in sections_for(a, reg_rel, reg).items() if k in present}
    rendered = publication.prepare_marked(doc, text, bodies, reg.get("registered", a.round[:10]))
    publication.write_text(doc, rendered)
    print("rendered", ", ".join(sorted(bodies)))


def cmd_check(a):
    doc = Path(a.doc)
    text = publication.read_text(doc)
    publication.validate(doc, text, reproducible=True)
    reg_rel, reg = registration(a)
    bodies = sections_for(a, reg_rel, reg)
    if not a.all_sections:
        present = markers.sections(text)
        bodies = {k: v for k, v in bodies.items() if k in present or k in ("grid-registered",)}
    problems = markers.check(text, bodies)
    for p in problems:
        print(p)
    print("check:", "ok" if not problems else f"{len(problems)} problem(s)")
    return 1 if problems else 0


def main(argv=None, *, admission=None):
    ap = argparse.ArgumentParser(prog="python3 -m grid")
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("oracle", "plan", "setup", "run", "continuity", "grade", "render", "check"):
        p = sub.add_parser(name)
        p.add_argument("--round", required=True)
        if name in ("setup", "run", "continuity", "grade"):
            p.add_argument("--config", default=os.environ.get("DEVSCOUT_BENCH_CONFIG"))
            p.add_argument("--bench-root", default=os.environ.get("DEVSCOUT_BENCH_ROOT"))
        if name in ("setup", "run"):
            p.add_argument("--arm", required=True)
        if name == "oracle":
            p.add_argument("--refs", required=True)
            p.add_argument("--pin", required=True)
            p.add_argument("--source-tree", required=True)
        if name in ("render", "check"):
            p.add_argument("--doc", required=True)
        if name == "check":
            p.add_argument("--all-sections", action="store_true",
                           help="require every section the grid can generate, not only the marked ones")
    a = ap.parse_args(argv)
    if getattr(a, "config", "unset") is None or getattr(a, "bench_root", "unset") is None:
        ap.error("--config and --bench-root (or DEVSCOUT_BENCH_CONFIG / DEVSCOUT_BENCH_ROOT) are required")
    a.admission = admission
    fn = globals()["cmd_" + a.cmd]
    try:
        return fn(a) or 0
    except publication.PublicationError as error:
        print(error, file=sys.stderr)
        return 1
    except (capture.CaptureError, gridfile.GridError, peer_release.ReleaseError, gitutil.NotCommitted,
            OSError, json.JSONDecodeError) as error:
        print(f"refused: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
