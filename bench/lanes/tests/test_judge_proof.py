import copy
import json
import signal
import time
import unittest

from lanes import judge_proof, seal
from lanes.tests.round_repo import ROUND, RoundRepo, git

PASSED = {"control-": 4, "repaired-": 12}


class CutTests(unittest.TestCase):
    def setUp(self):
        self.fix = "".join(
            f"diff --git a/{n}.cs b/{n}.cs\n--- a/{n}.cs\n+++ b/{n}.cs\n"
            + "".join(f"@@ -{i} +{i} @@\n-{n}{i}\n+{n}{i}!\n" for i in (1, 2)) for n in "abc")

    def test_judge_proof_cuts_are_mechanical_parts_of_the_fix(self):
        cuts = {name: judge_proof.cut(self.fix, name) for name in judge_proof.CUTS}
        self.assertEqual(len(cuts), 10)
        self.assertEqual(cuts["whole"], self.fix)
        self.assertEqual(cuts["empty"], "")
        self.assertEqual(len(set(cuts.values())), 10)
        self.assertEqual(cuts["first-file"] + cuts["without-first-file"], self.fix)
        self.assertEqual(cuts["without-last-file"] + cuts["last-file"], self.fix)
        for name, text in cuts.items():
            with self.subTest(name=name):
                self.assertLessEqual(set(text.splitlines()), set(self.fix.splitlines()))
        self.assertNotIn("+a2!", cuts["odd-hunks"])
        self.assertIn("+a2!", cuts["even-hunks"])


