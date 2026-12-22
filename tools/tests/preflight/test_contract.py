import contextlib
import io
import json
from pathlib import Path
import subprocess
from unittest.mock import patch

from support import RepositoryTest, TOOLS
from preflight import GATES, Preflight, arguments
from preflight_input import Refusal, Violation


ZERO_SHA = "0" * 40


class ContractTests(RepositoryTest):
    def setUp(self):
        super().setUp()
        self.write("src/lib.rs", "pub fn first() {}")
        self.base = self.commit()
        self.write("src/lib.rs", "pub fn second() {}")
        self.submitted = self.commit()

    def instance(self, suffix, submitted=True, formatter=False):
        if formatter:
            self.write("rustfmt.toml", "edition=\"2021\"\n")
            self.git("add", "rustfmt.toml")
        work = self.root / suffix
        work.mkdir()
        values = {"--base": self.base}
        if submitted:
            values["--submitted-head"] = self.submitted
        with patch("preflight.Producer"):
            return Preflight(self.repo, work, values)

    def test_listing_is_the_execution_inventory(self):
        result = subprocess.run(["sh", str(TOOLS / "preflight.sh"), "--list"], capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        listing = json.loads(result.stdout)
        self.assertEqual(listing["version"], 1)
        self.assertEqual(listing["gates"], [dict(name=g.name, argv=list(g.argv), when=g.when) for g in GATES])

    def test_same_local_and_ci_inventory_and_per_gate_failure_propagation(self):
        local, ci = self.instance("local"), self.instance("ci")
        recorded = []
        for instance in (local, ci):
            commands = []
            with patch.object(instance, "run_gate", side_effect=lambda gate: commands.append(gate.argv)), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(instance.run(), 0)
            recorded.append(commands)
        self.assertEqual(*recorded)
        for selected in GATES:
            if not local.applicable(selected):
                continue
            def fail(gate):
                if gate == selected:
                    raise Violation(gate.name)
            with self.subTest(gate=selected.name), patch.object(local, "run_gate", side_effect=fail), contextlib.redirect_stdout(io.StringIO()) as output:
                with self.assertRaises(Violation):
                    local.run()
                self.assertNotIn("inventory complete", output.getvalue())

    def test_formatter_and_commit_applicability(self):
        absent = self.instance("absent", submitted=False)
        present = self.instance("present", formatter=True)
        by_name = {g.name: g for g in GATES}
        self.assertFalse(absent.applicable(by_name["formatter"]))
        self.assertTrue(present.applicable(by_name["formatter"]))
        self.assertFalse(absent.applicable(by_name["submitted-dco"]))
        self.assertTrue(present.applicable(by_name["submitted-dco"]))
        self.assertEqual(present.submitted_range, self.base + ".." + self.submitted)

    def test_bad_or_duplicate_options_and_zero_submitted_head_refuse(self):
        for args in ([], ["--base"], ["--base", ""], ["--skip"], ["--base", "HEAD", "--base", "HEAD"],
                     ["--submitted-head", "HEAD", "--base", "HEAD"], ["--list", "--base", "HEAD"]):
            with self.subTest(args=args), self.assertRaises(Refusal):
                arguments(args)
        work = self.root / "zero"
        work.mkdir()
        with self.assertRaises(Refusal):
            Preflight(self.repo, work, {"--base": self.base, "--submitted-head": "0" * 40})

    def test_entry_is_tracked_not_ignored_and_workflow_has_one_policy_entry(self):
        root = TOOLS.parent
        for path in ("tools/preflight.sh", "tools/ci-policy-preflight.sh"):
            result = subprocess.run(["git", "ls-files", "--error-unmatch", path], cwd=root, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            ignored = subprocess.run(["git", "check-ignore", "--no-index", path], cwd=root, capture_output=True)
            self.assertEqual(ignored.returncode, 1, ignored.stdout + ignored.stderr)
        workflow = (root / ".github/workflows/ci.yml").read_text()
        self.assertEqual(workflow.count("run: sh tools/ci-policy-preflight.sh"), 1)
        for name in ("CONTRIBUTING.md", "AGENTS.md"):
            self.assertIn("sh tools/preflight.sh --base", (root / name).read_text())


class CiPolicyTests(RepositoryTest):
    def setUp(self):
        super().setUp()
        self.write("history", "shared\n")
        self.before = self.commit()
        self.write("history", "release\n")
        self.head = self.commit()
        tree = self.git("rev-parse", f"{self.before}^{{tree}}").strip()
        self.default = self.git("commit-tree", tree, "-p", self.before, "-m", "Default branch").strip()
        self.git("update-ref", "refs/remotes/origin/trunk/stable", self.default)
        self.write("tools/check-test-temp-cleanup.py", """import json
import os
import sys

print(json.dumps(sys.argv[1:]))
sys.exit(int(os.environ.get("TEST_DELEGATE_STATUS", "0")))
""")
        self.env = dict(self.env, GITHUB_EVENT_NAME="push", GITHUB_REF="refs/heads/release/test",
                        BASE=ZERO_SHA, CREATED="true", DEFAULT_BRANCH="trunk/stable", SUBMITTED_HEAD="")

    def invoke(self, **overrides):
        return subprocess.run(["sh", str(TOOLS / "ci-policy-preflight.sh")], cwd=self.repo,
                              env=self.env | overrides, capture_output=True, text=True)

    def assert_delegated(self, result, *args, status=0):
        self.assertEqual(result.returncode, status, result.stderr)
        self.assertEqual(json.loads(result.stdout), ["--", "sh", "tools/preflight.sh", *args])

    def test_creation_uses_the_named_default_tip(self):
        self.assertEqual(self.git("merge-base", self.head, self.default).strip(), self.before)
        self.assertNotIn(self.default, (self.before, self.head))
        self.assert_delegated(self.invoke(), "--base", self.default)

    def test_creation_refuses_unusable_authority(self):
        self.git("update-ref", "refs/tags/refs/remotes/origin/missing", self.default)
        blob = self.git("rev-parse", f"{self.head}:history").strip()
        self.git("update-ref", "refs/remotes/origin/non-commit", blob)
        for overrides in (
            {"DEFAULT_BRANCH": ""},
            {"DEFAULT_BRANCH": "missing"},
            {"DEFAULT_BRANCH": "non-commit"},
            {"DEFAULT_BRANCH": "../trunk/stable"},
            {"DEFAULT_BRANCH": "trunk/stable\nsecond"},
            {"GITHUB_REF": "refs/heads/trunk/stable"},
            {"GITHUB_REF": "refs/tags/v1"},
            {"CREATED": "false"},
            {"BASE": self.before},
        ):
            with self.subTest(overrides=overrides):
                result = self.invoke(**overrides)
                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertEqual(result.stdout, "")
                self.assertEqual(len(result.stderr.splitlines()), 1)
                self.assertIn("unreadable-input", result.stderr)

    def test_direct_preflight_refuses_zero_base(self):
        preflight = self.write("tools/preflight.sh", (TOOLS / "preflight.sh").read_text())
        self.write("tools/preflight.py", (TOOLS / "preflight.py").read_text())
        for module in TOOLS.glob("preflight_*.py"):
            self.write(f"tools/{module.name}", module.read_text())
        result = subprocess.run(["sh", str(preflight), "--base", ZERO_SHA], cwd=self.repo,
                                env=self.env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("unreadable-input", result.stdout + result.stderr)
        self.assertIn(ZERO_SHA, result.stdout + result.stderr)

    def test_update_uses_before_without_default_metadata(self):
        result = self.invoke(BASE=self.before, CREATED="false", DEFAULT_BRANCH="", SUBMITTED_HEAD=self.head)
        self.assert_delegated(result, "--base", self.before)

    def test_pr_keeps_the_target_and_submitted_head_and_propagates_failure(self):
        result = self.invoke(GITHUB_EVENT_NAME="pull_request", BASE="origin/release/target",
                             SUBMITTED_HEAD=self.head, TEST_DELEGATE_STATUS="17")
        self.assert_delegated(result, "--base", "origin/release/target", "--submitted-head", self.head, status=17)

    def test_pr_without_submitted_head_refuses(self):
        result = self.invoke(GITHUB_EVENT_NAME="pull_request", BASE="origin/release/target")
        self.assertEqual(result.returncode, 2)
        self.assertEqual(result.stdout, "")
        self.assertIn("unreadable-input", result.stderr)


if __name__ == "__main__":
    import unittest
    unittest.main()
