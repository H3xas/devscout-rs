import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import gitutil


def git(repo, *args):
    env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.invalid",
               GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.invalid",
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True,
                          text=True, env=env).stdout


class CommittedCleanTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name)
        git(self.repo, "init", "-q")
        (self.repo / "reg.json").write_text("{}\n")
        (self.repo / "other.txt").write_text("x\n")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", "first")

    def tearDown(self):
        self.tmp.cleanup()

    def test_committed_file_reports_its_last_commit(self):
        info = gitutil.committed_clean(self.repo, "reg.json")
        self.assertEqual(info["commit"], git(self.repo, "rev-parse", "HEAD").strip())
        self.assertIsInstance(info["epoch"], int)

    def test_modified_file_is_refused(self):
        (self.repo / "reg.json").write_text('{"changed": 1}\n')
        with self.assertRaises(gitutil.NotCommitted):
            gitutil.committed_clean(self.repo, "reg.json")

    def test_untracked_file_is_refused(self):
        (self.repo / "new.json").write_text("{}\n")
        with self.assertRaises(gitutil.NotCommitted):
            gitutil.committed_clean(self.repo, "new.json")

    def test_missing_file_is_refused(self):
        with self.assertRaises(gitutil.NotCommitted):
            gitutil.committed_clean(self.repo, "absent.json")

    def test_staged_change_is_refused(self):
        (self.repo / "reg.json").write_text('{"staged": 1}\n')
        git(self.repo, "add", "reg.json")
        with self.assertRaises(gitutil.NotCommitted):
            gitutil.committed_clean(self.repo, "reg.json")

    def test_directory_is_checked_as_a_whole(self):
        (self.repo / "d").mkdir()
        (self.repo / "d" / "a.json").write_text("1\n")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", "dir")
        self.assertIn("commit", gitutil.committed_clean(self.repo, "d"))
        (self.repo / "d" / "b.json").write_text("2\n")
        with self.assertRaises(gitutil.NotCommitted):
            gitutil.committed_clean(self.repo, "d")

    def test_path_with_leading_dash_is_a_literal(self):
        (self.repo / "-x.json").write_text("{}\n")
        git(self.repo, "add", "--", "-x.json")
        git(self.repo, "commit", "-q", "-m", "dash")
        self.assertIn("commit", gitutil.committed_clean(self.repo, "-x.json"))


if __name__ == "__main__":
    unittest.main()