class JudgeProofTests(unittest.TestCase):
    def setUp(self):
        self.r = RoundRepo(runs=1)
        self.addCleanup(self.r.close)

    def line(self, *more):
        status = self.r.lanes("judge-proof", "--status", credential=False)
        return status.returncode, status.stdout.strip().splitlines()[-1] if status.stdout.strip() else status.stderr

    def receipt(self):
        return json.loads((self.r.folder / judge_proof.RECEIPT).read_text())

    def prove(self, code=0):
        done = self.r.lanes("judge-proof")
        self.assertEqual(done.returncode, code, done.stdout + done.stderr)
        return done.stdout + done.stderr

    def captures(self):
        return self.r.bench_root / "judge-proof" / ROUND / "captures"

    def test_judge_proof_status_needs_no_credential_and_writes_nothing(self):
        self.assertEqual(self.line(), (0, f"judge proof {ROUND}: 0 sessions counted; next control, set A"))
        self.assertEqual(list(self.r.bench_root.iterdir()), [])
        self.assertEqual(self.r.calls(), [])
        refused = self.r.lanes("judge-proof", credential=False)
        self.assertEqual(refused.returncode, 2)
        self.assertIn("no credential", refused.stderr)
        self.assertEqual(self.r.calls(), [])

    def test_judge_proof_passes_after_one_control_failure_and_twelve_valid_sessions(self):
        self.r.act({"control-A1": ["verdicts"], "control-A2": ["verdicts"], "control-A4": ["verdicts"]})
        self.prove()
        for prefix, count in PASSED.items():
            self.assertEqual(len(self.r.calls(prefix)), count)
        self.assertEqual(len(self.r.calls("repaired-A3")), 3)
        old, new = self.r.call("control-A3.1"), self.r.call("repaired-A3.1")
        self.assertIsNone(old["system"])
        self.assertEqual(new["system"], "You are a grader with no tools.")
        self.assertEqual(new["prompt"], old["prompt"] + "\n## Reply\n\nReply with one line per label.\n")
        receipt = self.receipt()
        self.assertEqual(receipt["control_set"], "A")
        self.assertEqual(len(receipt["sessions"]), 16)
        self.assertNotIn(str(self.r.base), json.dumps(receipt))
        self.assertEqual(self.line(), (0, f"judge proof {ROUND}: 16 sessions counted; passed"))
        self.r.act({})
        self.prove()
        self.assertEqual(self.r.calls(), [])
        self.assertFalse((self.r.bench_root / "rounds").exists())

    def test_judge_proof_control_repeats_then_moves_to_the_second_set(self):
        healthy = {f"control-A{i}": ["verdicts", "verdicts"] for i in range(1, 5)}
        self.r.act(dict(healthy, **{"control-B2": ["verdicts", "verdicts"]}))
        self.prove()
        self.assertEqual(len(self.r.calls("control-A")), 8)
        self.assertEqual(len(self.r.calls("control-B")), 4)
        self.assertEqual(len(self.r.calls("repaired-B")), 12)
        self.assertEqual(self.receipt()["control_set"], "B")

    def test_judge_proof_without_a_control_failure_stops(self):
        self.r.act({f"control-{name}": ["verdicts", "malformed"] for name in judge_proof.NAMES})
        self.assertIn("no control session failed", self.prove(1))
        self.assertEqual(len(self.r.calls("control-")), 16)
        self.assertEqual(self.r.calls("repaired-"), [])
        self.assertFalse((self.r.folder / judge_proof.RECEIPT).exists())
        self.prove(1)
        self.assertEqual(len(self.r.calls("control-")), 16)

    def reword(self, text):
        (self.r.folder / "judge-reply.md").write_text(text)
        self.r.commit("reword")

    def test_judge_proof_allows_one_rewording_with_twelve_new_sessions(self):
        self.r.act({"repaired-A2": [None, "mixed"]})
        self.prove(1)
        self.assertEqual(len(self.r.calls("repaired-")), 12)
        code, line = self.line()
        self.assertEqual(code, 1)
        self.assertIn("16 sessions counted; the repaired request missed its bar", line)
        self.reword("## Reply\n\nOne line per label, nothing else.\n")
        self.assertEqual(self.line(),
                         (0, f"judge proof {ROUND}: 16 sessions counted; next repaired request, set A, reworded texts"))
        self.prove()
        self.assertEqual(len(self.r.calls("control-")), 4)
        self.assertEqual(len(self.r.calls("repaired-")), 24)
        self.assertEqual(len(self.receipt()["sessions"]), 28)

    def test_judge_proof_second_miss_is_final(self):
        self.r.act({"repaired-A1": ["markup", None, None, "markup"]})
        self.prove(1)
        self.reword("## Reply\n\nSecond wording.\n")
        self.assertIn("missed its bar twice", self.prove(1))
        self.reword("## Reply\n\nThird wording.\n")
        self.assertEqual(self.r.lanes("judge-proof").returncode, 2)
        self.assertEqual(len(self.r.calls("repaired-")), 24)

    def test_judge_proof_account_limit_pauses_and_resumes_outside_the_count(self):
        self.r.act({"control-A1": ["limit"], "repaired-A1": ["limit"]})
        self.assertIn("paused", self.prove(3))
        first = self.line()[1]
        self.assertIn("next control, set A", first)
        self.prove(3)
        self.assertIn("next repaired request, set A", self.line()[1])
        self.prove()
        sessions = self.receipt()["sessions"]
        outcomes = [s["outcome"] for s in sessions]
        self.assertGreaterEqual(outcomes.count("account-limit"), 2)
        self.assertEqual(outcomes.count("complete"), 16)
        self.assertEqual([s["outcome"] for s in sessions if s["slot"] == "control-A1-1"], ["account-limit", "complete"])

    def test_judge_proof_lost_sessions_run_again_and_the_eleventh_stops(self):
        self.r.act({"control-A1": ["transport", "cut-markup"], "repaired-A4": ["cut"]})
        self.prove()
        sessions = self.receipt()["sessions"]
        self.assertEqual([s["outcome"] for s in sessions if s["slot"] == "control-A1-1"], ["lost", "lost", "complete"])
        self.assertEqual(self.receipt()["lost"], 3)

    def test_judge_proof_eleventh_lost_session_is_final(self):
        self.r.act({"control-A1": ["cut"] * 12})
        self.assertIn("lost sessions", self.prove(1))
        self.assertEqual(len(self.r.calls("control-A1")), 11)
        self.prove(1)
        self.assertEqual(len(self.r.calls("control-A1")), 11)

    def test_judge_proof_cut_off_repaired_session_with_markup_counts_as_a_miss(self):
        self.r.act({"repaired-A1": ["cut-markup"]})
        self.prove(1)
        self.assertEqual(len(self.r.calls("repaired-")), 12)
        self.assertIn("missed its bar", self.line()[1])

    def test_judge_proof_interrupt_keeps_finished_sessions(self):
        self.r.act({"control-A1": ["hang"]})
        running = self.r.start("judge-proof")
        deadline = time.time() + 30
        while len(list(self.captures().glob("control-*/attempt-1/output.txt"))) < 3 and time.time() < deadline:
            time.sleep(0.1)
        running.send_signal(signal.SIGINT)
        running.communicate(timeout=30)
        self.assertNotEqual(running.returncode, 0)
        self.assertIn("3 sessions counted; next control, set A", self.line()[1])
        self.prove()
        self.assertEqual(self.receipt()["lost"], 1)

    def test_judge_proof_finished_stream_counts_without_its_receipt(self):
        self.r.act({"control-A2": ["transport"] * 12})
        self.prove(1)
        done = self.captures() / "control-A1-1" / "attempt-1"
        saved = json.loads((done / "attempt.json").read_text())
        started = {k: saved[k] for k in ("n", "started_at", "authority", "prompt_sha256")}
        (done / "attempt.json").write_text(json.dumps(dict(started, outcome="started")))
        (done / "output.txt").unlink()
        self.assertIn("3 sessions counted", self.line()[1])

    def test_judge_proof_refuses_changed_inputs_before_a_session(self):
        judge_module = self.r.repo / "bench/lanes/judge.py"
        cases = {
            "source": lambda: judge_module.write_text(judge_module.read_text() + "\n"),
            "packet digest": lambda: self.edit(lambda p: p["packets"]["A1"].update(sha256="0" * 64)),
            "packet size": lambda: self.edit(lambda p: p["packets"]["A1"].update(report="Report for A1." + "x" * 60000)),
            "sealed fix": lambda: self.edit(lambda p: p["packets"]["B4"].update(fix="f" * 40)),
            "missing report": lambda: self.edit(lambda p: p["packets"]["A2"].pop("report")),
            "empty text": lambda: (self.r.folder / "judge-system.md").write_text("\n"),
            "missing text": lambda: (self.r.folder / "judge-reply.md").unlink(),
            "repeated key": lambda: (self.r.folder / judge_proof.PACKETS).write_text('{"schema": 1, "schema": 2}'),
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
        self.assertEqual(list(self.r.bench_root.iterdir()), [])

    def edit(self, change):
        packets = copy.deepcopy(self.r.packets)
        change(packets)
        self.r.write(self.r.folder / judge_proof.PACKETS, packets)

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

        def drop_last(r):
            r["sessions"].pop()

        def invalid(r):
            r["sessions"][-1].update(valid=False, verdicts=9)

        def contradictory(r):
            r["sessions"][-1].update(verdicts=0)

        def no_failure(r):
            for s in r["sessions"]:
                if s["request"] == "control":
                    s.update(markup=False, verdicts=10, valid=True)

        def relabel(r):
            r["sessions"][0]["outcome"] = "fine"

        cases = {
            "short": drop_last, "invalid session": invalid, "contradictory": contradictory, "control": no_failure,
            "unknown outcome": relabel, "other round": lambda r: r.update(round="2030-01-03-9.9.9"),
            "cli": lambda r: r.update(cli_version="9.9.8"), "model": lambda r: r.update(model="other"),
            "source": lambda r: r["sources"].update({"bench/lanes/judge.py": "0" * 64}),
            "text": lambda r: r["judge_texts"].update({"judge-reply.md": "0" * 64}),
            "packet": lambda r: r["packets"].update(A1="0" * 64), "extra": lambda r: r.update(note="x"),
            "lost": lambda r: r.update(lost=1), "prompt": lambda r: r["sessions"][0].update(prompt_sha256="0" * 64),
        }
        for name, change in cases.items():
            with self.subTest(name=name):
                changed = copy.deepcopy(good)
                change(changed)
                self.r.write(self.r.folder / judge_proof.RECEIPT, changed)
                refused = self.r.lanes("seal", "--date", "2030-01-02")
                self.assertEqual(refused.returncode, 2, refused.stdout)
                self.assertFalse((self.r.folder / seal.MANIFEST).exists())
        self.r.write(self.r.folder / judge_proof.RECEIPT, good)
        self.assertEqual(self.r.lanes("seal", "--date", "2030-01-02").returncode, 0)
        self.r.commit("seal")
        self.assertEqual(self.r.lanes("seal", "--check").returncode, 0)


if __name__ == "__main__":
    unittest.main()
