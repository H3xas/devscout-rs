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
REVIEWED_RELEASE = "111f452ed5a5aedb42035ffc76b17d041fd63934"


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

    def test_submitted_base_changes_the_commit_range_and_keeps_policy_target(self):
        work = self.root / "separate-bases"
        work.mkdir()
        values = arguments(["--base", self.base, "--submitted-head", self.submitted,
                            "--submitted-base", self.submitted])
        with patch("preflight.Producer"), self.assertRaisesRegex(Refusal, "no submitted commits"):
            Preflight(self.repo, work, values)

        work = self.root / "full-submitted-range"
        work.mkdir()
        older = self.base
        self.write("src/lib.rs", "pub fn third() {}")
        later = self.commit()
        values = arguments(["--base", self.submitted, "--submitted-head", later,
                            "--submitted-base", older])
        with patch("preflight.Producer"):
            policy = Preflight(self.repo, work, values)
        self.assertEqual(policy.snapshot.base, self.submitted)
        self.assertEqual(policy.submitted_range, older + ".." + later)
        with patch("preflight.child") as delegate:
            policy.run_gate(next(gate for gate in GATES if gate.name == "submitted-dco"))
        self.assertEqual(delegate.call_args.args[1], ["sh", "tools/check-dco.sh", older, later])

    def test_submitted_base_needs_a_full_commit_and_submitted_head(self):
        for extra in (["--submitted-base", self.base],
                      ["--submitted-head", self.submitted, "--submitted-base", "origin/main"]):
            with self.subTest(extra=extra), self.assertRaises(Refusal):
                arguments(["--base", self.base, *extra])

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
        for path in ("tools/preflight.sh", "tools/ci-policy-preflight.sh", "tools/ci-policy-preflight.py"):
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

    def release_graph(self):
        common = subprocess.check_output(
            ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
            cwd=TOOLS.parent, env=self.env, text=True,
        ).strip()
        self.write(".git/objects/info/alternates", str(Path(common) / "objects") + "\n")
        tree = self.git("rev-parse", f"{self.head}^{{tree}}").strip()
        target = self.git("commit-tree", tree, "-p", self.before, "-m", "Default tip").strip()
        release = self.git("commit-tree", tree, "-p", REVIEWED_RELEASE, "-m", "Release tip").strip()
        merge = self.git("commit-tree", tree, "-p", target, "-p", release, "-m", "Release merge").strip()
        self.git("update-ref", "refs/remotes/origin/trunk/stable", target)
        self.git("update-ref", "refs/remotes/origin/release/0.11.0", release)
        return target, release, merge

    def test_reviewed_release_creation_pr_and_merge(self):
        target, release, merge = self.release_graph()
        self.git("checkout", "--detach", release)
        created = self.invoke(GITHUB_REF="refs/heads/release/0.11.0")
        self.assert_delegated(created, "--base", REVIEWED_RELEASE)
        update = self.invoke(GITHUB_REF="refs/heads/release/0.11.0", CREATED="false", BASE=release)
        self.assert_delegated(update, "--base", release)

        self.git("checkout", "--detach", merge)
        pr = dict(GITHUB_EVENT_NAME="pull_request", PR_TARGET="trunk/stable", PR_SOURCE="release/0.11.0",
                  PR_SAME_REPOSITORY="true", PR_TARGET_SHA=target,
                  BASE="origin/trunk/stable", SUBMITTED_HEAD=release)
        self.assert_delegated(self.invoke(**pr), "--base", REVIEWED_RELEASE, "--submitted-head", release,
                              "--submitted-base", target)
        fork = self.invoke(**(pr | {"PR_SAME_REPOSITORY": "false"}))
        self.assert_delegated(fork, "--base", "origin/trunk/stable", "--submitted-head", release)
        self.assertEqual(self.invoke(**(pr | {"PR_TARGET_SHA": self.before})).returncode, 2)

        push = dict(GITHUB_REF="refs/heads/trunk/stable", CREATED="false", BASE=target)
        self.assert_delegated(self.invoke(**push), "--base", REVIEWED_RELEASE)
        self.git("update-ref", "refs/remotes/origin/release/0.11.1", release)
        self.assertEqual(self.invoke(**push).returncode, 2)
        self.git("update-ref", "-d", "refs/remotes/origin/release/0.11.1")
        self.git("update-ref", "-d", "refs/remotes/origin/release/0.11.0")
        self.assert_delegated(self.invoke(**push), "--base", target)

    def test_release_creation_refuses_unrelated_policy_history(self):
        self.release_graph()
        result = self.invoke(GITHUB_REF="refs/heads/release/0.11.0")
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertIn("unreadable-input", result.stderr)
        self.assertEqual(result.stdout, "")

    def test_patch_release_uses_previous_tagged_merge_source(self):
        target, release, merge = self.release_graph()
        tree = self.git("rev-parse", f"{release}^{{tree}}").strip()
        patch_head = self.git("commit-tree", tree, "-p", release, "-m", "Patch tip").strip()
        self.git("checkout", "--detach", patch_head)
        self.git("update-ref", "refs/remotes/origin/trunk/stable", merge)
        self.assertEqual(self.invoke(GITHUB_REF="refs/heads/release/0.11.1").returncode, 2)
        self.git("update-ref", "refs/tags/v0.11.0", target)
        self.assertEqual(self.invoke(GITHUB_REF="refs/heads/release/0.11.1").returncode, 2)
        self.git("update-ref", "refs/tags/v0.11.0", merge)
        self.assert_delegated(self.invoke(GITHUB_REF="refs/heads/release/0.11.1"), "--base", release)


if __name__ == "__main__":
    import unittest
    unittest.main()
