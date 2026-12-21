"""python3 -m lanes <command> — the agent-outcome lanes.

  admit-check --history DIR          recompute every admission verdict from the local history
  prompts [--round R]                render or verify the verbatim lane and void prompts
  judge-proof --round R ...          the paid proof of the judge request, before the seal (operator);
                                     --status prints its next step and starts nothing
  seal [--round R] --date YYYY-MM-DD write the manifest (sha256 per file); seal --check verifies it
  plan --round R [--tree REF]        dry run: measured tree, 44 lanes, operator commands
  status --round R --bench-root D    the seal, the final lanes and the valid judge groups; starts nothing
  smoke --round R ...                the smoke gate alone (lane settings, before the seal)
  batch --round R ...                run the lanes (operator); re-running resumes
  judge-batch --round R ...          the blind judge, after every lane is final (operator)
  unblind --round R --bench-root D   validate the judge outputs and write judge.json
  headline --round R --doc FILE      write headline.json and the generated headline sections
  headline --round R --doc FILE --check   regenerate and compare, exit 1 on any difference

The batch, smoke and judge commands start model sessions; they are run by the operator with a
credential in the environment. The history source is a local clone that holds every ticket base.

There are two kinds of round check. A command that starts a session or writes a score needs a
working tree whose lane sources equal the sealed digests. `seal --check`, `plan` and
`headline --check` compare those digests with the files at the round's own seal commit, so a
finished round stays checkable after a later source edit.

Exit codes: 0 done, 1 an outcome that needs a decision, 2 refused, 3 paused at an account limit;
the same command resumes a pause.
"""

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

import benchmark_publication as publication
import gitutil
from benchmark_host import HostAdmissionError
from lanes import admission, driver, headline, judge, judge_proof, prompts, record, runtime, seal, spend, tickets, usage

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
SEAL_DIR = REPO / driver.SEAL_DIR
PREREG = "preregistration-0.8.0.json"


def load_json(p):
    return json.loads(Path(p).read_text(encoding="utf-8"))


def prereg(round_id=seal.ORIGINAL_ROUND, *, live=False):
    if seal.enforced(round_id):
        return (seal.live if live else seal.recorded)(REPO, round_id)
    name = PREREG if round_id == seal.ORIGINAL_ROUND else "preregistration.json"
    source = REPO / seal.round_path(round_id) / name
    if not source.is_file():
        raise seal.SealError(f"round {round_id} has no preregistration")
    p = load_json(source)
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
    p = prereg(a.round, live=not a.check)
    amended = (seal.classifier_amendment(REPO, seal.registration(REPO, a.round))
               if a.round == seal.CORRECTED_ROUND else None)
    if amended:
        if not a.check:
            raise seal.SealError("a classifier amendment retains the original seal")
        judge_proof.check_receipt(REPO, p)
        print("seal: ok")
        return 0
    if a.check:
        problems = seal.check(root, shared_dir=shared)
        if not problems and p["schema"] in (seal.REGISTRATION_V2, seal.REGISTRATION_V3):
            judge_proof.check_receipt(REPO, p)
        for pr in problems:
            print(pr)
        print("seal:", "ok" if not problems else f"{len(problems)} problem(s)")
        return 1 if problems else 0
    if not a.date:
        raise SystemExit("seal needs --date")
    if seal.enforced(a.round):
        driver.validate_order(p)
        if driver.resolve_tree(REPO, p["tree"]["ref"]) != p["tree"]["commit"]:
            raise seal.SealError("measured tree differs from the registered commit")
        judge.load_texts(root, p["judge"])
        judge_proof.check_receipt(REPO, p)
        if p["schema"] == seal.REGISTRATION_V3:
            proof_path = f"{seal.round_path(a.round)}/{seal.PROOF_RECEIPT}"
            try:
                gitutil.committed_clean(REPO, proof_path)
            except gitutil.NotCommitted as error:
                raise seal.SealError("commit the passing proof receipt before sealing") from error
    m = seal.build(root, a.date, shared_dir=shared)
    seal.write_manifest(root, m)
    print(f"sealed {len(m['files'])} files")


def batch(a, **kw):
    refuse_incomplete(a.round)
    p = prereg(a.round, live=True)
    kw.setdefault("release_authority", getattr(a, "release_authority", None))
    kw.setdefault("subscription", getattr(a, "subscription", None))
    return driver.Batch(repo=REPO, round_id=a.round, bench_root=a.bench_root,
                        history=a.history, prereg=p,
                        truth=truths(p), devscout=getattr(a, "devscout", None), **kw)


def cmd_plan(a):
    p = prereg(a.round)
    ref = a.tree or p["tree"]["ref"]
    sha = driver.resolve_tree(REPO, ref)
    print(driver.plan_text(p, truths(p), a.round, ref, sha), end="")


def _refuse_compromised(a):
    if a.round == seal.COMPROMISED_ROUND:
        raise driver.DriverError("the compromised round is retained for historical checks")


