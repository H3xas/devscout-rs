import contextlib
import io
import json
import os
import re
import signal
import time
import unittest
from unittest.mock import patch

import benchmark_host
from lanes import __main__ as cli, driver, judge_proof, runtime, seal, spend
from lanes.tests.round_repo import CLI, ROUND, RoundRepo, git, sha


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


class ReleaseRehearsalTests(unittest.TestCase):
    def setUp(self):
        self.r = RoundRepo(rule="stop")
        self.addCleanup(self.r.close)
        (self.r.repo / "src").mkdir()
        (self.r.repo / "src" / "example").write_text("fixture")
        for name in seal.BUILD_INPUTS[1:]:
            (self.r.repo / name).write_text("fixture")
        commit = self.r.commit("prepare a fixture release")
        ref = "refs/heads/release/9.9.9"
        git(self.r.repo, "update-ref", ref, commit)
        inputs = {path: git(self.r.repo, "rev-parse", f"{commit}:{path}").strip() for path in seal.BUILD_INPUTS}
        builds = self.r.bench_root / "releases" / commit
        builds.mkdir(parents=True)
        self.binary = builds / "devscout"
        self.binary.write_text('#!/bin/sh\nif [ "$1" = "--version" ]; then echo "devscout 9.9.9"; fi\n')
        self.binary.chmod(0o700)
        self.build_receipt = builds / "build.json"
        self.r.write(self.build_receipt, {
            "schema": "agent-outcome-build/1", "commit": commit, "version": "9.9.9",
            "inputs": inputs, "sha256": sha(self.binary), "binary": str(self.binary)})
        self.pinned = self.r.bench_root / "toolchain" / CLI / "claude.app" / "Contents" / "MacOS" / "claude"
        self.pinned.parent.mkdir(parents=True)
        stand_in = (self.r.bin / "claude").read_text().replace(
            "here = Path(__file__).resolve().parent", f"here = Path({str(self.r.bin)!r})")
        self.pinned.write_text(stand_in)
        self.pinned.chmod(0o700)
        self.r.register(schema=seal.REGISTRATION_V3, parallel=1, attempts_max=2, auth=seal.SUBSCRIPTION,
                        cli_sha256=sha(self.pinned), build_sources=seal.build_sources(self.r.repo),
                        judge=dict(self.r.registration()["judge"], attempts_max=2),
                        tree={"ref": ref, "commit": commit, "inputs": inputs, "binary_sha256": sha(self.binary)})
        (self.r.folder / "preregistration.md").write_text("# Fixture predictions\n")
        self.r.commit("register the fixture release round")
        self.lease = benchmark_host.acquire(path=self.r.base / "host" / "lock")
        self.addCleanup(benchmark_host.release, self.lease)
        self.authority = spend.Authority(self.lease, spend.Limits("12.00", "28.00", "40.00", "2.00", "4.00", 20))
        self.subscription = driver.subscription_status(self.pinned, "inert-fixture-value")

    def command(self, name, *more, code=0, admitted=True):
        if name == "judge-proof":
            more = ("--max-sessions", "20", "--max-price", "12.00", *more)
        args = self.r.arguments(name, *more)[3:]
        if "--devscout" in args:
            args[args.index("--devscout") + 1] = str(self.binary)
        captured = io.StringIO()
        with patch.multiple(cli, REPO=self.r.repo, SEAL_DIR=self.r.repo / seal.SHARED_DIR), patch.dict(
                os.environ, self.r.environment(credential=False), clear=True), contextlib.redirect_stdout(captured), (
                contextlib.redirect_stderr(captured)):
            result = cli.main(args, release_authority=self.authority if admitted else None,
                              subscription=self.subscription if admitted else None)
        self.assertEqual(result, code, captured.getvalue())
        return captured.getvalue()

    def test_release_round_serial_resume_uses_one_proof_and_spend_authority(self):
        self.command("judge-proof", "--status")
        self.command("judge-proof", admitted=False, code=2)
        self.command("seal", "--date", "2030-01-02", code=2)
        self.assertEqual(self.r.calls(), [])
        self.r.act({"control-G4": ["limit"], "smoke-none": ["limit"], "G1-index": ["limit@0.07"],
                    "judge-G1": ["limit", "markup"]})
        self.command("judge-proof", code=3)
        self.assertIn("16 sessions counted; passed", self.command("judge-proof"))
        proof_calls = len(self.r.calls())
        self.command("judge-proof")
        self.assertEqual(len(self.r.calls()), proof_calls)
        self.assertIn("commit the passing proof", self.command("seal", "--date", "2030-01-02", code=2))
        self.r.commit("record the fixture proof")
        self.command("seal", "--date", "2030-01-02")
        committed = self.r.commit("seal the fixture round")
        while time.time() < int(git(self.r.repo, "show", "-s", "--format=%ct", committed)) + 1:
            time.sleep(0.05)
        self.command("seal", "--check")
        self.command("batch", code=3)
        self.command("batch", code=3)
        self.command("batch")
        self.assertEqual(self.r.calls("smoke-index"), ["smoke-index.1"])
        self.command("judge-batch", code=3)
        self.command("judge-batch")
        self.assertIn("44/44 lanes final; 4/4 judge groups valid", self.command("status"))
        self.command("unblind")
        args = ("--bench-root", str(self.r.bench_root), "--doc", str(self.r.doc))
        self.command("headline", *args)
        self.command("headline", *args, "--check")
        ledger = runtime.read(self.r.bench_root / "spend" / ROUND / "ledger.json")
        entries = list(ledger["entries"].values())
        pauses = [row for row in entries if row["terminal"]["account_limit"]]
        self.assertEqual(len(pauses), 4)
        self.assertEqual(len(entries), 71)
        self.assertEqual(sorted(row["terminal"]["price"] for row in pauses), ["0", "0", "0", "0.07"])

    def test_release_preflight_refuses_changed_build_and_cli_before_model_launch(self):
        registered = seal.registration(self.r.repo, ROUND)
        alternate = driver.Batch(self.r.repo, ROUND, self.r.bench_root, self.r.history, registered, {},
                                 claude=str(self.r.bin / "claude"), release_authority=self.authority)
        with self.assertRaisesRegex(seal.SealError, "CLI path"):
            driver.release_gate(alternate)
        saved = self.build_receipt.read_text()
        self.build_receipt.write_text(saved.replace(registered["tree"]["commit"], "0" * 40))
        self.assertIn("build receipt", self.command("judge-proof", code=2))
        self.build_receipt.write_text(saved)
        pin = self.pinned.read_text()
        self.pinned.write_text(pin + "\n")
        self.assertIn("CLI digest", self.command("judge-proof", code=2))
        self.pinned.write_text(pin.replace(f"print(\"{CLI} (stand-in)\")", 'print("0.0.0 (stand-in)")'))
        self.r.register(**dict(registered, cli_sha256=sha(self.pinned)))
        self.r.commit("register a fixture with a version mismatch")
        self.assertIn("CLI version", self.command("judge-proof", code=2))
        git(self.r.repo, "update-ref", registered["tree"]["ref"], "HEAD")
        self.assertIn("release commit", self.command("judge-proof", code=2))
        self.assertEqual(self.r.calls(), [])


if __name__ == "__main__":
    unittest.main()
