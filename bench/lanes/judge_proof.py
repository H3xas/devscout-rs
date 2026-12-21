"""Paid proof of a round's judge request, on recorded packets, before the round is sealed.

The packets are the judge packets of an earlier round whose verdicts are published, rebuilt from its
retained diffs and compared with registered digests. The proof counts whether an output is valid. It
never reports a verdict.

The control sends the request without the round's two judge texts on the control packet, a packet
whose judge is known to have failed: four sessions, and four more only if none failed. A control
session fails when it returns tool-call markup and leaves a candidate without a verdict. The repaired
request then runs six times on the control packet and twice on every other packet. All of these
outputs must be valid, so the first one that is not ends the proof: no session starts after it.
The December 21 amendment carries the eight valid controls of one registered round into the
repaired stage while preserving the original control result in the receipt.

Each session has one outcome:
  complete       the stream has a final result that is not an API error; counted
  stopped        a registered cap ended the session; counted, never valid
  account-limit  an account limit rejected the session or cut it off; kept, not counted
  lost           a closed terminal or a transport error left no final result; kept, not counted

The slot of a session that is not counted runs again. The eleventh lost session ends the proof. A lost
repaired session whose text already shows markup is counted as a miss. A lost control session is
never the required failure.

Two limits come from the caller. Every session that reached the model fills the session limit,
whatever its outcome. A price is known only after a session, so a session starts only when the price
limit has room for it and for every running one at RESERVE each.

Outcomes are read from the captured streams, so a finished session counts even when its receipt was
not written. `assess` decides the next step from the session list alone; `lanes seal` runs it again
on the published receipt.
"""

import concurrent.futures
import dataclasses
import functools
import hashlib
import json
import math
import re
import shutil
import threading
from pathlib import Path

import gitutil
from lanes import driver, judge, record, runtime, seal, usage

PACKETS = "judge-proof-packets.json"
PACKETS_SCHEMA = "judge-proof-packets/2"
RECEIPT = seal.PROOF_RECEIPT
RECEIPT_SCHEMA = "judge-proof/2"
CONTROL_WAVES, CONTROL_WAVE, CONTROL_REPEATS, OTHER_REPEATS, WIDTH, MAX_LOST = 2, 4, 6, 2, 4, 10
RESERVE = 3.0
OUTCOMES = ("complete", "stopped", "account-limit", "lost")


class ProofError(driver.DriverError):
    pass


# ---------------------------------------------------------------- packets

def _labels(row):
    return tuple(f"L{i:02d}" for i in range(1, row["candidates"] + 1))


def _earlier_ok(item):
    return (isinstance(item, dict) and set(item) == {"commit", "packets", "control_sessions", "control_failures"}
            and re.fullmatch(r"[0-9a-f]{40}", str(item["commit"])) is not None
            and isinstance(item["packets"], str) and bool(item["packets"].strip())
            and type(item["control_sessions"]) is int and type(item["control_failures"]) is int
            and 0 <= item["control_failures"] <= item["control_sessions"])


def load_packets(repo, round_id, tickets):
    """The registered packet list. Its shape is checked here, its digests before a session starts."""
    data = seal.read_json(Path(repo) / seal.round_path(round_id) / PACKETS)
    rows, earlier = data.get("packets"), data.get("earlier_proofs")
    if (set(data) != {"schema", "round", "source_round", "control_packet", "earlier_proofs", "packets"}
            or data["schema"] != PACKETS_SCHEMA or data["round"] != round_id
            or not isinstance(data["source_round"], str) or data["source_round"] == round_id
            or not isinstance(rows, dict) or set(rows) != set(tickets) or data["control_packet"] not in tickets
            or not isinstance(earlier, list) or not all(map(_earlier_ok, earlier))):
        raise ProofError(f"{PACKETS}: invalid packet list")
    seal.round_path(data["source_round"])
    for name, row in rows.items():
        if (not isinstance(row, dict) or set(row) != {"sha256", "bytes", "candidates"}
                or not seal.is_digest(row["sha256"]) or type(row["bytes"]) is not int or type(row["candidates"]) is not int or row["candidates"] < 1):
            raise ProofError(f"{PACKETS}: {name} needs a digest, a size and a candidate count")
    return data


