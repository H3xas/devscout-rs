import json
import re
import signal
import time
import unittest

from lanes import judge_proof
from lanes.tests.round_repo import ROUND, RoundRepo, sha


class RehearsalTests(unittest.TestCase):
    def open(self, **over):
        self.r = RoundRepo(**over)
        self.addCleanup(self.r.close)
        return self.r.prove_and_seal()

    def run_lanes(self, command, *more, code=0, **over):
        done = self.r.lanes(command, *more, **over)
        self.assertEqual(done.returncode, code, done.stdout + done.stderr)
        return done.stdout + done.stderr

    def line(self, code=0):
        return self.run_lanes("status", code=code, credential=False).splitlines()[0]

    def stop_when(self, command, ready):
        running = self.r.start(command)
        deadline = time.time() + 60
        while not ready() and running.poll() is None and time.time() < deadline:
            time.sleep(0.05)
        running.send_signal(signal.SIGINT)
        output, _ = running.communicate(timeout=60)
        self.assertNotEqual(running.returncode, 0, output)

    def lane_files(self):
        return sorted((self.r.results / "lanes").glob("*.json"))

    def finish(self):
        self.run_lanes("unblind")
        self.run_lanes("headline", "--bench-root", str(self.r.bench_root), "--doc", str(self.r.doc))
        self.run_lanes("headline", "--doc", str(self.r.doc), "--check", credential=False)

    def test_full_round_resumes_lanes_and_judges_and_publishes_one_headline(self):
        commit = self.open()
        self.assertEqual(self.line(), f"round {ROUND}: seal {commit[:12]} ok; 0/44 lanes final; 0/4 judge groups valid")
        self.assertFalse((self.r.bench_root / "rounds" / ROUND).exists())
        self.r.act({"G2-none": [None, "unclassifiable"], "G3-index": [None, None, "hang"], "judge-G2": ["markup"],
                    "judge-G3": ["hang"]})
        self.stop_when("batch", lambda: len(self.lane_files()) >= 12 and "G3-index.3" in self.r.calls())
        kept = {p.name: sha(p) for p in self.lane_files()}
        self.assertGreaterEqual(len(kept), 12)
        self.assertLess(len(kept), 44)
        self.assertIn(f"{len(kept)}/44 lanes final", self.line())
        self.run_lanes("judge-batch", code=2)
        batch = self.run_lanes("batch")
        self.assertIn(f"{len(kept)} lanes already final", batch)
        flags = re.search(r'"classifier_flags_by_arm": (\{.*?\})', batch, re.S)
        self.assertEqual(json.loads(flags[1]), {"index": 0, "none": 1, "void": 0})
        self.assertEqual(len(self.lane_files()), 44)
        self.assertEqual({n: h for n, h in kept.items() if sha(self.r.results / "lanes" / n) != h}, {})
        self.stop_when("judge-batch", lambda: "judge-G3.1" in self.r.calls())
        self.assertIn("44/44 lanes final; 2/4 judge groups valid", self.line())
        lanes_before = len([c for c in self.r.calls() if not c.startswith("judge-")])
        self.run_lanes("batch")
        self.run_lanes("judge-batch")
        self.assertEqual(len([c for c in self.r.calls() if not c.startswith("judge-")]), lanes_before)
        self.assertEqual([len(self.r.calls(f"judge-G{i}")) for i in range(1, 5)], [1, 2, 2, 1])
        self.assertIn("44/44 lanes final; 4/4 judge groups valid", self.line())
        self.assertEqual(self.r.call("judge-G1.1")["system"], "You are a grader with no tools.")
        self.assertTrue(self.r.call("judge-G1.1")["prompt"].endswith("\n## Reply\n\nReply with one line per label.\n"))
        self.assertIsNone(self.r.call("G1-void.1")["system"])
        self.finish()
        page = self.r.doc.read_text()
        self.assertIn("Lanes left out after a classifier error, by arm: `index` 0, `none` 1, `void` 0.", page)
        self.r.commit("publish the headline")
        edited = self.r.repo / "bench" / "lanes" / "headline.py"
        edited.write_text(edited.read_text() + "\n# later edit\n")
        self.r.commit("a later source edit")
        self.run_lanes("headline", "--doc", str(self.r.doc), "--check", credential=False)
        self.run_lanes("seal", "--check")
        self.run_lanes("headline", "--bench-root", str(self.r.bench_root), "--doc", str(self.r.doc), code=2)

    def test_stop_rule_finishes_the_lanes_and_starts_no_judge(self):
        self.open(runs=1, rule="stop")
        self.r.act({"G2-none": ["unclassifiable"]})
        self.assertIn('"completed": 12', self.run_lanes("batch", code=1))
        self.assertIn("classifier error", self.run_lanes("judge-batch", code=1))
        self.assertEqual(self.r.calls("judge-"), [])
        self.assertIn("12/12 lanes final", self.line(code=1))
        self.run_lanes("unblind", code=1)
        self.run_lanes("headline", "--bench-root", str(self.r.bench_root), "--doc", str(self.r.doc), code=1)

    def test_account_limit_pauses_smoke_lanes_and_judges_with_exit_three(self):
        self.open(runs=1)
        self.r.act({"smoke-index": ["limit"], "G1-index": ["limit"], "judge-G1": ["limit"]})
        self.assertIn("smoke paused", self.run_lanes("batch", code=3))
        self.assertIn("0/12 lanes final", self.line())
        self.run_lanes("batch", code=3)
        self.run_lanes("batch")
        self.run_lanes("judge-batch", code=3)
        self.run_lanes("judge-batch")
        lane = json.loads((self.r.results / "lanes" / "G1-index-1.json").read_text())
        self.assertEqual([a["outcome"] for a in lane["attempts"]], ["infrastructure", "completed"])
        self.finish()

    def test_used_up_judge_cap_leaves_the_round_incomplete(self):
        self.open(runs=1)
        self.run_lanes("batch")
        self.r.act({"judge-G4": ["markup", "markup", "mixed"]})
        self.run_lanes("judge-batch", code=1)
        self.assertEqual(len(self.r.calls("judge-G4")), 3)
        self.assertIn("3/4 judge groups valid", self.line(code=1))
        self.run_lanes("judge-batch", code=1)
        self.assertEqual(len(self.r.calls("judge-G4")), 3)
        self.run_lanes("unblind", code=2)

    def test_changed_captures_records_and_verdicts_refuse_the_headline(self):
        self.open(runs=1)
        self.run_lanes("batch")
        self.run_lanes("judge-batch")
        root = self.r.bench_root / "rounds" / ROUND
        saved = root / "judge" / "judge-outputs.json"
        receipt = root / "judge" / "G1" / "attempt-1" / "attempt.json"
        original = saved.read_text(), receipt.read_text()
        outputs = json.loads(original[0])
        outputs["G1"]["packet_sha256"] = "0" * 64
        saved.write_text(json.dumps(outputs))
        receipt.write_text(json.dumps(dict(outputs["G1"], n=1)))
        self.assertIn("packet", self.run_lanes("unblind", code=2))
        saved.write_text(original[0])
        receipt.write_text(original[1])
        self.finish()
        verdicts = self.r.results / "judge.json"
        text = verdicts.read_text()
        verdicts.write_text(text.replace('"partial"', '"correct"', 1))
        check = ("headline", "--doc", str(self.r.doc), "--check")
        self.run_lanes(*check, code=1)
        verdicts.write_text(text)
        self.run_lanes(*check)
        lane = self.lane_files()[0]
        text = lane.read_text()
        lane.write_text(text.replace(json.loads(text)["authority"], "0" * 64))
        self.run_lanes(*check, code=2)

    def test_round_needs_the_proof_the_seal_and_the_pinned_commit(self):
        self.r = RoundRepo(runs=1)
        self.addCleanup(self.r.close)
        for command in ("smoke", "batch", "judge-batch", "status", "unblind"):
            self.run_lanes(command, code=2)
        self.assertEqual(self.r.calls(), [])
        commit = self.r.prove_and_seal()
        self.run_lanes("status", "--seal", commit)
        self.run_lanes("status", "--seal", "0" * 40, code=2)
        self.run_lanes("batch", code=2, BENCH_CONTINUATION_FILE="/nonexistent")
        self.assertEqual(self.r.calls(), [])
        receipt = self.r.folder / judge_proof.RECEIPT
        receipt.write_text(receipt.read_text().replace('"cli_sha256": "', '"cli_sha256": "0', 1))
        self.run_lanes("batch", code=2)


if __name__ == "__main__":
    unittest.main()
