"""python3 -m lanes <command> — the agent-outcome lanes.

  admit-check --history DIR          recompute every admission verdict from the local history
  prompts [--round R]                render or verify the verbatim lane and void prompts
  seal [--round R] --date YYYY-MM-DD write the manifest (sha256 per file); seal --check verifies it
  plan --round R [--tree REF]        dry run: measured tree, 44 lanes, operator commands
  smoke --round R ...                the smoke gate alone (lane settings, before the seal)
  batch --round R ...                run the lanes (operator); re-running resumes
  judge-batch --round R ...          the blind judge, after every lane is final (operator)
  unblind --round R --bench-root D   validate the judge outputs and write judge.json
  headline --round R --doc FILE      write headline.json and the generated headline sections
  headline --round R --doc FILE --check   regenerate and compare, exit 1 on any difference

The batch, smoke and judge commands start model sessions; they are run by the operator with a
credential in the environment. The history source is a local clone that holds every ticket base.
"""

import argparse
import json
import os
import sys
from pathlib import Path

import markers
from lanes import admission, continuation, driver, headline, judge, prompts, record, runtime, seal, tickets, usage

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
SEAL_DIR = REPO / driver.SEAL_DIR
PREREG = "preregistration-0.8.0.json"
COMPROMISED_ROUND = "2026-12-16-0.8.0"


def load_json(p):
    return json.loads(Path(p).read_text(encoding="utf-8"))


def prereg(round_id=seal.ORIGINAL_ROUND):
    name = PREREG if round_id == seal.ORIGINAL_ROUND else "preregistration.json"
    source = REPO / seal.round_path(round_id) / name
    if not source.is_file():
        raise seal.SealError(f"round {round_id} has no preregistration")
    p = seal.enforcement(REPO) if round_id == seal.ENFORCED_ROUND else load_json(source)
    if not isinstance(p, dict) or (round_id != seal.ORIGINAL_ROUND and p.get("round") != round_id):
        raise seal.SealError("preregistration round id differs from its directory")
    return p


def refuse_incomplete(round_id):
    seal.round_path(round_id)
    path = REPO / "bench" / "results" / round_id / "agent-outcome-status.json"
    if path.is_file() and load_json(path).get("state") == "incomplete":
        raise driver.DriverError(f"round {round_id} was recorded as incomplete")


def truths(p):
    return {g: tickets.load_truth(SEAL_DIR / f"{g}-truth.json") for g in p["tickets"]}


def cmd_admit_check(a):
    data = load_json(SEAL_DIR / "admission.json")
    bad = 0
    for c in data["candidates"]:
        tree = admission.GitTree(a.history, c["parent"])
        sites = admission.change_sites(a.history, c["fix"])
        v = admission.admit(c["text"], sites["files"] + sites["test_files"], tree.production_files,
                            tree.files_containing)
        same = v == c["verdict"]
        bad += not same
        print(f"{c['fix'][:12]} issue #{c['issue']} slot {c.get('slot')}: admitted {v['admitted']} "
              f"best {v['best_term']} {v['best_recall']} sites {len(v['sites'])} "
              f"{'reproduced' if same else 'DIFFERS'}")
    return 1 if bad else 0


def cmd_prompts(a):
    p = prereg(a.round)
    if a.round != seal.ORIGINAL_ROUND:
        if problems := seal.check(SEAL_DIR):
            raise seal.SealError("shared seal check failed:\n" + "\n".join(problems))
        print("using the unchanged prompts in the shared seal")
        return
    for path in prompts.render(SEAL_DIR, p["tickets"]):
        print(path)


def cmd_seal(a):
    root = REPO / seal.round_path(a.round)
    shared = SEAL_DIR if a.round != seal.ORIGINAL_ROUND else None
    prereg(a.round)
    if a.check:
        problems = seal.check(root, shared_dir=shared)
        for pr in problems:
            print(pr)
        print("seal:", "ok" if not problems else f"{len(problems)} problem(s)")
        return 1 if problems else 0
    if not a.date:
        raise SystemExit("seal needs --date")
    m = seal.build(root, a.date, shared_dir=shared)
    seal.write_manifest(root, m)
    print(f"sealed {len(m['files'])} files")


def batch(a, **kw):
    refuse_incomplete(a.round)
    p = prereg(a.round)
    return driver.Batch(repo=REPO, round_id=a.round, bench_root=a.bench_root,
                        history=a.history, prereg=p,
                        truth=truths(p), devscout=getattr(a, "devscout", None), **kw)


def cmd_plan(a):
    p = prereg(a.round)
    ref = a.tree or p["tree"]["ref"]
    sha = driver.resolve_tree(REPO, ref)
    print(driver.plan_text(p, truths(p), a.round, ref, sha), end="")


