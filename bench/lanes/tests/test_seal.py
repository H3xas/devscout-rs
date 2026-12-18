import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from lanes import __main__ as cli
from lanes import driver, judge_proof, seal
from lanes.tests.round_repo import ROUND, RoundRepo


def git(repo, *args):
    env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.invalid",
               GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.invalid",
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True,
                          text=True, env=env).stdout


class SealTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name)
        self.dir = self.repo / "bench/truth/agent-outcome"
        (self.dir / "prompts").mkdir(parents=True)
        (self.dir / "G1-ticket.md").write_text("# G1\n")
        (self.dir / "prompts/G1-index.md").write_text("prompt\n")
        seal.write_manifest(self.dir, seal.build(self.dir, "2026-09-28"))

    def tearDown(self):
        self.tmp.cleanup()

    def test_manifest_shape_and_determinism(self):
        m = json.loads((self.dir / "manifest.json").read_text())
        self.assertEqual(m["schema"], "agent-outcome-manifest/1")
        self.assertEqual(sorted(m["files"]), ["G1-ticket.md", "prompts/G1-index.md"])
        first = (self.dir / "manifest.json").read_bytes()
        seal.write_manifest(self.dir, seal.build(self.dir, "2026-09-28"))
        self.assertEqual(first, (self.dir / "manifest.json").read_bytes())
        self.assertTrue(first.endswith(b"}\n"))

    def test_clean_passes(self):
        self.assertEqual(seal.check(self.dir), [])

    def test_changed_file_fails(self):
        (self.dir / "G1-ticket.md").write_text("# G1 edited\n")
        problems = seal.check(self.dir)
        self.assertEqual(len(problems), 1)
        self.assertIn("changed", problems[0])
        self.assertIn("G1-ticket.md", problems[0])

    def test_missing_file_fails(self):
        (self.dir / "prompts/G1-index.md").unlink()
        problems = seal.check(self.dir)
        self.assertEqual(problems, ["missing: prompts/G1-index.md"])

    def test_extra_file_fails(self):
        (self.dir / "G2-ticket.md").write_text("# G2\n")
        self.assertEqual(seal.check(self.dir), ["extra: G2-ticket.md"])

    def test_missing_manifest_fails(self):
        (self.dir / "manifest.json").unlink()
        self.assertTrue(seal.check(self.dir))

    def test_symlink_is_refused(self):
        os.symlink(self.dir / "G1-ticket.md", self.dir / "link.md")
        with self.assertRaises(seal.SealError):
            seal.build(self.dir, "2026-09-28")

    def test_require_sealed_needs_a_commit(self):
        git(self.repo, "init", "-q")
        with self.assertRaises(seal.SealError):
            seal.require_sealed(self.repo, "bench/truth/agent-outcome")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", "seal")
        info = seal.require_sealed(self.repo, "bench/truth/agent-outcome")
        self.assertEqual(info["commit"], git(self.repo, "rev-parse", "HEAD").strip())
        (self.dir / "G1-ticket.md").write_text("tampered\n")
        with self.assertRaises(seal.SealError):
            seal.require_sealed(self.repo, "bench/truth/agent-outcome")

    def test_require_sealed_refuses_uncommitted_even_when_manifest_matches(self):
        git(self.repo, "init", "-q")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", "seal")
        (self.dir / "G1-ticket.md").write_text("new\n")
        seal.write_manifest(self.dir, seal.build(self.dir, "2026-09-28"))
        self.assertEqual(seal.check(self.dir), [])
        with self.assertRaises(seal.SealError):
            seal.require_sealed(self.repo, "bench/truth/agent-outcome")

    def test_round_seal_binds_the_shared_manifest(self):
        git(self.repo, "init", "-q")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", "shared seal")
        round_id = "2026-12-16-0.8.0"
        relative = seal.round_path(round_id)
        replacement = self.repo / relative
        replacement.mkdir(parents=True)
        (replacement / "preregistration.json").write_text(json.dumps({"round": round_id}))
        seal.write_manifest(replacement, seal.build(replacement, "2026-12-16", shared_dir=self.dir))
        git(self.repo, "add", relative)
        git(self.repo, "commit", "-q", "-m", "round seal")
        info = seal.require_sealed(self.repo, relative, shared_dir_rel=seal.SHARED_DIR)
        self.assertEqual(info["commit"], git(self.repo, "rev-parse", "HEAD").strip())
        seal.write_manifest(self.dir, seal.build(self.dir, "2026-12-17"))
        self.assertEqual(seal.check(self.dir), [])
        self.assertEqual(seal.check(replacement, shared_dir=self.dir), ["shared manifest digest differs"])
        self.assertEqual(seal.round_root(self.repo, round_id), self.repo / "rounds" / round_id)

    def test_lane_starts_after(self):
        epoch = 1_790_000_000
        records = [
            {"lane": "G1-index-1", "started_at": "2026-09-22T00:00:00Z",
             "attempts": [{"started_at": "2026-09-22T00:00:00Z"}]},
            {"lane": "G1-none-1", "started_at": "2026-09-01T00:00:00Z", "attempts": []},
            {"lane": "G1-none-2", "started_at": "2026-09-22T00:00:00Z",
             "attempts": [{"started_at": "2026-09-01T00:00:00Z"}, {"started_at": "2026-09-22T00:00:00Z"}]},
            {"lane": "G1-none-3"},
            {"lane": "G1-none-4", "started_at": "not a date"},
        ]
        self.assertEqual(seal.lane_starts_after(epoch, records),
                         ["G1-none-1", "G1-none-2", "G1-none-3", "G1-none-4"])


