import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from lanes import seal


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


if __name__ == "__main__":
    unittest.main()