def _refuse_compromised(a):
    if a.round == COMPROMISED_ROUND:
        raise driver.DriverError("the compromised round is retained for historical checks")


def cmd_smoke(a):
    _refuse_compromised(a)
    if a.round == seal.ENFORCED_ROUND and a.before_seal:
        raise driver.DriverError("the enforced round needs a committed seal before smoke")
    b = batch(a, seal_gate=(lambda: {"commit": None, "epoch": 0}) if a.before_seal else None)
    report = driver.run_smoke(b)
    print(json.dumps(report, indent=1))
    return 0 if report["passed"] else 1


def cmd_batch(a):
    _refuse_compromised(a)
    counts = driver.run_batch(batch(a))
    print(json.dumps(counts, indent=1))
    if counts.get("paused"):
        return 3
    return 1 if a.round == seal.ENFORCED_ROUND and (counts["missing"] or counts["unfinished"]) else 0


def packet_inputs(b):
    p = b.prereg
    recs = driver.complete_records(p, record.load_round(b.records_dir))
    diffs = {}
    for lane, r in recs.items():
        if r["arm"] == "void" or r["integrity"].get("classifier_error"):
            continue
        n = r["attempts"][-1]["n"]
        diffs[lane] = (b.lanes_root / lane / f"attempt-{n}" / "diff.patch").read_text(encoding="utf-8")
    tix = {g: {"text": tickets.ticket_text(SEAL_DIR / f"{g}-ticket.md"),
               "fix_diff": (SEAL_DIR / f"{g}-fix.diff").read_text(encoding="utf-8")} for g in p["tickets"]}
    jp = (SEAL_DIR / "prompts" / "judge.md").read_text(encoding="utf-8")
    return judge.build_packets(tix, diffs, jp, p["shuffle_seed"])


def cmd_judge_batch(a):
    _refuse_compromised(a)
    b = batch(a)

    def prepare():
        if continuation.state(b) is not None:
            _read_scoring_records(b)
        packets, keys = packet_inputs(b)
        kdir = b.judge_root
        paths = {g: kdir / f"{g}-key.json" for g in keys}
        if b.enforced:
            for g, path in paths.items():
                if (path.exists() or path.is_symlink()) and runtime.read(path) != keys[g]:
                    raise driver.DriverError("blind judge key differs from the sealed packet")
        kdir.mkdir(parents=True, exist_ok=True)
        for g, path in paths.items():
            if not b.enforced or not path.exists():
                runtime.write(path, keys[g])

        def validate(ticket, output):
            _, problems = judge.validate(output, sorted(keys[ticket]))
            return problems

        return lambda ticket: packets[ticket], validate

    out = driver.judge_batch(b, None, None, prepare=prepare)
    print(json.dumps({t: {"valid": v.get("valid"), "attempt": v.get("attempt")} for t, v in out.items()}, indent=1))
    return 1 if b.enforced and any(not item.get("valid") for item in out.values()) else 0


def _scoring_batch(round_id, bench_root):
    if bench_root is None:
        raise driver.DriverError("the enforced round needs --bench-root to verify retained evidence")
    p = prereg(round_id)
    root = seal.round_root(bench_root, round_id)
    authority = runtime.read(root / "authority.json")
    registered = driver.default_seal_gate(REPO, round_id)
    if (authority.get("round") != round_id or authority.get("seal") != registered["commit"]
            or authority.get("policy") != p["tool_policy"] or authority.get("runtime") != str(root.resolve())
            or driver.resolve_tree(REPO, p["tree"]["ref"]) != p["tree"]["commit"]):
        raise driver.DriverError("scoring runtime differs from its round or seal")
    b = driver.Batch(repo=REPO, round_id=round_id, bench_root=bench_root,
                     history=authority["history"], claude=authority["cli"], prereg=p, truth=truths(p), base_env={})
    b.binding, b.seal = authority, registered
    return b