def rebuild(repo, bench_root, packets):
    """-> {packet name: text} of the source round, equal to the registered digests."""
    repo, source = Path(repo), packets["source_round"]
    results = f"bench/results/{source}"
    try:
        gitutil.committed_clean(repo, f"{results}/judge.json")
    except gitutil.NotCommitted:
        raise ProofError(f"round {source} has no published verdicts, so its packets stay blind") from None
    registered = seal.read_json(repo / seal.round_path(source) / "preregistration.json")
    texts, keys = judge.round_packets(registered, record.load_round(repo / results / "lanes"),
                                      seal.round_root(bench_root, source) / "lanes", repo / seal.SHARED_DIR)
    if set(texts) != set(packets["packets"]):
        raise ProofError(f"round {source} holds other packets than {PACKETS} names")
    for name, row in packets["packets"].items():
        if (_sha(texts[name]), len(texts[name].encode()), len(keys[name])) != (
                row["sha256"], row["bytes"], row["candidates"]):
            raise ProofError(f"packet {name} differs from its registered digest")
    return texts


def _sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


# ---------------------------------------------------------------- the decision

@dataclasses.dataclass(frozen=True)
class Slot:
    request: str
    packet: str
    run: int

    @property
    def name(self):
        return f"{self.request}-{self.packet}-{self.run}"


class Order:
    """The sessions of a proof over one packet list, in the order they start."""
    def __init__(self, packets):
        self.control, self.source = packets["control_packet"], packets["source_round"]
        self.candidates = {name: row["candidates"] for name, row in packets["packets"].items()}
        self.waves = [[Slot("control", self.control, wave * CONTROL_WAVE + i) for i in range(1, CONTROL_WAVE + 1)]
                      for wave in range(CONTROL_WAVES)]
        self.repaired = [Slot("repaired", self.control, run) for run in range(1, CONTROL_REPEATS + 1)]
        self.repaired += [Slot("repaired", name, run) for name in sorted(self.candidates) if name != self.control
                          for run in range(1, OTHER_REPEATS + 1)]
        self.slots = {slot.name: slot for slot in [*sum(self.waves, []), *self.repaired]}


@dataclasses.dataclass(frozen=True)
class State:
    counted: int
    lost: int
    step: str
    todo: tuple = ()
    passed: bool = False

    def line(self, round_id):
        return f"judge proof {round_id}: {self.counted} sessions counted; {self.step}"


def is_counted(row, *, release=False):
    return row["outcome"] in ("complete", "stopped") or (
        row["outcome"] == "lost" and (release or row["request"] == "repaired" and row["markup"]))


def is_miss(row, *, release=False):
    return row["request"] == "repaired" and is_counted(row, release=release) and not row["valid"]


AMENDED_ROUND = "2026-12-20-0.11.0"
AMENDMENT = "proof_bar_amendment"
DISCLOSURE = {
    "schema": "judge-proof-bar-amendment/1", "round": AMENDED_ROUND, "cli_version": "2.1.353",
    "date": "2026-12-21", "original_exit": 1,
    "original_result": "8 sessions counted; no control session failed on packet G4",
    "control_observation": "The defect did not reproduce in eight G4 controls on Claude Code 2.1.353.",
    "interpretation": "This post-observation amendment checks the validity of the repaired request on the registered CLI and packets. Comparative effect and defect prevalence remain unresolved.",
    "repaired_rule": "all twelve repaired replies must be valid",
}
CONTROL_IDENTITY = ("slot", "attempt", "prompt_sha256", "stream_sha256")