class SealedSourceTests(unittest.TestCase):
    def setUp(self):
        self.r = RoundRepo(runs=1)
        self.addCleanup(self.r.close)

    def code(self, *arguments, **extra):
        done = self.r.lanes(*arguments, **extra)
        return done.returncode, done.stdout + done.stderr

    def test_sealed_source_edit_refuses_new_work_and_keeps_record_checks(self):
        self.r.prove_and_seal()
        page = ("--doc", str(self.r.doc))
        root = ("--bench-root", str(self.r.bench_root))
        for command in (("batch",), ("judge-batch",), ("unblind",), ("headline", *page, *root)):
            self.assertEqual(self.code(*command)[0], 0, command)
        self.r.commit("publish")
        self.r.act({})
        records = (("seal", "--check"), ("plan", "--tree", "v9.9.9"), ("headline", *page, "--check"))
        work = (("smoke",), ("batch",), ("judge-batch",), ("unblind",), ("headline", *page, *root), ("status",))
        before = self.r.doc.read_bytes(), (self.r.results / "judge.json").read_bytes()
        for name in ("driver.py", "coverage.py", "added.py"):
            path = self.r.repo / "bench" / "lanes" / name
            with path.open("a") as source:
                source.write("\n# later edit\n")
            self.r.commit(f"edit {name}")
            for command in records:
                self.assertEqual(self.code(*command, credential=False)[0], 0, (name, command))
            for command in work:
                code, text = self.code(*command)
                self.assertEqual(code, 2, (name, command))
                self.assertIn("sealed sources differ in the working tree: ", text)
                self.assertIn(f"bench/lanes/{name}", text)
        self.assertEqual(self.r.calls(), [])
        self.assertEqual(before, (self.r.doc.read_bytes(), (self.r.results / "judge.json").read_bytes()))

    def test_sealed_source_registration_that_never_matched_its_commit_fails_the_record_check(self):
        path = self.r.folder / "preregistration.json"
        data = json.loads(path.read_text())
        data["tool_policy"]["sources"]["bench/lanes/judge.py"] = "0" * 64
        self.r.write(path, data)
        seal.write_manifest(self.r.folder, seal.build(self.r.folder, "2030-01-02",
                                                      shared_dir=self.r.repo / seal.SHARED_DIR))
        self.r.commit("seal by hand")
        for command in (("seal", "--check"), ("plan",)):
            code, text = self.code(*command)
            self.assertEqual(code, 2)
            self.assertIn("bench/lanes/judge.py", text)

    def test_sealed_source_covers_every_lane_module_and_no_test(self):
        names = set(seal.sources(self.r.repo))
        self.assertEqual(names, {f"bench/lanes/{p.name}" for p in Path(seal.__file__).parent.glob("*.py")})
        self.assertIn("bench/lanes/judge_proof.py", names)

    def test_round_registration_refusals_come_before_a_session_or_a_write(self):
        def change(**over):
            return lambda: self.r.register(**over)

        def drop(key):
            def apply():
                data = self.r.registration()
                data.pop(key)
                self.r.write(self.r.folder / "preregistration.json", data)
            return apply

        judge = self.r.registration()["judge"]
        path = self.r.folder / "preregistration.json"
        cases = {
            "no classifier rule": drop("classifier_rule"), "unknown classifier rule": change(classifier_rule="ignore"),
            "no reason": change(replaces={"round": "2030-01-01-9.9.9", "reason": " "}),
            "replaces itself": change(replaces={"round": ROUND, "reason": "x"}), "no proof": drop("judge_proof"),
            "no judge text": change(judge={k: v for k, v in judge.items() if k != "reply_text"}),
            "other text file": change(judge=dict(judge, system_text="../judge-system.md")),
            "old schema": change(schema=seal.REGISTRATION_V1), "other round": change(round="2030-01-03-9.9.9"),
            "ambient settings": change(setting_sources="user"), "arm tools": change(arm_tools={}),
            "no seed": change(shuffle_seed=""), "not an object": lambda: path.write_text("[]"),
            "cut short": lambda: path.write_text("{"), "twice": lambda: path.write_text('{"round": 1, "round": 2}'),
        }
        for name, apply in cases.items():
            with self.subTest(name=name):
                apply()
                self.r.commit(name)
                for command in (("seal", "--date", "2030-01-02"), ("judge-proof",), ("plan",), ("batch",)):
                    code, text = self.code(*command)
                    self.assertEqual(code, 2, (command, text))
                    self.assertNotIn("Traceback", text)
        self.assertEqual(self.r.calls(), [])
        self.assertFalse((self.r.folder / seal.MANIFEST).exists())
        self.assertEqual(list(self.r.bench_root.iterdir()), [])

    def test_round_seed_may_not_repeat_an_earlier_round(self):
        earlier = self.r.repo / seal.round_path("2030-01-01-9.9.9")
        earlier.mkdir()
        self.r.write(earlier / "preregistration.json", {"round": "2030-01-01-9.9.9", "shuffle_seed": "seed-of-" + ROUND})
        self.r.commit("an earlier round")
        code, text = self.code("judge-proof", "--status")
        self.assertEqual(code, 2)
        self.assertIn("seed", text)


