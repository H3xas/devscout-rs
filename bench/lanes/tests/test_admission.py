import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from lanes import admission


def git(repo, *args):
    env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.invalid",
               GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.invalid",
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True,
                          text=True, env=env).stdout


def corpus(n_files, holders):
    """n_files production files; `holders` maps a term to the files that contain it."""
    files = [f"src/F{i:03d}.cs" for i in range(n_files)]

    def containing(term):
        return set(holders.get(term, ()))
    return files, containing


class TermTests(unittest.TestCase):
    def test_terms_are_maximal_word_runs_lowercased_three_plus(self):
        self.assertEqual(admission.terms("The Outbox_Filter drops IDs; ok x2 abc-def"),
                         ["abc", "def", "drops", "ids", "outbox_filter", "the"])

    def test_test_paths(self):
        for p in ["tests/A.cs", "src/Foo.Tests/A.cs", "src/Foo.Test/A.cs", "src/Specs/A.cs",
                  "src/MassTransit.Testing/A.cs", "src/Benchmarks/A.cs", "Test/A.cs", "src/TESTS/A.cs"]:
            with self.subTest(p=p):
                self.assertTrue(admission.is_test_path(p))
        for p in ["src/Latest/A.cs", "src/Contest.cs", "src/MassTransit.TestFramework/A.cs",
                  "src/FooTests.cs"]:
            with self.subTest(p=p):
                self.assertFalse(admission.is_test_path(p))

    def test_production_needs_cs_outside_tests(self):
        self.assertTrue(admission.is_production("src/A.cs"))
        self.assertFalse(admission.is_production("src/A.csproj"))
        self.assertFalse(admission.is_production("tests/A.cs"))


class AdmitTests(unittest.TestCase):
    SITES = ["src/F000.cs", "src/F001.cs", "src/F002.cs", "src/F003.cs", "src/F004.cs"]

    def test_three_of_five_admits(self):
        files, containing = corpus(100, {"retry": self.SITES[:3]})
        v = admission.admit("retry fails", self.SITES, files, containing)
        self.assertTrue(v["admitted"], v["reasons"])
        self.assertEqual(v["best_term"], "retry")
        self.assertEqual(v["best_recall"], 0.6)
        self.assertEqual(v["graph_only"], self.SITES[3:])

    def test_five_of_eight_rejects(self):
        sites = [f"src/F{i:03d}.cs" for i in range(8)]
        files, containing = corpus(200, {"retry": sites[:5]})
        v = admission.admit("retry", sites, files, containing)
        self.assertFalse(v["admitted"])
        self.assertEqual(v["best_recall"], 0.625)
        self.assertTrue(any("recall" in r for r in v["reasons"]))

    def test_three_sites_rejected(self):
        files, containing = corpus(100, {})
        v = admission.admit("anything", self.SITES[:3], files, containing)
        self.assertFalse(v["admitted"])
        self.assertTrue(any("fewer than 4" in r for r in v["reasons"]))

    def test_test_files_do_not_count_as_sites(self):
        files, containing = corpus(100, {})
        v = admission.admit("x", self.SITES[:3] + ["tests/Foo.Tests/A.cs", "src/A.csproj"], files, containing)
        self.assertEqual(v["sites"], self.SITES[:3])
        self.assertFalse(v["admitted"])

    def test_document_frequency_filter(self):
        # 100 production files: "common" in 4 (4% > 3%) is excluded; "edge" in exactly 3 is kept.
        holders = {"common": self.SITES[:4], "edge": self.SITES[:3]}
        files, containing = corpus(100, holders)
        v = admission.admit("common edge", self.SITES, files, containing)
        by = {t["term"]: t for t in v["terms"]}
        self.assertTrue(by["common"]["excluded"])
        self.assertFalse(by["edge"]["excluded"])
        self.assertEqual(by["edge"]["df"], 0.03)
        self.assertEqual(v["best_term"], "edge")
        self.assertTrue(v["admitted"])

    def test_excluded_term_alone_means_zero_recall(self):
        files, containing = corpus(10, {"common": self.SITES})
        v = admission.admit("common", self.SITES, files, containing)
        self.assertIsNone(v["best_term"])
        self.assertEqual(v["best_recall"], 0.0)
        self.assertEqual(v["graph_only"], self.SITES)
        self.assertTrue(v["admitted"])

    def test_ties_break_on_df_then_name(self):
        holders = {"bbb": self.SITES[:2], "aaa": self.SITES[:2] + ["src/F050.cs"],
                   "ccc": self.SITES[2:4]}
        files, containing = corpus(100, holders)
        v = admission.admit("aaa bbb ccc", self.SITES, files, containing)
        self.assertEqual(v["best_term"], "bbb")
        holders = {"bbb": self.SITES[:2], "aaa": self.SITES[2:4]}
        files, containing = corpus(100, holders)
        self.assertEqual(admission.admit("bbb aaa", self.SITES, files, containing)["best_term"], "aaa")

    def test_containing_non_production_files_do_not_raise_df(self):
        holders = {"edge": self.SITES[:3] + ["tests/X.cs", "src/Foo.Tests/Y.cs"]}
        files, containing = corpus(100, holders)
        v = admission.admit("edge", self.SITES, files, containing)
        self.assertEqual({t["term"]: t for t in v["terms"]}["edge"]["df"], 0.03)


class GitTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name)
        git(self.repo, "init", "-q")
        files = {
            "src/Core/A.cs": "class A { void Retry() {} }\n",
            "src/Core/B.cs": "class B { }\n",
            "src/Core.Tests/ATests.cs": "class ATests { void Retry() {} }\n",
            "src/Core/readme.txt": "retry\n",
            "src/Core/-dash.cs": "class D { int -flag; }\n",
        }
        for p, t in files.items():
            (self.repo / p).parent.mkdir(parents=True, exist_ok=True)
            (self.repo / p).write_text(t)
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", "base")
        self.base = git(self.repo, "rev-parse", "HEAD").strip()
        (self.repo / "src/Core/A.cs").write_text("class A {\n void Retry() { x(); }\n}\n")
        (self.repo / "src/Core/B.cs").write_text("class B { int y; }\n")
        (self.repo / "src/Core.Tests/ATests.cs").write_text("class ATests { }\n")
        (self.repo / "src/Core/C.cs").write_text("class C { }\n")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", "fix")
        self.fix = git(self.repo, "rev-parse", "HEAD").strip()

    def tearDown(self):
        self.tmp.cleanup()

    def test_git_tree_production_files_and_grep(self):
        tree = admission.GitTree(self.repo, self.base)
        self.assertEqual(sorted(tree.production_files), ["src/Core/-dash.cs", "src/Core/A.cs", "src/Core/B.cs"])
        self.assertEqual(tree.files_containing("RETRY"), {"src/Core/A.cs", "src/Core.Tests/ATests.cs"})
        self.assertEqual(tree.files_containing("-flag"), {"src/Core/-dash.cs"})
        self.assertEqual(tree.files_containing("absentterm"), set())

    def test_change_sites(self):
        cs = admission.change_sites(self.repo, self.fix)
        self.assertEqual(cs["parent"], self.base)
        self.assertEqual(cs["files"], ["src/Core/A.cs", "src/Core/B.cs", "src/Core/C.cs"])
        self.assertEqual(cs["test_files"], ["src/Core.Tests/ATests.cs"])
        self.assertEqual(cs["hunks"]["src/Core/A.cs"], [[1, 1]])
        self.assertEqual(cs["hunks"]["src/Core/C.cs"], [[0, 0]])
        self.assertNotIn("ATests", cs["diff_u0"])
        self.assertNotIn("ATests", cs["diff_full"])
        self.assertIn("src/Core/A.cs", cs["diff_full"])

    def test_merge_commit_refused(self):
        git(self.repo, "checkout", "-q", "-b", "side", self.base)
        (self.repo / "side.cs").write_text("class S {}\n")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", "side")
        git(self.repo, "checkout", "-q", "-")
        git(self.repo, "merge", "-q", "--no-ff", "-m", "merge", "side")
        merge = git(self.repo, "rev-parse", "HEAD").strip()
        with self.assertRaises(admission.AdmissionError):
            admission.change_sites(self.repo, merge)


if __name__ == "__main__":
    unittest.main()
