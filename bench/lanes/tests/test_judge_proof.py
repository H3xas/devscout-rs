import copy
import json
import shutil
import signal
import time
import unittest

from lanes import judge_proof, seal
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


if __name__ == "__main__":
    unittest.main()