def _validated_outputs(b, recs):
    root = b.judge_root
    outputs = runtime.read(root / "judge-outputs.json")
    _, keys = packet_inputs(b)
    if set(outputs) != set(keys):
        raise driver.DriverError("blind judging is incomplete")
    verdicts, attempts = {}, {}
    last = max(seal._epoch(r["ended_at"]) or 0 for r in recs.values())
    for ticket, key in keys.items():
        out = outputs[ticket]
        if not isinstance(out, dict) or type(out.get("attempt")) is not int or out["attempt"] < 1:
            raise driver.DriverError("invalid blind judge attempt")
        prior = driver._read_attempts(root / ticket, b.binding)
        attempt = out["attempt"]
        if (not out.get("valid") or out.get("authority") != runtime.token(b.binding)
                or runtime.read(root / f"{ticket}-key.json") != key
                or len(prior) != attempt or driver.counted_attempts(prior) > b.prereg["judge"]["attempts_max"]
                or any(item.get("valid") for item in prior[:-1])
                or not last <= (seal._epoch(out.get("started_at")) or 0) <= (seal._epoch(out.get("ended_at")) or 0)):
            raise driver.DriverError(f"{ticket}: judge evidence differs from its packet, cap or chronology")
        directory = root / ticket / f"attempt-{attempt}"
        output = directory / "output.txt"
        stream = directory / "stream.jsonl"
        if (out.get("output") != f"judge/{ticket}/attempt-{attempt}/output.txt"
                or {k: v for k, v in prior[-1].items() if k != "n"} != out
                or runtime.digest(stream) != out.get("stream_sha256")
                or runtime.digest(output) != out.get("output_sha256")):
            raise driver.DriverError(f"{ticket}: judge output or stream digest differs")
        text = output.read_text(encoding="utf-8")
        summary = usage.parse_file(stream)
        driver._check_init(b, "void", summary["init"], model=b.prereg["judge"]["model"])
        terminal = summary.get("result") or {}
        if (summary["final_text"] != text or summary["tool_uses"] or summary["truncated"]
                or terminal.get("subtype") != "success" or terminal.get("is_error")):
            raise driver.DriverError(f"{ticket}: judge verdict differs from a completed tool-free stream")
        verdict, problems = judge.validate(text, sorted(key))
        if problems:
            raise driver.DriverError(f"{ticket}: invalid saved judge verdicts")
        verdicts[ticket], attempts[ticket] = verdict, attempt
        last = seal._epoch(out["ended_at"])
    return {"schema": "judge/1", "verdicts": judge.unblind(keys, verdicts, attempts), "attempts": attempts,
            "authority": runtime.token(b.binding)}



def _check_lane_captures(b, rows):
    fields = ("input", "cache_read", "cache_creation", "context", "output")
    for lane, row in rows.items():
        n = row["attempts"][-1]["n"]
        attempt = b.lanes_root / lane / f"attempt-{n}"
        stream = attempt / "stream.jsonl"
        summary = usage.parse_file(stream)
        driver._check_init(b, row["arm"], summary["init"])
        turns = [{k: item[k] for k in fields} for item in summary["turns"]]
        if (row["init"] != summary["init"] or row["usage"] != turns
                or any(row[k] != summary[k] for k in ("context_total", "output_total", "tool_uses"))):
            raise driver.DriverError(f"{lane}: usage or tool counts differ from the capture")
        if row["arm"] == "void":
            if row["void_answer"] != driver.void_answer(summary["final_text"]):
                raise driver.DriverError(f"{lane}: void answer differs from the capture")
        else:
            hunks = b.parse_u0((attempt / "diff-u0.patch").read_text(encoding="utf-8", errors="replace"))
            if row["touched_files"] != sorted(hunks) or row["hunks"] != {k: [list(h) for h in hs] for k, hs in hunks.items()}:
                raise driver.DriverError(f"{lane}: hunk coordinates differ from the capture")
        cwd = b.work_root / driver.opaque(b.seed, lane)
        home = b.sessions_root / driver.opaque(b.seed, f"{lane}#{n}") / "home"
        expected = driver.lane_integrity(stream, cwd, home, row["arm"],
                                         conservative=continuation.state(b) is not None)
        if row["integrity"] != expected:
            raise driver.DriverError(f"{lane}: integrity result differs from the capture")

def _read_scoring_records(b):
    runtime.bind(b)
    if not driver._smoke_passed(b):
        raise driver.DriverError("scoring needs verified smoke")
    plan = driver.lane_plan(b.prereg, b.truth)
    rows = driver.complete_records(b.prereg, driver.verified_records(b, plan))
    _check_lane_captures(b, rows)
    return rows


def cmd_unblind(a):
    _refuse_compromised(a)
    refuse_incomplete(a.round)
    if a.round == seal.ENFORCED_ROUND:
        b = _scoring_batch(a.round, a.bench_root)
        with runtime.lock(b.round_root):
            out = _validated_outputs(b, _read_scoring_records(b))
            runtime.write(b.records_dir.parent / "judge.json", out)
    else:
        _unblind_historical(a)


