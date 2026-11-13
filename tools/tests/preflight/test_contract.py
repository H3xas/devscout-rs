import contextlib
import io
import json
from pathlib import Path
import subprocess
from unittest.mock import patch

from support import RepositoryTest, TOOLS
from preflight import GATES, Preflight, arguments
from preflight_input import Refusal, Violation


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
        result = subprocess.run(["git", "ls-files", "--error-unmatch", "tools/preflight.sh"], cwd=root, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        ignored = subprocess.run(["git", "check-ignore", "--no-index", "tools/preflight.sh"], cwd=root, capture_output=True)
        self.assertEqual(ignored.returncode, 1, ignored.stdout + ignored.stderr)
        workflow = (root / ".github/workflows/ci.yml").read_text()
        self.assertIn('sh tools/preflight.sh --base "$BASE"', workflow)
        for name in ("CONTRIBUTING.md", "AGENTS.md"):
            self.assertIn("sh tools/preflight.sh --base", (root / name).read_text())


if __name__ == "__main__":
    import unittest
    unittest.main()
