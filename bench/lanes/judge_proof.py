"""Paid proof of a round's judge request, on synthetic packets, before the round is sealed.

The control sends the request without the round's two judge texts, one session per packet, and once
more only if none failed. A control session fails when it returns tool-call markup and leaves a
candidate without a verdict. If no control session fails on packet set A, set B gets the same
control. The repaired request then runs three times per packet on the set whose control failed, and
all twelve outputs must be valid. After a miss the two texts may be reworded once, and the twelve
sessions run again in full.

Each session has one outcome:
  complete       the stream has a final result that is not an API error; counted
  stopped        a registered cap ended the session; counted, never valid
  account-limit  an account limit rejected the session or cut it off; kept, not counted
  lost           a closed terminal or a transport error left no final result; kept, not counted

The slot of a session that is not counted runs again. The eleventh lost session ends the proof. A lost
repaired session whose text already shows markup is counted as a miss. A lost control session is
never the required failure.

Outcomes are read from the captured streams, so a finished session counts even when its receipt was
not written. `assess` decides the next step from the session list alone; `lanes seal` runs it again
on the published receipt.
"""

import concurrent.futures
import dataclasses
import functools
import hashlib
import json
import re
import shutil
import threading
from pathlib import Path

import gitutil
from lanes import admission, driver, judge, runtime, seal, tickets, usage

PACKETS = "judge-proof-packets.json"
PACKETS_SCHEMA = "judge-proof-packets/1"
RECEIPT = seal.PROOF_RECEIPT
RECEIPT_SCHEMA = "judge-proof/1"
SETS = ("A", "B")
NAMES = tuple(f"{s}{i}" for s in SETS for i in range(1, 5))
CUTS = ("whole", "empty", "first-file", "last-file", "without-first-file", "without-last-file",
        "odd-hunks", "even-hunks", "first-half", "second-half")
LABELS = tuple(f"L{i:02d}" for i in range(1, len(CUTS) + 1))
MIN_BYTES, MAX_BYTES = 28216, 65093
CONTROLS, REPEATS, WIDTH, MAX_LOST = 2, 3, 4, 10
OUTCOMES = ("complete", "stopped", "account-limit", "lost")


class ProofError(driver.DriverError):
    pass


# ---------------------------------------------------------------- packets

def cut(fix_diff, name):
    """One candidate, made from whole files or whole hunks of the fix in their original order."""
    files = []
    for part in re.split(r"(?m)^(?=diff --git )", fix_diff):
        if part:
            head, *hunks = re.split(r"(?m)^(?=@@ )", part)
            files.append((head, hunks))
    count = sum(len(hunks) for _, hunks in files)
    by_file = {"whole": slice(None), "empty": slice(0), "first-file": slice(1), "last-file": slice(-1, None),
               "without-first-file": slice(1, None), "without-last-file": slice(-1)}
    if name in by_file:
        return "".join(head + "".join(hunks) for head, hunks in files[by_file[name]])
    keep = {"odd-hunks": lambda n: n % 2 == 1, "even-hunks": lambda n: n % 2 == 0,
            "first-half": lambda n: n <= count / 2, "second-half": lambda n: n > count / 2}[name]
    out, n = [], 0
    for head, hunks in files:
        kept = []
        for hunk in hunks:
            n += 1
            kept += [hunk] if keep(n) else []
        out += [head, *kept] if kept else []
    return "".join(out)


def _fix_diff(history, fix):
    sites = admission.change_sites(history, fix)
    if not sites["files"]:
        raise ProofError(f"{fix[:12]}: the fix changes no production file")
    return driver._git(history, "-c", "core.abbrev=12", "diff", "--no-color", "--no-ext-diff", "--no-renames",
                       sites["parent"], fix, "--", *(f":(literal){f}" for f in sites["files"])).decode("utf-8")


def render(repo, packets, history):
    """-> {packet name: text} in the production packet format, without a reply block."""
    prompt = (Path(repo) / seal.SHARED_DIR / "prompts" / "judge.md").read_text(encoding="utf-8")
    reports, diffs = {}, {}
    for name, row in packets["packets"].items():
        fix = _fix_diff(history, row["fix"])
        reports[name] = {"text": row["report"], "fix_diff": fix}
        diffs.update({f"{name}-{kind}": cut(fix, kind) for kind in CUTS})
    texts, _ = judge.build_packets(reports, diffs, prompt, packets["seed"])
    return texts