def registered_amendment(p, order):
    if AMENDMENT not in p:
        return None
    amendment = p[AMENDMENT]
    if (p["schema"] != seal.REGISTRATION_V3 or p["round"] != AMENDED_ROUND
            or p["cli_version"] != DISCLOSURE["cli_version"] or not isinstance(amendment, dict)
            or set(amendment) != set(DISCLOSURE) | {"controls"}
            or any(type(amendment[key]) is not type(value) or amendment[key] != value
                   for key, value in DISCLOSURE.items())):
        raise ProofError("invalid or out-of-round proof-bar amendment")
    controls = amendment["controls"]
    slots = [slot.name for wave in order.waves for slot in wave]
    repaired = [Slot("repaired", packet, run) for packet, count in (("G4", 6), ("G1", 2), ("G2", 2), ("G3", 2))
                for run in range(1, count + 1)]
    if (order.control != "G4" or order.candidates.get("G4") != 10 or order.repaired != repaired
            or not isinstance(controls, list) or len(controls) != 8 or len(slots) != 8
            or any(not isinstance(row, dict) or set(row) != set(CONTROL_IDENTITY)
                   or row["slot"] != slot or type(row["attempt"]) is not int or row["attempt"] != 1
                   or not seal.is_digest(row["prompt_sha256"]) or not seal.is_digest(row["stream_sha256"])
                   for row, slot in zip(controls, slots))):
        raise ProofError("invalid registered control identities")
    if len({row["stream_sha256"] for row in controls}) != 8 or len({row["prompt_sha256"] for row in controls}) != 1:
        raise ProofError("duplicate streams or different prompts in the registered controls")
    return amendment


def _check_amendment_registration(repo, p):
    if p["round"] == AMENDED_ROUND or AMENDMENT in p:
        path = f"{seal.round_path(p['round'])}/preregistration.json"
        try:
            gitutil.committed_clean(repo, path)
        except gitutil.NotCommitted as error:
            raise ProofError(str(error)) from None
        if seal.read_json(Path(repo) / path).get(AMENDMENT) != p.get(AMENDMENT):
            raise ProofError("the proof-bar amendment differs from the committed registration")


def _assess_amended(sessions, order, amendment):
    controls = amendment["controls"]
    if len(sessions) < len(controls) or any(
        {key: row.get(key) for key in CONTROL_IDENTITY} != expected
        or (row.get("request"), row.get("packet"), row.get("outcome"), row.get("valid"),
            row.get("markup"), row.get("verdicts")) != ("control", "G4", "complete", True, False, 10)
        for row, expected in zip(sessions, controls)
    ):
        raise ProofError("the proof-bar amendment requires the eight exact valid controls in order")
    counted, attempt = len(controls), 1
    repaired = iter(order.repaired)
    slot = next(repaired)
    for index, row in enumerate(sessions[len(controls):], len(controls) + 1):
        if (slot is None or row["slot"] != slot.name or row["request"] != slot.request
                or row["packet"] != slot.packet or row["attempt"] != attempt):
            raise ProofError("sessions outside the amended repaired order")
        if not is_counted(row, release=True):
            if row["outcome"] != "account-limit":
                raise ProofError("invalid uncounted repaired session")
            attempt += 1
            continue
        counted += 1
        if is_miss(row, release=True):
            if index != len(sessions):
                raise ProofError("a session follows the first repaired miss")
            return State(counted, 0, "the repaired request missed its bar")
        slot, attempt = next(repaired, None), 1
    if slot is None:
        return State(counted, 0, "passed", passed=True)
    return State(counted, 0, f"next repaired request, starting at {slot.name}", (slot,))


def assess(sessions, order, *, release=False, amendment=None):
    """-> the State after `sessions`."""
    if amendment is not None:
        return _assess_amended(sessions, order, amendment)
    counted = {}
    for row in sessions:
        if row["slot"] in counted:
            raise ProofError(f"{row['slot']}: a session follows the one that was counted")
        if is_counted(row, release=release):
            counted[row["slot"]] = row
    lost = sum(row["outcome"] == "lost" and not is_counted(row, release=release) for row in sessions)
    reached = set()

    def settle(slots):
        reached.update(slot.name for slot in slots)
        return tuple(slot for slot in slots if slot.name not in counted)

    def state(step, **more):
        if stray := sorted({row["slot"] for row in sessions} - reached):
            raise ProofError("sessions outside the order of the proof: " + ", ".join(stray))
        if lost > MAX_LOST:
            step, more = f"more than {MAX_LOST} lost sessions", {}
        return State(len(counted), lost, step, **more)

    for wave in order.waves:
        if todo := settle(wave):
            return state(f"next control, packet {order.control} of round {order.source}", todo=todo)
        if any(counted[slot.name]["markup"] and counted[slot.name]["verdicts"] < order.candidates[slot.packet]
               for slot in wave):
            break
    else:
        return state(f"no control session failed on packet {order.control}")
    todo = settle(order.repaired)
    if any(is_miss(row, release=release) for row in counted.values()):
        return state("the repaired request missed its bar")
    return state("next repaired request", todo=todo) if todo else state("passed", passed=True)


