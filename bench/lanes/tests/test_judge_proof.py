import copy
import contextlib
import io
import json
import shutil
import signal
import tempfile
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from lanes import __main__ as cli, judge_proof, runtime, seal
from lanes.tests.round_repo import CANDIDATES, ROUND, SOURCE, RoundRepo, git

NEXT_CONTROL = f"next control, packet G4 of round {SOURCE}"
NEXT_REPAIRED = "next repaired request"


class JudgeProofTests(unittest.TestCase):
    def setUp(self):
        self.r = RoundRepo(runs=1)
        self.addCleanup(self.r.close)

    def line(self, *more):
        status = self.r.lanes("judge-proof", "--status", *more, credential=False)
        return status.returncode, status.stdout.strip().splitlines()[-1] if status.stdout.strip() else status.stderr

    def text(self, counted, step):
        return f"judge proof {ROUND}: {counted} sessions counted; {step}"

    def receipt(self):
        return json.loads((self.r.folder / judge_proof.RECEIPT).read_text())

    def prove(self, code=0, *more):
        done = self.r.lanes("judge-proof", *more)
        self.assertEqual(done.returncode, code, done.stdout + done.stderr)
        return done.stdout + done.stderr

    def captures(self):
        return self.r.bench_root / "judge-proof" / f"{ROUND}-on-{SOURCE}" / "captures"

    def edit(self, change):
        packets = copy.deepcopy(self.r.packets)
        change(packets)
        self.r.write(self.r.folder / judge_proof.PACKETS, packets)

    # ------------------------------------------------------------ order and bar

    def test_judge_proof_status_needs_no_credential_and_writes_nothing(self):
        self.assertEqual(self.line(), (0, self.text(0, NEXT_CONTROL)))
        self.assertEqual(self.r.retained(), [])
        refused = self.r.lanes("judge-proof", credential=False)
        self.assertEqual(refused.returncode, 2)
        self.assertIn("no credential", refused.stderr)
        self.assertEqual(self.r.calls(), [])

    def test_judge_proof_passes_after_one_control_failure_and_twelve_valid_sessions(self):
        self.r.act({"control-G4": ["verdicts", "verdicts", "markup", "verdicts"]})
        self.prove()
        self.assertEqual(self.r.calls("control-"), [f"control-G4.{n}" for n in range(1, 5)])
        self.assertEqual({g: len(self.r.calls(f"repaired-{g}")) for g in ("G1", "G2", "G3", "G4")},
                         {"G1": 2, "G2": 2, "G3": 2, "G4": 6})
        old, new = self.r.call("control-G4.1"), self.r.call("repaired-G4.1")
        self.assertIsNone(old["system"])
        self.assertEqual(new["system"], "You are a grader with no tools.")
        self.assertEqual(new["prompt"], old["prompt"] + "\n## Reply\n\nReply with one line per label.\n")
        receipt = self.receipt()
        self.assertEqual((receipt["source_round"], receipt["control_packet"]), (SOURCE, "G4"))
        self.assertEqual(receipt["earlier_proofs"], self.r.packets["earlier_proofs"])
        self.assertEqual(len(receipt["sessions"]), 16)
        for word in (str(self.r.base), "stand-in reason", "price", "usd"):
            self.assertNotIn(word, json.dumps(receipt))
        self.assertEqual(self.line(), (0, self.text(16, "passed")))
        self.r.act({})
        self.prove()
        self.assertEqual(self.r.calls(), [])
        self.assertFalse((self.r.bench_root / "rounds" / ROUND).exists())

    def test_judge_proof_control_repeats_once(self):
        self.r.act({"control-G4": ["verdicts"] * 4})
        self.prove()
        self.assertEqual(len(self.r.calls("control-")), 8)
        self.assertEqual(len(self.receipt()["sessions"]), 20)

    def test_judge_proof_without_a_control_failure_stops(self):
        self.r.act({"control-G4": ["verdicts", "malformed"] * 4})
        self.assertIn("no control session failed on packet G4", self.prove(1))
        self.assertEqual(len(self.r.calls("control-")), 8)
        self.assertEqual(self.r.calls("repaired-"), [])
        self.assertFalse((self.r.folder / judge_proof.RECEIPT).exists())
        self.prove(1)
        self.assertEqual(len(self.r.calls("control-")), 8)

    def test_judge_proof_first_invalid_repaired_session_starts_no_other(self):
        for action in ("markup", "mixed", "malformed"):
            with self.subTest(action=action):
                shutil.rmtree(self.captures().parent, ignore_errors=True)
                self.r.act({"repaired-G4": [action] * 4})
                self.assertIn("the repaired request missed its bar", self.prove(1))
                self.assertLessEqual(len(self.r.calls("repaired-")), judge_proof.WIDTH)
                before = self.r.calls()
                code, line = self.line()
                self.assertEqual(code, 1)
                self.assertIn("the repaired request missed its bar", line)
                self.prove(1)
                self.assertEqual(self.r.calls(), before)
        self.assertFalse((self.r.folder / judge_proof.RECEIPT).exists())

    def test_judge_proof_late_miss_is_final_too(self):
        self.r.act({"repaired-G3": [None, "markup"]})
        self.assertIn("missed its bar", self.prove(1))
        self.assertEqual(self.line()[0], 1)

    def test_judge_proof_running_sessions_finish_after_a_miss(self):
        self.r.act({"repaired-G4": ["markup", "slow", "slow", "slow"]})
        self.prove(1)
        self.assertEqual(len(self.r.calls("repaired-")), 4)
        self.assertEqual(self.line(), (1, self.text(8, "the repaired request missed its bar")))

    def test_judge_proof_texts_may_not_change_after_their_first_session(self):
        self.r.act({"repaired-G4": ["markup"] * 4})
        self.prove(1)
        (self.r.folder / "judge-reply.md").write_text("## Reply\n\nOne line per label, nothing else.\n")
        self.r.commit("reword")
        code, text = self.line()
        self.assertEqual(code, 2)
        self.assertIn("judge texts", text)

    # ------------------------------------------------------------ interruptions

    def test_judge_proof_account_limit_pauses_and_resumes_outside_the_count(self):
        self.r.act({"control-G4": ["limit"], "repaired-G1": ["limit"]})
        self.assertIn("paused", self.prove(3))
        self.assertIn(NEXT_CONTROL, self.line()[1])
        self.prove(3)
        self.assertIn(NEXT_REPAIRED, self.line()[1])
        self.prove()
        outcomes = [s["outcome"] for s in self.receipt()["sessions"]]
        self.assertGreaterEqual(outcomes.count("account-limit"), 2)
        self.assertEqual(outcomes.count("complete"), 16)

    def test_judge_proof_miss_beside_an_account_limit_is_a_miss(self):
        self.r.act({"repaired-G4": ["markup", "late-limit"]})
        self.assertIn("the repaired request missed its bar", self.prove(1))

    def test_judge_proof_lost_sessions_run_again_and_are_counted_apart(self):
        self.r.act({"control-G4": ["transport", "cut-markup"], "repaired-G1": ["cut"]})
        self.prove()
        sessions = self.receipt()["sessions"]
        self.assertEqual([s["outcome"] for s in sessions].count("lost"), 3)
        self.assertEqual(self.receipt()["lost"], 3)
        self.assertEqual([s["outcome"] for s in sessions].count("complete"), 16)

    def test_judge_proof_eleventh_lost_session_is_final(self):
        self.r.act({"control-G4": ["cut"] * 30})
        self.assertIn("lost sessions", self.prove(1))
        calls = len(self.r.calls("control-"))
        self.assertGreaterEqual(calls, 11)
        self.prove(1)
        self.assertEqual(len(self.r.calls("control-")), calls)

    def test_judge_proof_cut_off_repaired_session_with_markup_counts_as_a_miss(self):
        self.r.act({"repaired-G4": ["cut-markup"]})
        self.prove(1)
        self.assertIn("missed its bar", self.line()[1])

    def test_judge_proof_interrupt_keeps_finished_sessions(self):
        self.r.act({"control-G4": [None, None, None, "hang"]})
        running = self.r.start("judge-proof")
        deadline = time.time() + 30
        while len(list(self.captures().glob("control-*/attempt-1/output.txt"))) < 3 and time.time() < deadline:
            time.sleep(0.1)
        running.send_signal(signal.SIGINT)
        running.communicate(timeout=30)
        self.assertNotEqual(running.returncode, 0)
        self.assertIn(self.text(3, NEXT_CONTROL), self.line()[1])
        self.prove()
        self.assertEqual(self.receipt()["lost"], 1)

    def test_judge_proof_finished_stream_counts_without_its_receipt(self):
        self.r.act({"control-G4": ["verdicts"] * 8})
        self.prove(1)
        done = self.captures() / "control-G4-1" / "attempt-1"
        saved = json.loads((done / "attempt.json").read_text())
        started = {k: saved[k] for k in ("n", "started_at", "authority", "prompt_sha256")}
        (done / "attempt.json").write_text(json.dumps(dict(started, outcome="started")))
        (done / "output.txt").unlink()
        self.assertIn("8 sessions counted", self.line()[1])

    # ------------------------------------------------------------ limits

    def test_judge_proof_limits_are_required_and_positive(self):
        for more in (("--max-sessions", "0"), ("--max-sessions", "x"), ("--max-price", "0"), ("--max-price", "nan"),
                     ("--max-price", "inf"), ("--max-price", "-1")):
            with self.subTest(more=more):
                self.assertEqual(self.r.lanes("judge-proof", "--status", *more).returncode, 2)
        bare = [a for a in self.r.arguments("judge-proof") if a not in ("--max-price", "200")]
        self.assertEqual(self.r.run(bare).returncode, 2)
        self.assertEqual(self.r.calls(), [])

    def test_judge_proof_session_limit_counts_every_session_that_reached_the_model(self):
        self.r.act({"control-G4": ["cut", "cut"]})
        self.assertIn("a limit of the proof leaves no room", self.prove(1, "--max-sessions", "10"))
        self.assertEqual(len(self.r.calls()), 10)
        self.assertEqual(self.line("--max-sessions", "10"),
                         (1, self.text(8, "a limit of the proof leaves no room for another session")))
        self.prove(1, "--max-sessions", "10")
        self.assertEqual(len(self.r.calls()), 10)
        self.prove(0, "--max-sessions", "18")
        self.assertEqual(len(self.r.calls()), 18)

    def test_judge_proof_session_refused_before_the_model_fills_no_limit(self):
        self.r.act({"control-G4": ["limit", "transport"]})
        self.prove(3, "--max-sessions", "19")
        for _ in range(3):
            if self.r.lanes("judge-proof", "--max-sessions", "19").returncode == 0:
                break
        self.assertEqual(self.line("--max-sessions", "19"), (0, self.text(16, "passed")))

    def test_judge_proof_price_limit_reserves_the_running_sessions(self):
        self.r.act({"control-G4": ["markup@2", "markup@2", "markup@2", "markup@2"],
                    **{f"repaired-{g}": ["verdicts@2"] * 6 for g in ("G1", "G2", "G3", "G4")}})
        # Four controls cost 8. At 14.5 two reserves of 3 fit at 8, and none at 12.
        self.assertIn("a limit of the proof leaves no room", self.prove(1, "--max-price", "14.5"))
        self.assertEqual(len(self.r.calls("repaired-")), 2)
        self.prove(1, "--max-price", "14.5")
        self.assertEqual(len(self.r.calls("repaired-")), 2)
        self.prove(0, "--max-price", "40")
        self.assertEqual(len(self.r.calls("repaired-")), 12)

    def test_judge_proof_first_session_needs_room(self):
        self.assertEqual(self.line("--max-price", "2.99")[0], 1)
        self.prove(1, "--max-price", "2.99")
        self.assertEqual(self.r.calls(), [])

    def test_judge_proof_unknown_price_counts_as_the_reserve(self):
        self.r.act({"control-G4": ["cut"] + ["markup@0.5"] * 5,
                    **{f"repaired-{g}": ["verdicts@0.5"] * 6 for g in ("G1", "G2", "G3", "G4")}})
        # One lost session at 3, four controls and twelve repaired sessions at 0.5: 11 in all.
        self.prove(1, "--max-price", "13")
        self.prove(0, "--max-price", "13.6")

    # ------------------------------------------------------------ refusals

    def test_judge_proof_refuses_changed_inputs_before_a_session(self):
        judge_module = self.r.repo / "bench/lanes/judge.py"
        results = self.r.repo / "bench/results" / SOURCE
        packets = self.r.folder / judge_proof.PACKETS
        cases = {
            "source": lambda: judge_module.write_text(judge_module.read_text() + "\n"),
            "packet digest": lambda: self.edit(lambda p: p["packets"]["G1"].update(sha256="0" * 64)),
            "packet size": lambda: self.edit(lambda p: p["packets"]["G1"].update(bytes=1)),
            "candidates": lambda: self.edit(lambda p: p["packets"]["G1"].update(candidates=9)),
            "missing packet": lambda: self.edit(lambda p: p["packets"].pop("G2")),
            "other control packet": lambda: self.edit(lambda p: p.update(control_packet="G9")),
            "no earlier proofs": lambda: self.edit(lambda p: p.pop("earlier_proofs")),
            "earlier proof without a commit": lambda: self.edit(lambda p: p["earlier_proofs"][0].update(commit="x")),
            "own round": lambda: self.edit(lambda p: p.update(source_round=ROUND)),
            "outside round": lambda: self.edit(lambda p: p.update(source_round="../x")),
            "verdicts not published": lambda: (results / "judge.json").unlink(),
            "empty text": lambda: (self.r.folder / "judge-system.md").write_text("\n"),
            "missing text": lambda: (self.r.folder / "judge-reply.md").unlink(),
            "repeated key": lambda: packets.write_text('{"schema": 1, "schema": 2}'),
            "not an object": lambda: packets.write_text("[]"),
        }
        for name, change in cases.items():
            for commit in (False, True):
                with self.subTest(name=name, commit=commit):
                    change()
                    if commit:
                        self.r.commit(name)
                    for more in ((), ("--status",)):
                        refused = self.r.lanes("judge-proof", *more)
                        self.assertEqual(refused.returncode, 2, refused.stdout + refused.stderr)
                        self.assertTrue(refused.stderr.startswith("lanes judge-proof: "), refused.stderr)
                    self.assertEqual(self.r.calls(), [])
                    git(self.r.repo, "checkout", "-q", "-f", "HEAD~1" if commit else "HEAD", "--", ".")
                    if commit:
                        self.r.commit("restore")
        self.assertEqual(self.r.retained(), [])

    def test_judge_proof_refuses_a_changed_or_missing_capture_of_the_source_round(self):
        diff = seal.round_root(self.r.bench_root, SOURCE) / "lanes/G4-none-1/attempt-1/diff.patch"
        diff.write_text(diff.read_text() + "+more\n")
        self.assertEqual(self.line()[0], 2)
        diff.unlink()
        self.assertEqual(self.line()[0], 2)
        self.assertEqual(self.r.lanes("judge-proof").returncode, 2)
        self.assertEqual(self.r.calls(), [])

    def test_judge_proof_leaves_the_captures_of_an_earlier_proof_alone(self):
        earlier = self.r.bench_root / "judge-proof" / ROUND / "captures" / "control-A1-1"
        earlier.mkdir(parents=True, mode=0o700)
        (earlier / "stream.jsonl").write_text("kept\n")
        self.assertEqual(self.line(), (0, self.text(0, NEXT_CONTROL)))
        self.prove()
        self.assertEqual([p.name for p in earlier.iterdir()], ["stream.jsonl"])
        self.assertEqual((earlier / "stream.jsonl").read_text(), "kept\n")

    def test_judge_proof_refuses_a_continuation_and_a_sealed_round(self):
        refused = self.r.lanes("judge-proof", BENCH_CONTINUATION_COMMIT="a" * 40)
        self.assertEqual(refused.returncode, 2)
        self.assertIn("BENCH_CONTINUATION_COMMIT", refused.stderr)
        self.r.prove_and_seal()
        self.assertIn("already sealed", self.r.lanes("judge-proof", "--status").stderr)

    def test_judge_proof_receipt_is_required_and_recomputed_by_the_seal(self):
        refused = self.r.lanes("seal", "--date", "2030-01-02")
        self.assertEqual(refused.returncode, 2)
        self.prove()
        good = self.receipt()

        def invalid(r):
            r["sessions"][-1].update(valid=False, verdicts=CANDIDATES - 1)

        def no_failure(r):
            for s in r["sessions"]:
                if s["request"] == "control":
                    s.update(markup=False, verdicts=CANDIDATES, valid=True)

        def timed(request, **times):
            return lambda r: [s.update(times) for s in r["sessions"] if s["request"] == request]

        early = {"started_at": "2020-01-01T00:00:00Z", "ended_at": "2020-01-01T00:00:01Z"}
        cases = {
            "repaired before the control": timed("repaired", **early),
            "control after the repaired": timed("control", ended_at="2099-01-01T00:00:00Z"),
            "short": lambda r: r["sessions"].pop(), "invalid session": invalid,
            "contradictory": lambda r: r["sessions"][-1].update(verdicts=0), "control": no_failure,
            "unknown outcome": lambda r: r["sessions"][0].update(outcome="fine"),
            "other round": lambda r: r.update(round="2030-01-03-9.9.9"),
            "other source": lambda r: r.update(source_round="2030-01-03-9.9.9"),
            "other control": lambda r: r.update(control_packet="G1"),
            "earlier proof left out": lambda r: r.update(earlier_proofs=[]),
            "cli": lambda r: r.update(cli_version="9.9.8"), "model": lambda r: r.update(model="other"),
            "source": lambda r: r["sources"].update({"bench/lanes/judge.py": "0" * 64}),
            "text": lambda r: r["judge_texts"].update({"judge-reply.md": "0" * 64}),
            "packet": lambda r: r["packets"].update(G1="0" * 64), "extra": lambda r: r.update(note="x"),
            "lost": lambda r: r.update(lost=1), "prompt": lambda r: r["sessions"][0].update(prompt_sha256="0" * 64),
            "repeated session": lambda r: r["sessions"].append(copy.deepcopy(r["sessions"][-1])),
            "other texts in a session": lambda r: r["sessions"][-1]["texts"].update({"judge-reply.md": "0" * 64}),
        }
        for name, change in cases.items():
            with self.subTest(name=name):
                changed = copy.deepcopy(good)
                change(changed)
                self.r.write(self.r.folder / judge_proof.RECEIPT, changed)
                refused = self.r.lanes("seal", "--date", "2030-01-02")
                self.assertEqual(refused.returncode, 2, refused.stdout)
                self.assertNotIn("Traceback", refused.stderr)
                self.assertFalse((self.r.folder / seal.MANIFEST).exists())
        self.r.write(self.r.folder / judge_proof.RECEIPT, good)
        self.assertEqual(self.r.lanes("seal", "--date", "2030-01-02").returncode, 0)
        self.r.commit("seal")
        shutil.rmtree(self.r.bench_root)
        self.assertEqual(self.r.lanes("seal", "--check").returncode, 0)