def load_packets(repo, round_id, sealed_tickets):
    data = seal.read_json(Path(repo) / seal.round_path(round_id) / PACKETS)
    cuts, rows = data.get("cuts"), data.get("packets")
    text = lambda value: isinstance(value, str) and bool(value.strip())
    if (set(data) != {"schema", "round", "corpus", "seed", "cuts", "packets"} or data["schema"] != PACKETS_SCHEMA
            or data["round"] != round_id or not text(data["corpus"]) or not text(data["seed"])
            or not isinstance(cuts, dict) or set(cuts) != set(CUTS) or not all(map(text, cuts.values()))
            or not isinstance(rows, dict) or set(rows) != set(NAMES)):
        raise ProofError(f"{PACKETS}: invalid packet list")
    for name, row in rows.items():
        if (not isinstance(row, dict) or set(row) != {"fix", "report", "sha256", "bytes"} or not text(row["report"])
                or not re.fullmatch(r"[0-9a-f]{40}", str(row["fix"])) or not seal.is_digest(row["sha256"])
                or type(row["bytes"]) is not int):
            raise ProofError(f"{PACKETS}: {name} needs a fix, a report, a digest and a size")
    fixes = {row["fix"] for row in rows.values()}
    sealed = {tickets.load_truth(Path(repo) / seal.SHARED_DIR / f"{t}-truth.json")["fix"] for t in sealed_tickets}
    if len(fixes) != len(rows) or fixes & sealed:
        raise ProofError(f"{PACKETS}: a fix is used twice or belongs to a sealed ticket")
    return data


def _verified_packets(repo, packets, history, texts):
    rendered = render(repo, packets, history)
    for name, row in packets["packets"].items():
        size = len(rendered[name].encode())
        if size < MIN_BYTES or size + len(texts.block.encode()) > MAX_BYTES:
            raise ProofError(f"packet {name}: {size} bytes is outside the recorded judge inputs")
        if size != row["bytes"] or _sha(rendered[name]) != row["sha256"]:
            raise ProofError(f"packet {name} differs from its registered digest")
    return rendered


def _sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


# ---------------------------------------------------------------- the decision

@dataclasses.dataclass(frozen=True)
class Slot:
    request: str
    packet: str
    run: int
    wording: int = 0

    @property
    def name(self):
        return "-".join([self.request, *([f"w{self.wording}"] if self.wording else []), self.packet, str(self.run)])


def _slots(request, packet_set, runs, wording=0):
    return [Slot(request, f"{packet_set}{i}", run, wording) for run in runs for i in range(1, 5)]


ALL_SLOTS = {slot.name: slot for s in SETS for slot in (
    _slots("control", s, range(1, CONTROLS + 1))
    + [x for w in (1, 2) for x in _slots("repaired", s, range(1, REPEATS + 1), w)])}


@dataclasses.dataclass(frozen=True)
class State:
    counted: int
    lost: int
    step: str
    todo: tuple = ()
    passed: bool = False
    control_set: str = None
    wording: int = 1

    def line(self, round_id):
        return (f"judge proof {round_id}: {self.counted} sessions counted; {self.step}"
                + (", reworded texts" if self.wording == 2 else ""))


def is_counted(row):
    return row["outcome"] in ("complete", "stopped") or (
        row["outcome"] == "lost" and row["request"] == "repaired" and row["markup"])


def control_failed(row):
    return row["markup"] and row["verdicts"] < len(LABELS)


def assess(sessions, wording=1):
    """-> the State after `sessions`. `wording` is 2 once the texts differ from those that missed."""
    counted = {}
    for row in sessions:
        if row["slot"] in counted:
            raise ProofError(f"{row['slot']}: a session follows the one that was counted")
        if is_counted(row):
            counted[row["slot"]] = row
    lost = sum(row["outcome"] == "lost" and not is_counted(row) for row in sessions)
    reached = set()

    def settle(slots):
        reached.update(slot.name for slot in slots)
        return tuple(slot for slot in slots if slot.name not in counted)

    def state(step, **more):
        if stray := sorted({row["slot"] for row in sessions} - reached):
            raise ProofError("sessions outside the order of the proof: " + ", ".join(stray))
        if lost > MAX_LOST:
            step, more = f"more than {MAX_LOST} lost sessions", {**more, "todo": (), "passed": False}
        return State(len(counted), lost, step, **more)

    failed_set = None
    for packet_set in SETS:
        for run in range(1, CONTROLS + 1):
            slots = _slots("control", packet_set, [run])
            if todo := settle(slots):
                return state(f"next control, set {packet_set}", todo=todo)
            if any(control_failed(counted[slot.name]) for slot in slots):
                failed_set = packet_set
                break
        if failed_set:
            break
    if failed_set is None:
        return state("no control session failed on either packet set")
    for attempt in (1, 2):
        slots = _slots("repaired", failed_set, range(1, REPEATS + 1), attempt)
        now = {"control_set": failed_set, "wording": attempt}
        if todo := settle(slots):
            return state(f"next repaired request, set {failed_set}", todo=todo, **now)
        if all(counted[slot.name]["valid"] for slot in slots):
            return state("passed", passed=True, **now)
        if wording == attempt:
            break
    return state("the repaired request missed its bar" + (" twice" if attempt == 2 else ""), **now)