@dataclasses.dataclass
class Ledger:
    """What the sessions so far have used of the caller's two limits."""
    max_sessions: int
    max_price: float
    sessions: int = 0
    price: float = 0.0
    running: int = 0

    def room(self):
        return (self.sessions + self.running < self.max_sessions
                and self.price + RESERVE * (self.running + 1) <= self.max_price)

    def add(self, spend):
        reached, price = spend
        self.sessions += reached
        self.price += price


def _spend(summary, finished):
    """-> (whether the session reached the model, its list price). An unknown price counts as RESERVE."""
    result = summary["result"] or {}
    price = result.get("total_cost_usd")
    known = type(price) in (int, float) and math.isfinite(price) and price >= 0
    if known and price == 0 and not summary["turns"] and not usage.has_token_usage(result):
        return False, 0.0
    return True, float(price) if known and finished else max(RESERVE, price if known else 0.0)


# ---------------------------------------------------------------- sessions on disk

def _observe(stream, labels):
    summary = usage.parse_file(stream) if stream.is_file() else usage.parse([])
    result = summary["result"]
    text = summary["final_text"] or ""
    api_error = bool(result) and result.get("is_error") is True and (
        result.get("terminal_reason") == "api_error" or str(result.get("result")).startswith("API Error"))
    verdicts, problems = judge.validate(text, labels)
    finished = bool(result) and not api_error
    return {"summary": summary, "finished": finished, "spend": _spend(summary, finished),
            "limited": summary["spend_limit"], "markup": judge.has_markup(text), "verdicts": len(verdicts),
            "problems": problems + (["the session failed"] if (result or {}).get("is_error") else [])
            + (["a tool was used"] if summary["tool_uses"] else [])}


def _outcome(seen, stop):
    if (stop or "").startswith("cap:"):
        return "stopped"
    if seen["limited"]:
        return "account-limit"
    if seen["finished"]:
        return "complete"
    return "account-limit" if stop == "account-limit" else "lost"