class IncompleteRoundTests(unittest.TestCase):
    def test_incomplete_round_refuses_every_session_and_score(self):
        r = RoundRepo(runs=1)
        self.addCleanup(r.close)
        r.prove_and_seal()
        r.results.mkdir(parents=True)
        r.write(r.results / "agent-outcome-status.json", {"round": ROUND, "state": "incomplete"})
        r.commit("record the round as incomplete")
        page = ("--doc", str(r.doc))
        for command in (("smoke",), ("batch",), ("judge-batch",), ("status",), ("unblind",), ("headline", *page),
                        ("headline", *page, "--check")):
            done = r.lanes(*command)
            self.assertEqual(done.returncode, 2, command)
            self.assertIn("recorded as incomplete", done.stderr)
        self.assertEqual(r.calls(), [])
        self.assertEqual(r.lanes("seal", "--check").returncode, 0)

    def test_incomplete_round_before_this_one_holds_a_status_and_no_lane_record(self):
        round_id = "2026-12-17-0.8.0"
        folder = cli.REPO / "bench" / "results" / round_id
        self.assertEqual([p.name for p in folder.iterdir()], ["agent-outcome-status.json"])
        status = cli.load_json(folder / "agent-outcome-status.json")
        self.assertEqual((status["round"], status["state"]), (round_id, "incomplete"))
        self.assertFalse({"arms", "coverage", "lanes", "verdicts"} & set(status))
        with self.assertRaisesRegex(driver.DriverError, "recorded as incomplete"):
            cli.refuse_incomplete(round_id)

    def test_every_round_after_the_first_two_is_enforced(self):
        for round_id in ("2026-09-28-0.8.0", "2026-12-16-0.8.0"):
            self.assertFalse(seal.enforced(round_id))
        for round_id in ("2026-12-17-0.8.0", "2026-12-18-0.8.0", "2031-01-01-1.0.0"):
            self.assertTrue(seal.enforced(round_id))
        with self.assertRaises(seal.SealError):
            seal.enforced("../2026-12-16-0.8.0")


class RecordedRoundTests(unittest.TestCase):
    def test_sealed_source_digests_of_the_committed_rounds_match_their_seal_commits(self):
        if not (cli.REPO / ".git").exists():
            self.skipTest("no repository history")
        for folder in sorted((cli.REPO / "bench" / "truth" / "agent-outcome-rounds").iterdir()):
            if (folder / seal.MANIFEST).is_file():
                with self.subTest(round=folder.name):
                    self.assertEqual(cli.main(["seal", "--round", folder.name, "--check"]), 0)


if __name__ == "__main__":
    unittest.main()