# ---------------------------------------------------------------- sessions on disk

def _observe(stream):
    summary = usage.parse_file(stream) if stream.is_file() else usage.parse([])
    result = summary["result"]
    text = summary["final_text"] or ""
    api_error = bool(result) and result.get("is_error") is True and (
        result.get("terminal_reason") == "api_error" or str(result.get("result")).startswith("API Error"))
    verdicts, problems = judge.validate(text, LABELS)
    return {"summary": summary, "text": text, "finished": bool(result) and not api_error,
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
    def __init__(self, repo, p, bench_root, history):
        self.repo, self.p, self.round_id = Path(repo), p, p["round"]
        self.folder = self.repo / seal.round_path(self.round_id)
        if (self.folder / seal.MANIFEST).exists():
            raise ProofError(f"round {self.round_id} is already sealed")
        self._check_inputs_committed()
        self.texts = judge.load_texts(self.folder, p["judge"])
        self.text_digests = {name: runtime.digest(self.folder / name) for name in seal.JUDGE_TEXTS}
        self.packets = load_packets(repo, self.round_id, p["tickets"])
        self.prompts = _verified_packets(repo, self.packets, history, self.texts)
        self.root = Path(bench_root) / "judge-proof" / self.round_id
        self.captures = self.root / "captures"
        self.batch = driver.Batch(repo=repo, round_id=self.round_id, bench_root=bench_root, history=history, prereg=p,
                                  truth={})
        plain = {k: v for k, v in p["judge"].items() if k not in ("system_text", "reply_text")}
        self.control_batch = driver.Batch(repo=repo, round_id=self.round_id, bench_root=bench_root, history=history,
                                          prereg=dict(p, judge=plain), truth={}, control=self.batch.control)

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
        """-> the session rows in slot order, each read again from its stream."""
        if authority is None:
            return []
        known = {p.name for p in self.captures.iterdir()} if self.captures.is_dir() else set()
        if unknown := sorted(known - set(ALL_SLOTS)):
            raise ProofError("unknown capture: " + ", ".join(unknown))
        rows = []
        for name in (n for n in ALL_SLOTS if n in known):
            attempts = [d for d in (self.captures / name).iterdir() if not d.name.startswith(".starting-")]
            for n in range(1, len(attempts) + 1):
                rows.append(self._row(ALL_SLOTS[name], n, runtime.token(authority)))
        return rows

    def _row(self, slot, n, token):
        directory = self.captures / slot.name / f"attempt-{n}"
        saved = runtime.read(directory / "attempt.json")
        where = f"{slot.name} attempt {n}"
        if (saved.get("n") != n or saved.get("authority") != token or seal._epoch(saved.get("started_at")) is None
                or not seal.is_digest(saved.get("prompt_sha256"))):
            raise ProofError(f"{where}: the receipt differs from the proof")
        stream = directory / "stream.jsonl"
        seen = _observe(stream)
        outcome = _outcome(seen, saved.get("stop"))
        digest = runtime.digest(stream) if stream.is_file() else None
        if saved.get("outcome") != "started" and (outcome != saved.get("outcome") or digest != saved.get("stream_sha256")):
            raise ProofError(f"{where}: the receipt differs from its stream")
        if outcome == "complete":
            driver._check_init(self.batch, "void", seen["summary"]["init"], model=self.p["judge"]["model"])
        failed = bool(seen["problems"]) or (saved.get("stop") is None and saved.get("returncode") not in (0, None))
        row = {"slot": slot.name, "request": slot.request, "packet": slot.packet, "attempt": n, "outcome": outcome,
               "started_at": saved["started_at"], "ended_at": saved.get("ended_at"),
               "prompt_sha256": saved["prompt_sha256"], "stream_sha256": digest, "markup": seen["markup"],
               "verdicts": seen["verdicts"], "valid": outcome == "complete" and not failed}
        if slot.request == "repaired":
            row["texts"] = saved.get("texts")
            if not _is_texts(row["texts"]):
                raise ProofError(f"{where}: the receipt names no judge texts")
        if (slot.request == "control" or row["texts"] == self.text_digests) and row["prompt_sha256"] != _sha(self.prompt(slot)):
            raise ProofError(f"{where}: the receipt names another packet")
        return row

    def state(self, rows):
        """The State, once the texts in the round folder fit the sessions that used them."""
        used = {w: [r["texts"] for r in rows if ALL_SLOTS[r["slot"]].wording == w] for w in (1, 2)}
        first = used[1][0] if used[1] else self.text_digests
        wording = 1 if first == self.text_digests else 2
        if (any(t != first for t in used[1]) or any(t != self.text_digests for t in used[2])
                or (used[2] and wording == 1)):
            raise ProofError("the judge texts differ from those of the recorded sessions")
        state = assess(rows, wording)
        if wording == 2 and state.wording == 1 and state.control_set:
            raise ProofError("the judge texts changed before their sessions finished or after they passed")
        return state

    # ------------------------------------------------------------ running

    def run(self, log):
        """Run the proof to its next stop. -> the last State; raises Paused at an account limit."""
        b = self.batch
        driver.credential_name(b.base_env)
        b.claude = self.control_batch.claude = driver.resolve_claude(b)
        if (version := driver.cli_version(b.claude)) != self.p["cli_version"]:
            raise ProofError(f"CLI version {version} differs from the registered {self.p['cli_version']}")
        b.guard(self.root / "work")
        with runtime.lock(self.root):
            binding = dict(self.identity, runtime=str(self.root.resolve()), cli=str(Path(b.claude).resolve()),
                           cli_sha256=runtime.digest(b.claude))
            saved = self.authority()
            if saved is None:
                runtime.write(self.root / "authority.json", binding)
            elif saved != binding:
                raise ProofError("the recorded sessions belong to another CLI or runtime")
            while (state := self.state(self.sessions(binding))).todo:
                self._run_stage(state, runtime.token(binding), log)
                if b.control.spend_limited:
                    raise driver.Paused("judge proof paused after an account limit; run the same command again "
                                        "when access is back")
            if state.passed:
                self._publish(state, self.sessions(binding), binding)
            return state

    def _run_stage(self, state, token, log):
        lost, guard = [state.lost], threading.Lock()

        def settle(slot):
            while not self.batch.control.abort.is_set():
                with guard:
                    if lost[0] > MAX_LOST:
                        return
                row = self._attempt(slot, token)
                if row is None:
                    return
                log(f"{slot.name} attempt {row['attempt']}: {row['outcome']}, {row['verdicts']} verdicts, "
                    f"markup {'yes' if row['markup'] else 'no'}")
                if is_counted(row) or row["outcome"] == "account-limit":
                    return
                with guard:
                    lost[0] += 1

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
        with b.control.starts:
            if b.control.abort.is_set():
                return None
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
            res, summary = driver._session(b, argv, env, work, prompt, directory, self.p["caps"], judge=True)
        finally:
            driver._cleanup(work, sess)
        stop = res.get("stop")
        if stop in ("interrupted", "spend-limit") and b.control.spend_limited:
            stop = "account-limit"
        stream = directory / "stream.jsonl"
        (directory / "output.txt").write_text(summary["final_text"] or "", encoding="utf-8")
        driver._write_attempt(directory, dict(
            receipt, stop=stop, ended_at=driver.now_iso(), returncode=res.get("returncode"),
            outcome=_outcome(_observe(stream), stop),
            stream_sha256=runtime.digest(stream) if stream.is_file() else None))
        return self._row(slot, n, token)

    def _publish(self, state, rows, binding):
        receipt = {
            "schema": RECEIPT_SCHEMA, "round": self.round_id, "cli_version": self.p["cli_version"],
            "cli_sha256": binding["cli_sha256"], "model": self.p["judge"]["model"], "effort": self.p["judge"]["effort"],
            "sources": self.p["tool_policy"]["sources"], "judge_texts": self.text_digests,
            "packets": self.identity["packets"], "control_set": state.control_set, "wording": state.wording,
            "lost": state.lost, "sessions": rows}
        path = self.folder / RECEIPT
        if path.exists() or path.is_symlink():
            if seal.read_json(path) != receipt:
                raise ProofError(f"{RECEIPT} differs from the recorded sessions")
        else:
            path.write_text(json.dumps(receipt, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        check_receipt(self.repo, self.p)


# ---------------------------------------------------------------- the published receipt

def _is_texts(value):
    return isinstance(value, dict) and set(value) == set(seal.JUDGE_TEXTS) and all(map(seal.is_digest, value.values()))


ROW_FIELDS = {"slot", "request", "packet", "attempt", "outcome", "started_at", "ended_at", "prompt_sha256",
              "stream_sha256", "markup", "verdicts", "valid"}


def _row_ok(row, packets):
    if not isinstance(row, dict) or not isinstance(row.get("slot"), str) or row["slot"] not in ALL_SLOTS:
        return False
    slot = ALL_SLOTS[row["slot"]]
    repaired = slot.request == "repaired"
    if set(row) != ROW_FIELDS | ({"texts"} if repaired else set()):
        return False
    started, ended = seal._epoch(row["started_at"]), row["ended_at"]
    complete = row["outcome"] == "complete"
    return (row["request"] == slot.request and row["packet"] == slot.packet and type(row["attempt"]) is int
            and row["outcome"] in OUTCOMES and started is not None
            and (ended is None or started <= (seal._epoch(ended) or 0))
            and type(row["markup"]) is bool and type(row["valid"]) is bool
            and type(row["verdicts"]) is int and 0 <= row["verdicts"] <= len(LABELS)
            and (not row["valid"] or (complete and not row["markup"] and row["verdicts"] == len(LABELS)))
            and (seal.is_digest(row["stream_sha256"]) or (row["stream_sha256"] is None and not complete))
            and seal.is_digest(row["prompt_sha256"])
            and (row["prompt_sha256"] != packets[slot.packet] if repaired else row["prompt_sha256"] == packets[slot.packet])
            and (not repaired or _is_texts(row["texts"])))


def check_receipt(repo, p):
    """Refuse a receipt that is missing, misses the bar, or names anything other than what the round seals."""
    folder = Path(repo) / seal.round_path(p["round"])
    receipt = seal.read_json(folder / RECEIPT)
    packets = {k: v["sha256"] for k, v in load_packets(repo, p["round"], p["tickets"])["packets"].items()}
    texts = {name: runtime.digest(folder / name) for name in seal.JUDGE_TEXTS}
    expected = {"schema": RECEIPT_SCHEMA, "round": p["round"], "cli_version": p["cli_version"],
                "model": p["judge"]["model"], "effort": p["judge"]["effort"], "sources": p["tool_policy"]["sources"],
                "judge_texts": texts, "packets": packets}
    fields = set(expected) | {"cli_sha256", "control_set", "wording", "lost", "sessions"}
    if set(receipt) != fields or not seal.is_digest(receipt["cli_sha256"]):
        raise ProofError(f"{RECEIPT}: invalid receipt")
    if wrong := sorted(k for k, v in expected.items() if receipt[k] != v):
        raise ProofError(f"{RECEIPT} differs from what the round seals: " + ", ".join(wrong))
    rows = receipt["sessions"]
    if not isinstance(rows, list) or not all(_row_ok(row, packets) for row in rows):
        raise ProofError(f"{RECEIPT}: invalid or contradictory session")
    attempts, prompts, wordings = {}, {}, {}
    for row in rows:
        slot = ALL_SLOTS[row["slot"]]
        attempts.setdefault(slot.name, []).append(row["attempt"])
        if slot.wording:
            prompts.setdefault((slot.wording, slot.packet), set()).add(row["prompt_sha256"])
            wordings.setdefault(slot.wording, set()).add(json.dumps(row["texts"], sort_keys=True))
    state = assess(rows, wording=2 if 2 in wordings else 1)
    final = json.dumps(texts, sort_keys=True)
    if (any(n != list(range(1, len(n) + 1)) for n in attempts.values()) or any(len(v) != 1 for v in prompts.values())
            or any(len(v) != 1 for v in wordings.values()) or wordings.get(state.wording) != {final}
            or (state.wording == 2 and wordings[1] == {final})):
        raise ProofError(f"{RECEIPT}: the sessions do not belong to one proof")
    if not state.passed:
        raise ProofError(f"{RECEIPT} misses the bar: {state.step}")
    if any(receipt[k] != getattr(state, k) for k in ("control_set", "wording", "lost")):
        raise ProofError(f"{RECEIPT}: the totals differ from the sessions")


def command(repo, p, bench_root, history, *, status=False, log=functools.partial(print, flush=True)):
    proof = Proof(repo, p, bench_root, history)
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
