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

import benchmark_publication as publication
from lanes import admission, driver, headline, judge, prompts, record, seal, tickets

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
SEAL_DIR = REPO / driver.SEAL_DIR
PREREG = "preregistration-0.8.0.json"


def load_json(p):
    return json.loads(Path(p).read_text(encoding="utf-8"))


def prereg(round_id=seal.ORIGINAL_ROUND):
    name = PREREG if round_id == seal.ORIGINAL_ROUND else "preregistration.json"
    source = REPO / seal.round_path(round_id) / name
    if not source.is_file():
        raise seal.SealError(f"round {round_id} has no preregistration")
    p = load_json(source)
    if round_id != seal.ORIGINAL_ROUND and p.get("round") != round_id:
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


def cmd_smoke(a):
    b = batch(a, seal_gate=(lambda: {"commit": None, "epoch": 0}) if a.before_seal else None)
    driver.gate(b)
    report = driver.smoke(b)
    print(json.dumps(report, indent=1))
    return 0 if report["passed"] else 1


def cmd_batch(a):
    counts = driver.run_batch(batch(a))
    print(json.dumps(counts, indent=1))
    return 3 if counts.get("paused") else 0


def packet_inputs(b):
    p = b.prereg
    recs = driver.complete_records(p, record.load_round(b.records_dir))
    diffs = {}
    for lane, r in recs.items():
        if r["arm"] == "void":
            continue
        n = r["attempts"][-1]["n"]
        diffs[lane] = (b.lanes_root / lane / f"attempt-{n}" / "diff.patch").read_text(encoding="utf-8")
    tix = {g: {"text": tickets.ticket_text(SEAL_DIR / f"{g}-ticket.md"),
               "fix_diff": (SEAL_DIR / f"{g}-fix.diff").read_text(encoding="utf-8")} for g in p["tickets"]}
    jp = (SEAL_DIR / "prompts" / "judge.md").read_text(encoding="utf-8")
    return judge.build_packets(tix, diffs, jp, p["shuffle_seed"])


def cmd_judge_batch(a):
    b = batch(a)
    packets, keys = packet_inputs(b)
    kdir = b.judge_root
    kdir.mkdir(parents=True, exist_ok=True)
    for g, k in keys.items():
        (kdir / f"{g}-key.json").write_text(json.dumps(k, indent=1, sort_keys=True) + "\n")

    def validate(ticket, output):
        _, problems = judge.validate(output, sorted(keys[ticket]))
        return problems
    out = driver.judge_batch(b, lambda t: packets[t], validate)
    print(json.dumps({t: {"valid": v.get("valid"), "attempt": v.get("attempt")} for t, v in out.items()}, indent=1))


def cmd_unblind(a):
    refuse_incomplete(a.round)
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
    p = prereg(a.round)
    rdir = REPO / "bench" / "results" / a.round
    recs = driver.complete_records(p, record.load_round(rdir / "lanes"))
    computed = headline.build(p, truths(p), recs.values(), load_json(rdir / "judge.json")["verdicts"])
    hpath = rdir / "headline.json"
    doc = Path(a.doc)
    text = publication.read_text(doc)
    if a.check:
        publication.validate(doc, text, reproducible=True)
        h = load_json(hpath)
        problems = []
        if headline.dumps(computed) != hpath.read_text(encoding="utf-8"):
            problems.append("headline.json differs from the lane records and verdicts")
        problems += headline.check(text, h)
        for pr in problems:
            print(pr)
        print("headline check:", "ok" if not problems else f"{len(problems)} problem(s)")
        return 1 if problems else 0
    rendered = publication.prepare_marked(
        doc, text, headline.render_sections(computed), a.round[:10]
    )
    publication.write_text(hpath, headline.dumps(computed))
    publication.write_text(doc, rendered)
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
    s.add_argument("--check", action="store_true")
    a = ap.parse_args(argv)
    for need in ("bench_root", "history"):
        if hasattr(a, need) and getattr(a, need) is None:
            ap.error(f"--{need.replace('_', '-')} is required (or its environment variable)")
    try:
        return globals()["cmd_" + a.cmd.replace("-", "_")](a) or 0
    except (driver.DriverError, seal.SealError, headline.HeadlineError, judge.JudgeError,
            admission.AdmissionError, tickets.TicketError, prompts.PromptError, ValueError) as e:
        print(f"lanes {a.cmd}: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