class AmendedProofTests(unittest.TestCase):
    def setUp(self):
        self.source = Path(__file__).resolve().parents[3]
        self.round = judge_proof.AMENDED_ROUND
        self.p = seal.registration(self.source, self.round)
        self.registration_bytes = (self.source / seal.round_path(self.round) / "preregistration.json").read_bytes()
        if seal.CORRECTION in self.p:
            self.registration_bytes = seal._blob(self.source, self.p[seal.CORRECTION]["seal"],
                                                f"{seal.round_path(self.round)}/preregistration.json")
            self.p = json.loads(self.registration_bytes)
        self.packets = judge_proof.load_packets(self.source, self.round, self.p["tickets"])
        self.order = judge_proof.Order(self.packets)
        self.amendment = judge_proof.registered_amendment(self.p, self.order)
        stamp = {"started_at": "2026-12-21T04:30:00Z", "ended_at": None}
        self.controls = [dict(row, **stamp, request="control", packet="G4", outcome="complete",
                              valid=True, markup=False, verdicts=10) for row in self.amendment["controls"]]
        folder = self.source / seal.round_path(self.round)
        self.texts = {name: runtime.digest(folder / name) for name in seal.JUDGE_TEXTS}
        self.repaired = [dict(stamp, slot=slot.name, packet=slot.packet, request="repaired", attempt=1,
                              stream_sha256=f"{i:064x}", prompt_sha256="f" * 64, outcome="complete",
                              markup=False, valid=True, verdicts=self.order.candidates[slot.packet], texts=self.texts)
                         for i, slot in enumerate(self.order.repaired, 1)]

    def assess(self, rows):
        return judge_proof.assess(rows, self.order, release=True, amendment=self.amendment)

    def test_exact_controls_keep_the_original_stop_and_open_only_the_first_repaired_slot(self):
        original = judge_proof.assess(self.controls, self.order, release=True)
        self.assertEqual(original.line(self.round), f"judge proof {self.round}: {self.amendment['original_result']}")
        self.assertFalse(original.passed or original.todo)
        amended = self.assess(self.controls)
        self.assertEqual((amended.counted, [slot.name for slot in amended.todo]), (8, ["repaired-G4-1"]))
        for rows in (self.controls[:-1], list(reversed(self.controls)), self.controls[:1] + self.controls,
                     [dict(self.controls[0], attempt=2), *self.controls[1:]],
                     [dict(self.controls[0], prompt_sha256="a" * 64), *self.controls[1:]],
                     [dict(self.controls[0], stream_sha256="a" * 64), *self.controls[1:]],
                     [dict(self.controls[0], valid=False), *self.controls[1:]]):
            with self.subTest(rows=len(rows)), self.assertRaises(judge_proof.ProofError):
                self.assess(rows)

    def test_bad_amendment_cannot_select_another_rule(self):
        p = dict(self.p)
        p.pop(judge_proof.AMENDMENT)
        self.assertIsNone(judge_proof.registered_amendment(p, self.order))
        for value in (None, {}, dict(self.amendment, original_exit=True), dict(self.amendment, cli_version="2.1.339"),
                      dict(self.amendment, controls=list(reversed(self.amendment["controls"])))):
            with self.subTest(value=type(value)), self.assertRaises(judge_proof.ProofError):
                judge_proof.registered_amendment(dict(p, proof_bar_amendment=value), self.order)
        with self.assertRaises(judge_proof.ProofError):
            judge_proof.registered_amendment(dict(self.p, round="2026-12-18-0.8.0"), self.order)

    def test_pause_miss_and_exact_repaired_order(self):
        paused = dict(self.repaired[0], valid=False, outcome="account-limit")
        prefix = self.controls + [paused]
        self.assertEqual((self.assess(prefix).counted, self.assess(prefix).todo[0].name), (8, "repaired-G4-1"))
        passed = self.assess(prefix + [dict(self.repaired[0], attempt=2), *self.repaired[1:]])
        self.assertTrue(passed.passed)
        self.assertEqual(passed.counted, 20)
        for outcome in ("complete", "stopped", "lost"):
            miss = dict(self.repaired[0], valid=False, outcome=outcome)
            stopped = self.assess(self.controls + [miss])
            self.assertEqual(stopped.counted, 9)
            self.assertFalse(stopped.passed or stopped.todo)
            with self.assertRaises(judge_proof.ProofError):
                self.assess(self.controls + [miss, self.repaired[1]])
        with self.assertRaises(judge_proof.ProofError):
            self.assess(self.controls + self.repaired[1:])
        with self.assertRaises(judge_proof.ProofError):
            self.assess(self.controls + [dict(self.repaired[0], request="control")])

    def test_amended_receipt_is_required_at_seal(self):
        repo = Path(self.enterContext(tempfile.TemporaryDirectory()))
        folder = repo / seal.round_path(self.round)
        shutil.copytree(self.source / seal.round_path(self.round), folder,
                        ignore=shutil.ignore_patterns(seal.MANIFEST, seal.PROOF_RECEIPT))
        (folder / "preregistration.json").write_bytes(self.registration_bytes)
        shutil.copytree(self.source / seal.SHARED_DIR, repo / seal.SHARED_DIR)
        git(repo, "init", "-q")
        git(repo, "config", "user.name", "Fixture")
        git(repo, "config", "user.email", "fixture@example.invalid")
        git(repo, "add", ".")
        git(repo, "commit", "-qm", "Register fixture")
        proof = judge_proof.Proof.__new__(judge_proof.Proof)
        proof.repo, proof.folder, proof.p, proof.round_id = repo, folder, self.p, self.round
        proof.packets, proof.text_digests, proof.amendment = self.packets, self.texts, self.amendment
        proof.batch = SimpleNamespace(release_round=True)
        binding = {"cli_sha256": self.p["cli_sha256"], "release": {
            "registration_sha256": runtime.digest(folder / "preregistration.json")}}
        rows = self.controls + self.repaired
        args = SimpleNamespace(round=self.round, check=False, date="2026-12-21")
        self.enterContext(patch.multiple(cli, REPO=repo, SEAL_DIR=repo / seal.SHARED_DIR))
        self.enterContext(patch.object(cli, "prereg", return_value=self.p))
        self.enterContext(patch.object(cli.driver, "resolve_tree", return_value=self.p["tree"]["commit"]))
        with self.assertRaises((OSError, seal.SealError)):
            cli.cmd_seal(args)
        proof._publish(self.assess(rows), rows, binding)
        path = folder / judge_proof.RECEIPT
        good = seal.read_json(path)
        self.assertEqual(good[judge_proof.AMENDMENT], self.amendment)
        legacy = dict(good)
        legacy.pop(judge_proof.AMENDMENT)
        forged = [dict(rows[0], stream_sha256="9" * 64), *rows[1:]]
        for receipt in (legacy, dict(good, sessions=rows[:-1]), dict(good, sessions=forged),
                        dict(good, sessions=[*rows[:-1], dict(rows[-1], valid=False)]),
                        dict(good, proof_bar_amendment=dict(self.amendment, original_exit=True))):
            RoundRepo.write(path, receipt)
            with self.assertRaises(judge_proof.ProofError):
                cli.cmd_seal(args)
            self.assertFalse((folder / seal.MANIFEST).exists())
        RoundRepo.write(path, good)
        git(repo, "add", ".")
        git(repo, "commit", "-qm", "Record passing fixture")
        with contextlib.redirect_stdout(io.StringIO()):
            cli.cmd_seal(args)
            args.check = True
            self.assertEqual(cli.cmd_seal(args), 0)


if __name__ == "__main__":
    unittest.main()