def cmd_smoke(a):
    _refuse_compromised(a)
    if seal.enforced(a.round) and a.before_seal:
        raise driver.DriverError("an enforced round needs a committed seal before smoke")
    b = batch(a, seal_gate=(lambda: {"commit": None, "epoch": 0}) if a.before_seal else None)
    report = driver.run_smoke(b)
    print(json.dumps(report, indent=1))
    if b.control.spend_limited:
        raise driver.Paused("smoke paused after an account limit; rerun when access is restored")
    return 0 if report["passed"] else 1


def cmd_batch(a):
    _refuse_compromised(a)
    counts = driver.run_batch(batch(a))
    print(json.dumps(counts, indent=1))
    if counts.get("paused"):
        return 3
    return 1 if seal.enforced(a.round) and (counts["missing"] or counts["unfinished"] or "judging" in counts) else 0


def cmd_judge_proof(a):
    refuse_incomplete(a.round)
    if not seal.enforced(a.round):
        raise driver.DriverError("only a round with registered judge texts has a judge proof")
    p = prereg(a.round, live=True)
    if a.round == seal.CORRECTED_ROUND and seal.CORRECTION in seal.registration(REPO, a.round):
        raise driver.DriverError("the classifier correction permits only judging")
    if p["schema"] not in (seal.REGISTRATION_V2, seal.REGISTRATION_V3):
        raise driver.DriverError("only a round with registered judge texts has a judge proof")
    return judge_proof.command(REPO, p, a.bench_root, a.history, max_sessions=a.max_sessions, max_price=a.max_price,
                               status=a.status, release_authority=getattr(a, "release_authority", None),
                               subscription=getattr(a, "subscription", None), packet_root=getattr(a, "packet_root", None))


def cmd_status(a):
    refuse_incomplete(a.round)
    if not seal.enforced(a.round):
        raise driver.DriverError("only an enforced round has a status")
    p = prereg(a.round, live=True)
    commit = driver.default_seal_gate(REPO, a.round)["commit"]
    if a.seal and a.seal != commit:
        raise seal.SealError(f"the round is sealed at {commit}, not at {a.seal}")
    root = seal.round_root(a.bench_root, a.round)
    authority = None
    if (root / "authority.json").exists():
        authority = runtime.read(root / "authority.json")
        if authority.get("round") != a.round or authority.get("seal") != commit:
            raise driver.DriverError("the runtime folder belongs to another round or seal")
    rows = record.load_round(REPO / "bench" / "results" / a.round / "lanes")
    if a.round == seal.CORRECTED_ROUND and seal.CORRECTION in seal.registration(REPO, a.round):
        rows = _read_scoring_records(_scoring_batch(a.round, a.bench_root))
    groups = [driver._read_attempts(root / "judge" / t, authority) for t in p["tickets"]]
    valid = [any(item.get("valid") for item in attempts) for attempts in groups]
    final = sum(row["state"] in ("completed", "stopped") for row in rows.values())
    print(f"round {a.round}: seal {commit[:12]} ok; {final}/{len(p['lane_order'])} lanes final; "
          f"{sum(valid)}/{len(valid)} judge groups valid")
    release_authority = getattr(a, "release_authority", None)
    if p["schema"] == seal.REGISTRATION_V3 and authority and release_authority:
        ledger = spend.Ledger(a.bench_root, a.round, authority["release"], release_authority)
        print("Estimated list price and counted sessions:", json.dumps(ledger.status(), sort_keys=True))
    if final != len(rows):
        raise driver.Unresolved("a lane used its attempts without a result")
    if any(not ok and driver.counted_attempts(attempts) >= p["judge"]["attempts_max"]
           for ok, attempts in zip(valid, groups)):
        raise driver.Unresolved("a judge group used its attempts without a valid output")
    if final == len(p["lane_order"]):
        driver.check_classifier_rule(p, rows)


def packet_inputs(b):
    recs = _read_scoring_records(b) if b.correction else driver.complete_records(b.prereg, record.load_round(b.records_dir))
    return judge.round_packets(b.prereg, recs, b.lanes_root, SEAL_DIR,
                               reply=b.judge_texts.reply if b.judge_texts else "")


def cmd_judge_batch(a):
    _refuse_compromised(a)
    b = batch(a)

    def prepare():
        if b.enforced and not b.correction:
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
        raise driver.DriverError("an enforced round needs --bench-root to verify retained evidence")
    p = prereg(round_id, live=True)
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
    packets, keys = packet_inputs(b)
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
                or out.get("packet_sha256") != hashlib.sha256(packets[ticket].encode()).hexdigest()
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



def _check_lane_captures(b, rows, *, amended=False):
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
        replay = (lambda path: runtime.correction_git_path(b, row, attempt, path)) if amended else None
        expected = driver.lane_integrity(stream, cwd, home, row["arm"], conservative=b.enforced and not amended,
                                         release_policy=b.release_round, replay=replay)
        if row["integrity"] != expected:
            raise driver.DriverError(f"{lane}: integrity result differs from the capture")

