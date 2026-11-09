"""Regression checks for the isolated temporary-resource runner."""

import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import test_temp

CHECKER = Path(__file__).with_name("check-test-temp-cleanup.py")


class CheckerTests(test_temp.TestCase):
    def setUp(self):
        self.temp = test_temp.TemporaryDirectory()
        self.root = Path(self.temp.name)

    def command(self, source, **extra):
        env = dict(os.environ, DEVSCOUT_TEST_TMP_ROOT=str(self.root), DEVSCOUT_TEST_KEEP_FAILED="0")
        env.update(extra)
        env["PYTHONPATH"] = str(CHECKER.parent)
        return [sys.executable, str(CHECKER), "--", sys.executable, "-c", source], env

    def invoke(self, source, **extra):
        command, env = self.command(source, **extra)
        return subprocess.run(command, env=env, capture_output=True, text=True)

    def saved_root(self, result):
        lines = [s for s in result.stdout.splitlines() if s.startswith("test-temp-run: ")]
        self.assertEqual(len(lines), 1, result)
        return Path(json.loads(lines[0].split(": ", 1)[1]))

    def test_clean_and_expected_child_error(self):
        result = self.invoke("import subprocess,sys; p=subprocess.run([sys.executable,'-c','raise SystemExit(7)']); assert p.returncode==7")
        self.assertEqual(result.returncode, 0, result)
        self.assertFalse(self.saved_root(result).exists())

    def test_injected_leak_is_inspected_before_removal(self):
        result = self.invoke("import os,pathlib; pathlib.Path(os.environ['DEVSCOUT_TEST_TMP_ROOT'],'leaked').mkdir()")
        self.assertNotEqual(result.returncode, 0, result)
        self.assertIn("test-temp-leftover:", result.stderr)
        self.assertTrue((self.saved_root(result) / "owned/leaked").is_dir())

    def test_nonzero_command_is_preserved_with_and_without_leak(self):
        for source in ["raise SystemExit(7)", "import os,pathlib; pathlib.Path(os.environ['DEVSCOUT_TEST_TMP_ROOT'],'leak').mkdir(); raise SystemExit(7)"]:
            result = self.invoke(source)
            self.assertEqual(result.returncode, 7, result)
            self.assertTrue(self.saved_root(result).is_dir())

    def test_panic_cleans_owned_scope_but_fails_gate(self):
        result = self.invoke("from test_temp import TemporaryDirectory\nwith TemporaryDirectory():\n raise RuntimeError('parent failed')")
        self.assertNotEqual(result.returncode, 0, result)
        self.assertEqual(list((self.saved_root(result) / "owned").iterdir()), [])

    def test_removed_owned_subtree_is_not_empty_success(self):
        result = self.invoke("import os; os.rmdir(os.environ['DEVSCOUT_TEST_TMP_ROOT'])")
        self.assertNotEqual(result.returncode, 0, result)
        self.assertIn("test-temp-inspection-failed:", result.stderr)

    def test_unreadable_inspection_fails(self):
        spec = importlib.util.spec_from_file_location("temp_checker", CHECKER)
        checker = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(checker)
        with patch.object(checker, "inputs", return_value=(self.root, False)), patch.object(Path, "iterdir", side_effect=PermissionError("inspection denied")):
            with patch("sys.stdout", new=io.StringIO()), patch("sys.stderr", new=io.StringIO()) as stderr:
                self.assertNotEqual(checker.run([sys.executable, "-c", "pass"]), 0)
                self.assertIn("test-temp-inspection-failed:", stderr.getvalue())

    def test_invalid_declarations_and_arguments_do_not_launch_or_mutate(self):
        marker = self.root / "launched"
        for extra in [{"DEVSCOUT_TEST_KEEP_FAILED": "yes"}, {"DEVSCOUT_TEST_TMP_ROOT": "relative"}, {"DEVSCOUT_TEST_TMP_ROOT": ""}]:
            result = self.invoke(f"from pathlib import Path; Path({str(marker)!r}).touch()", **extra)
            self.assertEqual(result.returncode, 2, result)
            self.assertIn("test-temp-input-invalid:", result.stderr)
            self.assertFalse(marker.exists())
            self.assertEqual(list(self.root.iterdir()), [])
        for args in [[], ["--"], ["--", ""], ["--selftest", "--", "echo"], ["--unknown"]]:
            result = subprocess.run([sys.executable, str(CHECKER), *args], capture_output=True, text=True)
            self.assertEqual(result.returncode, 2, result)
            self.assertIn("test-temp-input-invalid:", result.stderr)

    def test_concurrent_runs_use_distinct_private_roots(self):
        command, env = self.command("import time; time.sleep(0.1)")
        children = [subprocess.Popen(command, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) for _ in range(2)]
        roots = []
        for child in children:
            stdout, stderr = child.communicate(timeout=30)
            self.assertEqual(child.returncode, 0, stderr)
            result = subprocess.CompletedProcess(command, child.returncode, stdout, stderr)
            roots.append(self.saved_root(result))
        self.assertNotEqual(*roots)
        self.assertTrue(all(not p.exists() for p in roots))

    def test_python_parent_outcome_including_setup_failure(self):
        for mode in ["success", "failure", "setup", "expected"]:
            source = """import unittest
from pathlib import Path
from test_temp import TestCase, TemporaryDirectory
class Case(TestCase):
 def setUp(self):
  self.temp=TemporaryDirectory()
  Path(self.temp.name,'marker').touch()
  if MODE=='setup': raise RuntimeError('setup failed')
 def test_body(self):
  if MODE=='failure': self.fail('failure')
  if MODE=='expected':
   with self.assertRaises(ValueError): raise ValueError('expected')
unittest.main()
""".replace("MODE", repr(mode))
            result = self.invoke(source)
            self.assertEqual(result.returncode == 0, mode in ["success", "expected"], result)
            root = self.saved_root(result)
            if root.exists():
                self.assertEqual(list((root / "owned").iterdir()), [])

    def test_adapters_retain_only_failed_parent_scopes(self):
        node_adapter = Path(__file__).with_name("test-temp.mjs").resolve().as_uri()
        for adapter in ["python", "node", "shell"]:
            for keep in ["0", "1"]:
                for failed in [False, True]:
                    root = self.root / f"{adapter}-{keep}-{failed}"
                    root.mkdir()
                    env = dict(os.environ, DEVSCOUT_TEST_TMP_ROOT=str(root), DEVSCOUT_TEST_KEEP_FAILED=keep,
                               PYTHONPATH=str(CHECKER.parent))
                    if adapter == "python":
                        source = "from test_temp import TemporaryDirectory,run_main\ndef body():\n with TemporaryDirectory() as path: print(path,flush=True)\n " + ("raise RuntimeError('late failure')" if failed else "return 0") + "\nrun_main(body)"
                        command = [sys.executable, "-c", source]
                    elif adapter == "node":
                        source = f"import {{withTestTemps,testTempDirectory}} from {json.dumps(node_adapter)}; await withTestTemps(async()=>{{console.log(testTempDirectory());" + ("throw Error('late failure');" if failed else "try{throw Error('expected')}catch{};") + "});"
                        command = ["node", "--input-type=module", "-e", source]
                    else:
                        source = '. tools/test-temp.sh\nprintf "%s\\n" "$work"\n' + ("exit 7" if failed else "if false; then exit 8; fi\nexit 0")
                        command = ["sh", "-c", source]
                    result = subprocess.run(command, env=env, capture_output=True, text=True)
                    self.assertEqual(result.returncode != 0, failed, result)
                    paths = list(root.iterdir())
                    self.assertEqual(bool(paths), failed and keep == "1", result)
                    if paths:
                        self.assertIn("test-temp-retained:", result.stderr)

    @unittest.skipIf(os.name == "nt", "native Windows filenames exclude newline characters")
    def test_shell_preserves_a_root_ending_in_newline(self):
        alias = self.root / "chosen"
        alias.mkdir()
        root = self.root / "chosen\n"
        root.mkdir()
        source = '. tools/test-temp.sh\nexport work\npython3 -c \'import json,os; print(json.dumps(os.environ["work"]))\''
        env = dict(os.environ, DEVSCOUT_TEST_TMP_ROOT=str(root), DEVSCOUT_TEST_KEEP_FAILED="0")
        result = subprocess.run(["sh", "-c", source], env=env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result)
        created = Path(json.loads(result.stdout))
        self.assertEqual(created.parent.resolve(), root.resolve())
        self.assertEqual(list(root.iterdir()), [])
        self.assertEqual(list(alias.iterdir()), [])

    def test_python_expected_failure_and_unexpected_success_outcomes(self):
        for mode in ["expected", "unexpected"]:
            root = self.root / mode
            root.mkdir()
            source = """import unittest
from test_temp import TestCase,TemporaryDirectory
class Case(TestCase):
 @unittest.expectedFailure
 def test_body(self):
  TemporaryDirectory()
  if MODE=='expected': self.fail('expected failure')
unittest.main()
""".replace("MODE", repr(mode))
            env = dict(os.environ, DEVSCOUT_TEST_TMP_ROOT=str(root), DEVSCOUT_TEST_KEEP_FAILED="1", PYTHONPATH=str(CHECKER.parent))
            result = subprocess.run([sys.executable, "-c", source], env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode == 0, mode == "expected", result)
            self.assertEqual(bool(list(root.iterdir())), mode == "unexpected", result)


def selftest():
    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(CheckerTests))
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    sys.exit(selftest())