def _unblind_historical(a):
    bench_root = seal.round_root(a.bench_root, a.round)
    root = bench_root / "judge"
    outs = load_json(root / "judge-outputs.json")
    if set(outs) != set(prereg(a.round)["tickets"]):
        raise driver.DriverError("blind judging is incomplete")
    verdicts, attempts = {}, {}
    for g, o in sorted(outs.items()):
        if not o.get("valid"):
            raise SystemExit(f"{g}: no valid judge output ({o.get('problems')})")
        keys = load_json(root / f"{g}-key.json")
        text = (bench_root / o["output"]).read_text(encoding="utf-8")
        v, problems = judge.validate(text, sorted(keys))
        if problems:
            raise SystemExit(f"{g}: {problems}")
        verdicts[g] = v
        attempts[g] = o["attempt"]
    keys = {g: load_json(root / f"{g}-key.json") for g in verdicts}
    out = {"schema": "judge/1", "verdicts": judge.unblind(keys, verdicts, attempts), "attempts": attempts}
    path = REPO / "bench" / "results" / a.round / "judge.json"
    path.write_text(json.dumps(out, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(f"wrote {path.relative_to(REPO)}: {len(out['verdicts'])} verdicts")


def cmd_headline(a):
    refuse_incomplete(a.round)
    if a.round == COMPROMISED_ROUND and not a.check:
        raise driver.DriverError("the compromised round cannot generate a headline")
    rdir = REPO / "bench" / "results" / a.round
    if a.round == seal.ENFORCED_ROUND:
        b = _scoring_batch(a.round, a.bench_root)
        with runtime.lock(b.round_root):
            recs = _read_scoring_records(b)
            outputs = _validated_outputs(b, recs)
            if outputs != runtime.read(rdir / "judge.json"):
                raise driver.DriverError("unblinded verdicts differ from verified judge evidence")
            computed = headline.build(b.prereg, b.truth, recs.values(), outputs["verdicts"])
            return _headline(a, rdir, computed)
    p = prereg(a.round)
    recs = driver.complete_records(p, record.load_round(rdir / "lanes"))
    computed = headline.build(p, truths(p), recs.values(), load_json(rdir / "judge.json")["verdicts"])
    return _headline(a, rdir, computed)


def _headline(a, rdir, computed):
    hpath = rdir / "headline.json"
    doc = Path(a.doc)
    if a.check:
        h = load_json(hpath)
        problems = []
        if headline.dumps(computed) != hpath.read_text(encoding="utf-8"):
            problems.append("headline.json differs from the lane records and verdicts")
        problems += headline.check(doc.read_text(encoding="utf-8"), h)
        for pr in problems:
            print(pr)
        print("headline check:", "ok" if not problems else f"{len(problems)} problem(s)")
        return 1 if problems else 0
    rendered = markers.replace(doc.read_text(encoding="utf-8"), headline.render_sections(computed))
    hpath.write_text(headline.dumps(computed), encoding="utf-8")
    doc.write_text(rendered, encoding="utf-8")
    print(f"wrote {hpath.relative_to(REPO)} and the headline sections of {doc.name}")


def main(argv=None):
    ap = argparse.ArgumentParser(prog="python3 -m lanes")
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("admit-check")
    s.add_argument("--history", required=True)
    s = sub.add_parser("prompts")
    s.add_argument("--round", default=seal.ORIGINAL_ROUND)
    s = sub.add_parser("seal")
    s.add_argument("--round", default=seal.ORIGINAL_ROUND)
    s.add_argument("--date")
    s.add_argument("--check", action="store_true")
    s = sub.add_parser("plan")
    s.add_argument("--round", required=True)
    s.add_argument("--tree")
    for name in ("smoke", "batch", "judge-batch"):
        s = sub.add_parser(name)
        s.add_argument("--round", required=True)
        s.add_argument("--bench-root", default=os.environ.get("DEVSCOUT_BENCH_ROOT"), required=False)
        s.add_argument("--history", default=os.environ.get("MASSTRANSIT_HISTORY"))
        s.add_argument("--devscout", default=os.environ.get("DEVSCOUT_BIN"))
        if name == "smoke":
            s.add_argument("--before-seal", action="store_true",
                           help="check lane settings before the set is sealed; no ticket lane runs")
    s = sub.add_parser("unblind")
    s.add_argument("--round", required=True)
    s.add_argument("--bench-root", default=os.environ.get("DEVSCOUT_BENCH_ROOT"))
    s = sub.add_parser("headline")
    s.add_argument("--round", required=True)
    s.add_argument("--doc", required=True)
    s.add_argument("--bench-root", default=os.environ.get("DEVSCOUT_BENCH_ROOT"))
    s.add_argument("--check", action="store_true")
    a = ap.parse_args(argv)
    for need in ("bench_root", "history"):
        if a.cmd == "headline" and a.round != seal.ENFORCED_ROUND:
            continue
        if hasattr(a, need) and getattr(a, need) is None:
            ap.error(f"--{need.replace('_', '-')} is required (or its environment variable)")
    try:
        return globals()["cmd_" + a.cmd.replace("-", "_")](a) or 0
    except (driver.DriverError, seal.SealError, headline.HeadlineError, judge.JudgeError,
            admission.AdmissionError, tickets.TicketError, prompts.PromptError, ValueError, OSError) as e:
        print(f"lanes {a.cmd}: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