def _read_scoring_records(b):
    runtime.bind(b)
    if not driver._smoke_passed(b):
        raise driver.DriverError("scoring needs verified smoke")
    plan = driver.lane_plan(b.prereg, b.truth)
    rows = driver.complete_records(b.prereg, runtime.records(b, plan))
    runtime.checked_correction(b, rows)
    _check_lane_captures(b, rows, amended=bool(b.correction))
    driver.check_classifier_rule(b.prereg, rows)
    return rows


def cmd_unblind(a):
    _refuse_compromised(a)
    refuse_incomplete(a.round)
    if seal.enforced(a.round):
        b = _scoring_batch(a.round, a.bench_root)
        with runtime.lock(b.round_root):
            rows = _read_scoring_records(b)
            out = _validated_outputs(b, rows)
            if b.correction:
                runtime.write(b.records_dir.parent / seal.CORRECTION_RECEIPT, runtime.checked_correction(b, rows))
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
    if a.round == seal.COMPROMISED_ROUND and not a.check:
        raise driver.DriverError("the compromised round cannot generate a headline")
    rdir = REPO / "bench" / "results" / a.round
    if seal.enforced(a.round) and a.check:
        return _headline(a, rdir, _committed_headline(a.round, rdir))
    if seal.enforced(a.round):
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


def _committed_headline(round_id, rdir):
    """The headline from committed files alone: registration, seal, lane records and verdicts."""
    p = prereg(round_id)
    sealed = seal.require_sealed(REPO, seal.round_path(round_id), shared_dir_rel=driver.SEAL_DIR)
    recs = driver.complete_records(p, record.load_round(rdir / "lanes"))
    judged = seal.read_json(rdir / "judge.json")
    if round_id == seal.CORRECTED_ROUND and (amended := seal.classifier_amendment(REPO, seal.registration(REPO, round_id))):
        path = rdir / seal.CORRECTION_RECEIPT
        for committed in (path, rdir / "lanes", rdir / "judge.json"):
            gitutil.committed_clean(REPO, committed.relative_to(REPO).as_posix())
        runtime.check_correction_public(amended, rdir / "lanes", recs, seal.read_json(path))
    driver.check_classifier_rule(p, recs)
    if set(recs) != set(p["lane_order"]) or {row.get("authority") for row in recs.values()} != {judged.get("authority")}:
        raise driver.DriverError("lane records and verdicts do not belong to one runtime of this round")
    if early := seal.lane_starts_after(sealed["epoch"], recs.values()):
        raise driver.DriverError("lanes started before the seal commit: " + ", ".join(early))
    flagged = set(driver.flagged_lanes(recs))
    if set(judged.get("verdicts") or {}) != {k for k, row in recs.items() if row["arm"] != "void"} - flagged:
        raise driver.DriverError("the verdicts do not cover exactly the judged lanes")
    return headline.build(p, truths(p), recs.values(), judged["verdicts"])


def _headline(a, rdir, computed):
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


def _at_least(kind, least):
    def number(text):
        value = kind(text)
        if not least <= value < float("inf"):
            raise ValueError(text)
        return value
    return number


def main(argv=None, *, release_authority=None, subscription=None, packet_root=None):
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
    s = sub.add_parser("judge-proof")
    s.add_argument("--round", required=True)
    s.add_argument("--bench-root", default=os.environ.get("DEVSCOUT_BENCH_ROOT"))
    s.add_argument("--history", default=os.environ.get("MASSTRANSIT_HISTORY"))
    s.add_argument("--max-sessions", type=_at_least(int, 1), required=True,
                   help="the most sessions of this proof that may reach the model")
    s.add_argument("--max-price", type=_at_least(float, 0.01), required=True,
                   help="the list price in dollars that this proof may reach")
    s.add_argument("--status", action="store_true", help="print the next step; start and write nothing")
    s = sub.add_parser("status")
    s.add_argument("--round", required=True)
    s.add_argument("--bench-root", default=os.environ.get("DEVSCOUT_BENCH_ROOT"))
    s.add_argument("--seal", help="refuse any other seal commit")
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
    a.release_authority = release_authority
    a.subscription = subscription
    a.packet_root = packet_root
    for need in ("bench_root", "history"):
        if a.cmd == "headline":
            continue
        if hasattr(a, need) and getattr(a, need) is None:
            ap.error(f"--{need.replace('_', '-')} is required (or its environment variable)")
    try:
        return globals()["cmd_" + a.cmd.replace("-", "_")](a) or 0
    except KeyboardInterrupt:
        print(f"lanes {a.cmd}: interrupted; the same command resumes", file=sys.stderr)
        return 130
    except driver.DriverError as e:
        print(f"lanes {a.cmd}: {e}", file=sys.stderr)
        return e.exit_code
    except spend.Exhausted as e:
        print(f"lanes {a.cmd}: {e}", file=sys.stderr)
        return 1
    except (seal.SealError, headline.HeadlineError, judge.JudgeError,
            admission.AdmissionError, tickets.TicketError, prompts.PromptError, HostAdmissionError, ValueError, OSError) as e:
        print(f"lanes {a.cmd}: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
