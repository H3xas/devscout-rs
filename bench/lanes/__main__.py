"""python3 -m lanes <command> — the agent-outcome lanes.

  admit-check --history DIR          recompute every admission verdict from the local history
  prompts                            render the verbatim lane and void prompts into the sealed set
  seal --date YYYY-MM-DD             write the manifest (sha256 per file); seal --check verifies it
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
from lanes import admission, driver, headline, judge, prompts, record, seal, tickets

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
SEAL_DIR = REPO / driver.SEAL_DIR
PREREG = "preregistration-0.8.0.json"


def load_json(p):
    return json.loads(Path(p).read_text(encoding="utf-8"))


def prereg():
    return load_json(SEAL_DIR / PREREG)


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
    p = prereg()
    for path in prompts.render(SEAL_DIR, p["tickets"]):
        print(path)


def cmd_seal(a):
    if a.check:
        problems = seal.check(SEAL_DIR)
        for pr in problems:
            print(pr)
        print("seal:", "ok" if not problems else f"{len(problems)} problem(s)")
        return 1 if problems else 0
    if not a.date:
        raise SystemExit("seal needs --date")
    m = seal.build(SEAL_DIR, a.date, corpus={"id": "csharp", "repo": "MassTransit/MassTransit"})
    seal.write_manifest(SEAL_DIR, m)
    print(f"sealed {len(m['files'])} files")


def batch(a, **kw):
    p = prereg()
    return driver.Batch(repo=REPO, round_id=a.round, bench_root=a.bench_root, history=a.history, prereg=p,
                        truth=truths(p), devscout=getattr(a, "devscout", None), **kw)


def cmd_plan(a):
    p = prereg()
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


def packet_inputs(b):
    p = b.prereg
    recs = record.load_round(b.records_dir)
    diffs = {}
    for lane, r in recs.items():
        if r["arm"] == "void":
            continue
        n = r["attempts"][-1]["n"]
        diffs[lane] = (b.bench_root / "lanes" / lane / f"attempt-{n}" / "diff.patch").read_text(encoding="utf-8")
    tix = {g: {"text": tickets.ticket_text(SEAL_DIR / f"{g}-ticket.md"),
               "fix_diff": (SEAL_DIR / f"{g}-fix.diff").read_text(encoding="utf-8")} for g in p["tickets"]}
    jp = (SEAL_DIR / "prompts" / "judge.md").read_text(encoding="utf-8")
    return judge.build_packets(tix, diffs, jp, p["shuffle_seed"])


def cmd_judge_batch(a):
    b = batch(a)
    packets, keys = packet_inputs(b)
    kdir = Path(a.bench_root) / "judge"
    kdir.mkdir(parents=True, exist_ok=True)
    for g, k in keys.items():
        (kdir / f"{g}-key.json").write_text(json.dumps(k, indent=1, sort_keys=True) + "\n")

    def validate(ticket, output):
        _, problems = judge.validate(output, sorted(keys[ticket]))
        return problems
    out = driver.judge_batch(b, lambda t: packets[t], validate)
    print(json.dumps({t: {"valid": v.get("valid"), "attempt": v.get("attempt")} for t, v in out.items()}, indent=1))


def cmd_unblind(a):
    root = Path(a.bench_root) / "judge"
    outs = load_json(root / "judge-outputs.json")
    verdicts, attempts = {}, {}
    for g, o in sorted(outs.items()):
        if not o.get("valid"):
            raise SystemExit(f"{g}: no valid judge output ({o.get('problems')})")
        keys = load_json(root / f"{g}-key.json")
        text = (Path(a.bench_root) / o["output"]).read_text(encoding="utf-8")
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
    p = prereg()
    rdir = REPO / "bench" / "results" / a.round
    hpath = rdir / "headline.json"
    doc = Path(a.doc)
    if a.check:
        h = load_json(hpath)
        rebuilt = headline.build(p, truths(p), record.load_round(rdir / "lanes"), load_json(rdir / "judge.json")["verdicts"])
        problems = []
        if headline.dumps(rebuilt) != hpath.read_text(encoding="utf-8"):
            problems.append("headline.json differs from the lane records and verdicts")
        problems += headline.check(doc.read_text(encoding="utf-8"), h)
        for pr in problems:
            print(pr)
        print("headline check:", "ok" if not problems else f"{len(problems)} problem(s)")
        return 1 if problems else 0
    h = headline.build(p, truths(p), record.load_round(rdir / "lanes"), load_json(rdir / "judge.json")["verdicts"])
    hpath.write_text(headline.dumps(h), encoding="utf-8")
    doc.write_text(markers.replace(doc.read_text(encoding="utf-8"), headline.render_sections(h)), encoding="utf-8")
    print(f"wrote {hpath.relative_to(REPO)} and the headline sections of {doc.name}")


def main(argv=None):
    ap = argparse.ArgumentParser(prog="python3 -m lanes")
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("admit-check")
    s.add_argument("--history", required=True)
    sub.add_parser("prompts")
    s = sub.add_parser("seal")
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
        if hasattr(a, need) and getattr(a, need) is None and a.cmd != "unblind":
            ap.error(f"--{need.replace('_', '-')} is required (or its environment variable)")
    try:
        return globals()["cmd_" + a.cmd.replace("-", "_")](a) or 0
    except (driver.DriverError, seal.SealError, headline.HeadlineError, judge.JudgeError,
            admission.AdmissionError, tickets.TicketError, prompts.PromptError, ValueError) as e:
        print(f"lanes {a.cmd}: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