class Proof:
    def __init__(self, repo, p, bench_root, history, max_sessions, max_price, *, release_authority=None,
                 subscription=None, packet_root=None):
        self.repo, self.p, self.round_id = Path(repo), p, p["round"]
        self.limits = max_sessions, max_price
        self.folder = self.repo / seal.round_path(self.round_id)
        if (self.folder / seal.MANIFEST).exists():
            raise ProofError(f"round {self.round_id} is already sealed")
        self._check_inputs_committed()
        _check_amendment_registration(self.repo, p)
        self.texts = judge.load_texts(self.folder, p["judge"])
        self.text_digests = {name: runtime.digest(self.folder / name) for name in seal.JUDGE_TEXTS}
        self.packets = load_packets(repo, self.round_id, p["tickets"])
        self.order = Order(self.packets)
        self.amendment = registered_amendment(p, self.order)
        self.prompts = rebuild(repo, packet_root or bench_root, self.packets)
        self.root = Path(bench_root) / "judge-proof" / f"{self.round_id}-on-{self.packets['source_round']}"
        self.captures = self.root / "captures"
        self.batch = driver.Batch(repo=repo, round_id=self.round_id, bench_root=bench_root, history=history, prereg=p,
                                  truth={}, release_authority=release_authority, subscription=subscription)
        plain = {k: v for k, v in p["judge"].items() if k not in ("system_text", "reply_text")}
        self.control_batch = driver.Batch(repo=repo, round_id=self.round_id, bench_root=bench_root, history=history,
                                          prereg=dict(p, judge=plain), truth={}, control=self.batch.control,
                                          release_authority=release_authority, subscription=subscription)

    def _check_inputs_committed(self):
        driver.validate_order(self.p)
        try:
            seal.require_sealed(self.repo, seal.SHARED_DIR)
            for name in ("preregistration.json", *seal.JUDGE_TEXTS, PACKETS):
                gitutil.committed_clean(self.repo, f"{seal.round_path(self.round_id)}/{name}")
        except gitutil.NotCommitted as error:
            raise ProofError(str(error)) from None

    def prompt(self, slot):
        return self.prompts[slot.packet] + (self.texts.block if slot.request == "repaired" else "")

    # ------------------------------------------------------------ reading

    def authority(self):
        path = self.root / "authority.json"
        if not path.exists() and not path.is_symlink():
            if self.captures.exists():
                raise ProofError("captures exist without their authority receipt")
            return None
        saved = runtime.read(path)
        if {k: saved.get(k) for k in self.identity} != self.identity:
            raise ProofError("the recorded sessions belong to other sources, packets or settings")
        return saved

    @property
    def identity(self):
        return {"round": self.round_id, "cli_version": self.p["cli_version"], "judge": {
                    k: self.p["judge"][k] for k in ("model", "effort")}, "policy": self.p["tool_policy"],
                "packets": {name: row["sha256"] for name, row in self.packets["packets"].items()}}

    def sessions(self, authority):
        """-> [(session row, spend)] in slot order, each read again from its stream."""
        if authority is None:
            return []
        known = {p.name for p in self.captures.iterdir()} if self.captures.is_dir() else set()
        if unknown := sorted(known - set(self.order.slots)):
            raise ProofError("unknown capture: " + ", ".join(unknown))
        rows = []
        for name in (n for n in self.order.slots if n in known):
            attempts = [d for d in (self.captures / name).iterdir() if not d.name.startswith(".starting-")]
            for n in range(1, len(attempts) + 1):
                rows.append(self._read(self.order.slots[name], n, runtime.token(authority)))
        return rows

    def _read(self, slot, n, token):
        directory = self.captures / slot.name / f"attempt-{n}"
        saved = runtime.read(directory / "attempt.json")
        where = f"{slot.name} attempt {n}"
        if slot.request == "repaired" and saved.get("texts") != self.text_digests:
            raise ProofError(f"{where}: the judge texts differ from those of the recorded session")
        if (saved.get("n") != n or saved.get("authority") != token or seal._epoch(saved.get("started_at")) is None
                or saved.get("prompt_sha256") != _sha(self.prompt(slot))):
            raise ProofError(f"{where}: the receipt differs from the proof")
        stream = directory / "stream.jsonl"
        seen = self.observe(slot, stream)
        outcome = _outcome(seen, saved.get("stop"))
        digest = runtime.digest(stream) if stream.is_file() else None
        if saved.get("outcome") != "started" and (outcome, digest) != (saved.get("outcome"), saved.get("stream_sha256")):
            raise ProofError(f"{where}: the receipt differs from its stream")
        if outcome == "complete":
            driver._check_init(self.batch, "void", seen["summary"]["init"], model=self.p["judge"]["model"])
        failed = bool(seen["problems"]) or (saved.get("stop") is None and saved.get("returncode") not in (0, None))
        row = {"slot": slot.name, "request": slot.request, "packet": slot.packet, "attempt": n, "outcome": outcome,
               "started_at": saved["started_at"], "ended_at": saved.get("ended_at"),
               "prompt_sha256": saved["prompt_sha256"], "stream_sha256": digest, "markup": seen["markup"],
               "verdicts": seen["verdicts"], "valid": outcome == "complete" and not failed}
        if slot.request == "repaired":
            row["texts"] = saved["texts"]
        return row, seen["spend"]

    def observe(self, slot, stream):
        return _observe(stream, _labels(self.packets["packets"][slot.packet]))

    def ledger(self, read):
        out = Ledger(*self.limits)
        for _, spend in read:
            out.add(spend)
        return out

    def state(self, read):
        state = assess([row for row, _ in read], self.order, release=self.batch.release_round, amendment=self.amendment)
        if state.todo and not self.batch.release_round and not self.ledger(read).room():
            return dataclasses.replace(state, step="a limit of the proof leaves no room for another session", todo=())
        return state

    # ------------------------------------------------------------ running

    def run(self, log):
        """Run the proof to its next stop. -> the last State; raises Paused at an account limit."""
        b = self.batch
        if b.release_round:
            driver.release_gate(b)
            if self.limits != (b.release_authority.limits.proof_sessions, float(b.release_authority.limits.proof)):
                raise ProofError("proof limits differ from the shared spend authority")
            for name in ("release_binding", "spend_ledger", "claude", "devscout"):
                setattr(self.control_batch, name, getattr(b, name))
        else:
            b.claude = self.control_batch.claude = driver.resolve_claude(b)
            if (version := driver.cli_version(b.claude)) != self.p["cli_version"]:
                raise ProofError(f"CLI version {version} differs from the registered {self.p['cli_version']}")
        if not b.release_round:
            driver.credential_name(b.base_env)
        b.guard(self.root / "work")
        with runtime.lock(self.root):
            binding = dict(self.identity, runtime=str(self.root.resolve()), cli=str(Path(b.claude).resolve()),
                           cli_sha256=runtime.digest(b.claude))
            saved = self.authority()
            if b.release_round:
                binding["release"] = b.release_binding
                b.spend_ledger.open(create=saved is None)
            if saved is None:
                runtime.write(self.root / "authority.json", binding)
            elif saved != binding:
                raise ProofError("the recorded sessions belong to another CLI or runtime")
            while (state := self.state(read := self.sessions(binding))).todo:
                if b.release_round:
                    self._attempt(state.todo[0], runtime.token(binding))
                else:
                    self._run_stage(state, self.ledger(read), runtime.token(binding), log)
                if b.control.spend_limited and self.state(self.sessions(binding)).todo:
                    raise driver.Paused("judge proof paused after an account limit; run the same command again "
                                        "when access is back")
            if state.passed:
                self._publish(state, [row for row, _ in read], binding)
            return state

    def _run_stage(self, state, ledger, token, log):
        lost, missed, turn = state.lost, False, threading.Condition()

        def start():
            """Wait until a limit has room or cannot get any. -> whether a session may start"""
            with turn:
                while True:
                    if self.batch.control.abort.is_set() or missed or lost > MAX_LOST:
                        return False
                    if ledger.room():
                        ledger.running += 1
                        return True
                    if not ledger.running:
                        return False
                    turn.wait(0.2)

        def settle(slot):
            nonlocal lost, missed
            while start():
                done = None
                try:
                    done = self._attempt(slot, token)
                finally:
                    with turn:
                        ledger.running -= 1
                        if done:
                            row, spend = done
                            ledger.add(spend)
                            missed |= is_miss(row)
                            lost += row["outcome"] == "lost" and not is_counted(row)
                        turn.notify_all()
                if done is None:
                    return
                log(f"{slot.name} attempt {row['attempt']}: {row['outcome']}, {row['verdicts']} verdicts, "
                    f"markup {'yes' if row['markup'] else 'no'}; {ledger.sessions} sessions and list price "
                    f"{ledger.price:.2f} so far")
                if is_counted(row) or row["outcome"] == "account-limit":
                    return

        pool = concurrent.futures.ThreadPoolExecutor(max_workers=WIDTH)
        try:
            for future in concurrent.futures.as_completed([pool.submit(settle, slot) for slot in state.todo]):
                future.result()
        except BaseException:
            self.batch.control.stop()
            raise
        finally:
            pool.shutdown(wait=True, cancel_futures=True)

    def _attempt(self, slot, token):
        repaired = slot.request == "repaired"
        b = self.batch if repaired else self.control_batch
        prompt = self.prompt(slot)
        folder = self.captures / slot.name
        admission = ("proof", slot.name, 1)
        with b.control.starts:
            if b.control.abort.is_set():
                return None
            if b.release_round:
                b.spend_ledger.room(*admission)
            n = 1 + sum(1 for d in folder.glob("attempt-*")) if folder.is_dir() else 1
            directory = folder / f"attempt-{n}"
            receipt = {"n": n, "started_at": driver.now_iso(), "outcome": "started", "authority": token,
                       "prompt_sha256": _sha(prompt)}
            if repaired:
                receipt["texts"] = self.text_digests
            driver._begin_attempt(directory, receipt)
        key = driver.opaque(b.seed, f"{slot.name}#{n}")
        work, sess = self.root / "work" / key, self.root / "sessions" / key
        shutil.rmtree(work, ignore_errors=True)
        work.mkdir(parents=True)
        settings = self.p["judge"]
        try:
            argv, env = driver._prepare_session(b, "void", sess, work, model=settings["model"], effort=settings["effort"],
                                                system=self.texts.system if repaired else None)
            res, summary = driver._session(b, argv, env, work, prompt, directory, self.p["caps"], judge=True,
                                           admission=admission)
        finally:
            driver._cleanup(work, sess)
        stop = res.get("stop")
        if stop in ("interrupted", "spend-limit") and b.control.spend_limited:
            stop = "account-limit"
        stream = directory / "stream.jsonl"
        (directory / "output.txt").write_text(summary["final_text"] or "", encoding="utf-8")
        driver._write_attempt(directory, dict(
            receipt, stop=stop, ended_at=driver.now_iso(), returncode=res.get("returncode"),
            outcome=_outcome(self.observe(slot, stream), stop),
            stream_sha256=runtime.digest(stream) if stream.is_file() else None))
        return self._read(slot, n, token)

    def _publish(self, state, rows, binding):
        receipt = {
            "schema": RECEIPT_SCHEMA, "round": self.round_id, "cli_version": self.p["cli_version"],
            "cli_sha256": binding["cli_sha256"], "model": self.p["judge"]["model"], "effort": self.p["judge"]["effort"],
            "sources": self.p["tool_policy"]["sources"], "judge_texts": self.text_digests,
            "packets": self.identity["packets"], "source_round": self.packets["source_round"],
            "control_packet": self.packets["control_packet"], "earlier_proofs": self.packets["earlier_proofs"],
            "lost": state.lost, "sessions": rows}
        if self.batch.release_round:
            receipt["registration_sha256"] = binding["release"]["registration_sha256"]
            receipt["auth"] = self.p["auth"]
        if self.amendment is not None:
            receipt[AMENDMENT] = self.amendment
        path = self.folder / RECEIPT
        if path.exists() or path.is_symlink():
            if seal.read_json(path) != receipt:
                raise ProofError(f"{RECEIPT} differs from the recorded sessions")
        else:
            path.write_text(json.dumps(receipt, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        check_receipt(self.repo, self.p)


# ---------------------------------------------------------------- the published receipt

ROW_FIELDS = {"slot", "request", "packet", "attempt", "outcome", "started_at", "ended_at", "prompt_sha256",
              "stream_sha256", "markup", "verdicts", "valid"}


def _row_ok(row, order, packets, texts):
    if not isinstance(row, dict) or not isinstance(row.get("slot"), str) or row["slot"] not in order.slots:
        return False
    slot = order.slots[row["slot"]]
    repaired = slot.request == "repaired"
    if set(row) != ROW_FIELDS | ({"texts"} if repaired else set()):
        return False
    started, ended, candidates = seal._epoch(row["started_at"]), row["ended_at"], order.candidates[slot.packet]
    complete = row["outcome"] == "complete"
    return (row["request"] == slot.request and row["packet"] == slot.packet and type(row["attempt"]) is int
            and row["outcome"] in OUTCOMES and started is not None
            and (ended is None or started <= (seal._epoch(ended) or 0))
            and type(row["markup"]) is bool and type(row["valid"]) is bool
            and type(row["verdicts"]) is int and 0 <= row["verdicts"] <= candidates
            and (not row["valid"] or (complete and not row["markup"] and row["verdicts"] == candidates))
            and (seal.is_digest(row["stream_sha256"]) or (row["stream_sha256"] is None and not complete))
            and seal.is_digest(row["prompt_sha256"])
            and (row["prompt_sha256"] != packets[slot.packet]) == repaired
            and (not repaired or row["texts"] == texts))


def _in_order(rows, order, *, release=False):
    """Whether every session of a phase starts after the counted sessions of the phase before it."""
    settled = 0
    for phase in (*order.waves, order.repaired):
        names = {slot.name for slot in phase}
        part = [row for row in rows if row["slot"] in names]
        if any(seal._epoch(row["started_at"]) < settled for row in part):
            return False
        settled = max([settled, *(seal._epoch(row["ended_at"] or row["started_at"])
                                   for row in part if is_counted(row, release=release))])
    return True


def check_receipt(repo, p):
    """Refuse a receipt that is missing, misses the bar, or names anything other than what the round seals."""
    folder = Path(repo) / seal.round_path(p["round"])
    _check_amendment_registration(repo, p)
    receipt = seal.read_json(folder / RECEIPT)
    registered = load_packets(repo, p["round"], p["tickets"])
    order = Order(registered)
    amendment = registered_amendment(p, order)
    packets = {name: row["sha256"] for name, row in registered["packets"].items()}
    texts = {name: runtime.digest(folder / name) for name in seal.JUDGE_TEXTS}
    expected = {"schema": RECEIPT_SCHEMA, "round": p["round"], "cli_version": p["cli_version"],
                "model": p["judge"]["model"], "effort": p["judge"]["effort"], "sources": p["tool_policy"]["sources"],
                "judge_texts": texts, "packets": packets,
                **{k: registered[k] for k in ("source_round", "control_packet", "earlier_proofs")}}
    release = p["schema"] == seal.REGISTRATION_V3
    if release:
        expected["registration_sha256"] = runtime.digest(folder / "preregistration.json")
        expected["cli_sha256"] = p["cli_sha256"]
        expected["auth"] = p["auth"]
    if amendment is not None:
        expected[AMENDMENT] = amendment
    if set(receipt) != set(expected) | {"cli_sha256", "lost", "sessions"} or not seal.is_digest(receipt["cli_sha256"]):
        raise ProofError(f"{RECEIPT}: invalid receipt")
    if wrong := sorted(k for k, v in expected.items() if receipt[k] != v):
        raise ProofError(f"{RECEIPT} differs from what the round seals: " + ", ".join(wrong))
    if amendment is not None:
        registered_amendment(dict(p, **{AMENDMENT: receipt[AMENDMENT]}), order)
    rows = receipt["sessions"]
    if not isinstance(rows, list) or not all(_row_ok(row, order, packets, texts) for row in rows):
        raise ProofError(f"{RECEIPT}: invalid or contradictory session")
    attempts, prompts = {}, {}
    for row in rows:
        attempts.setdefault(row["slot"], []).append(row["attempt"])
        prompts.setdefault((row["request"], row["packet"]), set()).add(row["prompt_sha256"])
    state = assess(rows, order, release=release, amendment=amendment)
    if amendment is not None and any(
        seal._epoch(after["started_at"]) < seal._epoch(before["ended_at"] or before["started_at"])
        for before, after in zip(rows, rows[1:])
    ):
        raise ProofError(f"{RECEIPT}: amended sessions overlap or run out of order")
    if (any(n != list(range(1, len(n) + 1)) for n in attempts.values()) or any(len(v) != 1 for v in prompts.values())
            or not _in_order(rows, order, release=release)):
        raise ProofError(f"{RECEIPT}: the sessions do not belong to one proof")
    if not state.passed:
        raise ProofError(f"{RECEIPT} misses the bar: {state.step}")
    if receipt["lost"] != state.lost:
        raise ProofError(f"{RECEIPT}: the totals differ from the sessions")


def command(repo, p, bench_root, history, *, max_sessions, max_price, status=False,
            log=functools.partial(print, flush=True), release_authority=None, subscription=None, packet_root=None):
    proof = Proof(repo, p, bench_root, history, max_sessions, max_price, release_authority=release_authority,
                  subscription=subscription, packet_root=packet_root)
    state = proof.state(proof.sessions(proof.authority()))
    published = (proof.folder / RECEIPT).exists()
    if published:
        check_receipt(repo, p)
        if not state.passed:
            raise ProofError(f"{RECEIPT} exists, but the recorded sessions do not pass")
    log(state.line(proof.round_id))
    if not status and (state.todo or state.passed) and not published:
        state = proof.run(log)
        log(state.line(proof.round_id))
    return 0 if state.todo or state.passed else 1
