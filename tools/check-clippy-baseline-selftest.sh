#!/bin/sh
set -eu

self_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$self_dir/.."
selftest_git=$(python3 - <<'PYGIT'
import os
import shutil
import subprocess
import sys

env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
if sys.platform == "darwin":
    print(subprocess.check_output(["xcrun", "--find", "git"], env=env, text=True).strip())
else:
    git = shutil.which("git")
    if git is None:
        sys.exit("check-clippy-baseline-selftest: cannot select git")
    print(git)
PYGIT
) || exit 1
. "$self_dir/selftest-git-environment.sh"
selftest_clear_git_environment "check-clippy-baseline-selftest" "$selftest_git" || exit 1
if [ "${SELFTEST_GIT_ISOLATION_CHILD:-}" != 1 ]; then
  python3 "$self_dir/selftest-git-isolation.py" "$self_dir/check-clippy-baseline-selftest.sh" "${BASH:-sh}" || exit 1
fi
python3 - "$PWD" "$selftest_git" <<'PYTEST'
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = Path(sys.argv[1])
sys.path.insert(0, str(ROOT / "tools"))
import test_temp
ENV = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
ENV.pop("CARGO_TARGET_DIR", None)
if sys.platform == "darwin":
    git = sys.argv[2]
    ENV["PATH"] = str(Path(git).parent) + os.pathsep + ENV["PATH"]


def warning(path="tests/check.rs", code="clippy::type_complexity", line=4):
    return {"reason": "compiler-message", "message": {
        "level": "warning", "code": {"code": code}, "message": "simplify this type",
        "spans": [{"is_primary": True, "file_name": path, "line_start": line,
                   "column_start": 7}]}}


def stream(*messages):
    return "".join(json.dumps(message) + "\n" for message in
                   (*messages, {"reason": "build-finished", "success": True}))


class BaselineTests(test_temp.TestCase):
    driver_shell = "sh"

    def setUp(self):
        self.temp = test_temp.TemporaryDirectory(prefix="clippy-selftest-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.repo = self.root / "repo with spaces"
        self.repo.mkdir()
        (self.repo / "tools").mkdir()
        for name in ("check-clippy-baseline.sh", "clippy-baseline-compare.py"):
            shutil.copyfile(ROOT / "tools" / name, self.repo / "tools" / name)
        (self.repo / "tests").mkdir()
        (self.repo / "tests/check.rs").write_text("fn main() {}\n" * 30)
        self.git("init", "-q")
        self.git("add", ".")
        self.git("commit", "-qm", "Initial fixture")
        self.base = self.git("rev-parse", "HEAD").strip()
        self.scratch = self.root / "scratch"
        self.scratch.mkdir()
        self.bin = self.root / "bin"
        self.bin.mkdir()
        cargo = self.bin / "cargo"
        cargo.write_text("#!/usr/bin/env python3\n" + r'''
import os
from pathlib import Path
import sys
import time

expected = ["clippy", "--all-targets", "--locked", "--keep-going", "--message-format=json",
            "--", "--cap-lints", "warn"]
if sys.argv[1:] != expected:
    sys.exit(90)
base = Path.cwd() != Path(os.environ["FIXTURE_REPO"])
side = "BASE" if base else "HEAD"
if base:
    target = Path(os.environ["CARGO_TARGET_DIR"])
    if not target.is_relative_to(Path(os.environ["TMPDIR"])):
        sys.exit(91)
    target.mkdir(parents=True)
    (target / "artifact").write_text("built")
if base and os.environ.get("FIXTURE_WAIT"):
    Path(os.environ["FIXTURE_WAIT"]).write_text(str(os.getpid()))
    while True:
        time.sleep(0.02)
sys.stdout.write(os.environ["FIXTURE_" + side])
sys.exit(int(os.environ.get("FIXTURE_" + side + "_EXIT", "0")))
''')
        cargo.chmod(0o755)
        self.env = dict(ENV, TMPDIR=str(self.scratch), PATH=str(self.bin) + os.pathsep + ENV["PATH"],
                        FIXTURE_REPO=str(self.repo), FIXTURE_BASE=stream(warning()),
                        FIXTURE_HEAD=stream(warning()))

    def git(self, *args):
        return subprocess.check_output(["git", "-c", "user.name=Fixture", "-c",
                                        "user.email=fixture@example.invalid", *args],
                                       cwd=self.repo, env=ENV, stderr=subprocess.PIPE, text=True)

    def run_gate(self, expected=0, base=None):
        result = subprocess.run([self.driver_shell, "tools/check-clippy-baseline.sh", base or self.base],
                                cwd=self.repo, env=self.env, capture_output=True, text=True,
                                timeout=15)
        self.assertEqual(result.returncode, expected, result.stdout + result.stderr)
        self.assertEqual(result.stderr, "")
        self.assertEqual(list(self.scratch.iterdir()), [])
        return result.stdout

    def test_equal_and_shifted_diagnostics_pass(self):
        self.env["FIXTURE_HEAD"] = stream(warning(line=200))
        output = self.run_gate()
        self.assertIn("base=1 head=1", output)

    def test_new_test_target_warning_fails_with_locations_and_counts(self):
        self.env["FIXTURE_HEAD"] = stream(warning(), warning(line=18))
        output = self.run_gate(1)
        self.assertIn("clippy::type_complexity tests/check.rs: base=1 head=2", output)
        self.assertIn("tests/check.rs:4:7: simplify this type", output)
        self.assertIn("tests/check.rs:18:7: simplify this type", output)
        self.assertIn("base=1 head=2", output)

    def test_new_file_is_not_hidden_by_a_falling_total(self):
        self.env["FIXTURE_BASE"] = stream(warning(), warning())
        self.env["FIXTURE_HEAD"] = stream(warning("tests/new.rs"))
        self.assertIn("tests/new.rs: base=0 head=1", self.run_gate(1))

    def test_reduced_count_passes(self):
        self.env["FIXTURE_HEAD"] = stream()
        self.assertIn("base=1 head=0", self.run_gate())

    def test_rename_with_spaces_tabs_and_newlines_passes(self):
        renamed = "tests/renamed \tline\ncheck.rs"
        self.git("mv", "tests/check.rs", renamed)
        self.env["FIXTURE_HEAD"] = stream(warning(renamed))
        self.assertIn("base=1 head=1", self.run_gate())

    def test_merge_base_is_used_instead_of_the_named_tip(self):
        self.git("checkout", "-qb", "other")
        (self.repo / "only-other").write_text("other")
        self.git("add", ".")
        self.git("commit", "-qm", "Other branch")
        other = self.git("rev-parse", "HEAD").strip()
        self.git("checkout", "-q", "--detach", self.base)
        self.assertIn("base=1 head=1", self.run_gate(base=other))

    def test_missing_and_unrelated_bases_are_one_line_refusals(self):
        for base in ("0" * 40, "missing-ref", "--help"):
            with self.subTest(base=base):
                self.assertEqual(self.run_gate(2, base),
                                 f"check-clippy-baseline: base {base} names no commit\n")
        self.git("checkout", "--orphan", "unrelated")
        self.git("commit", "-qm", "Unrelated root")
        output = self.run_gate(2)
        self.assertEqual(output, f"check-clippy-baseline: base {self.base} has no merge base with HEAD\n")

    def test_unreadable_streams_are_refused_on_each_side(self):
        no_code = warning()
        no_code["message"]["code"] = None
        no_span = warning()
        no_span["message"]["spans"] = []
        bad_position = warning()
        bad_position["message"]["spans"][0]["line_start"] = "4"
        invalid = ["not json\n", stream({"reason": "unknown"}), stream(no_code), stream(no_span),
                   "", json.dumps({"reason": "build-finished", "success": False}) + "\n",
                   stream() + stream(), stream() + json.dumps(warning()) + "\n",
                   "[]\n", stream(bad_position), stream({"reason": "compiler-message"}),
                   stream({"reason": "compiler-message", "message": {"level": "error"}})]
        for side in ("BASE", "HEAD"):
            for value in invalid:
                with self.subTest(side=side, value=value):
                    original = self.env["FIXTURE_" + side]
                    self.env["FIXTURE_" + side] = value
                    output = self.run_gate(2)
                    self.assertTrue(output.startswith(
                        f"check-clippy-baseline: unreadable run at {side.lower()}: "), output)
                    self.assertEqual(len(output.splitlines()), 1)
                    self.env["FIXTURE_" + side] = original
            self.env["FIXTURE_" + side + "_EXIT"] = "101"
            self.assertIn(f"unreadable run at {side.lower()}:", self.run_gate(2))
            del self.env["FIXTURE_" + side + "_EXIT"]

    def test_artifacts_and_build_scripts_are_readable(self):
        self.env["FIXTURE_HEAD"] = stream({"reason": "compiler-artifact"},
                                          {"reason": "build-script-executed"}, warning())
        self.run_gate()

    def test_unicode_in_a_json_message_is_not_a_record_separator(self):
        message = warning()
        message["message"]["message"] = "simplify\u2028this type"
        self.env["FIXTURE_HEAD"] = stream(message).replace("\\u2028", "\u2028")
        self.run_gate()

    def test_git_failures_are_named_and_hide_git_stderr(self):
        real_git = shutil.which("git", path=ENV["PATH"])
        stub = self.bin / "git"
        for operation, reason in (("diff", "cannot read renamed paths"),
                                  ("archive", "cannot archive merge base")):
            stub.write_text("#!/usr/bin/env python3\n" +
                            "import os, sys\n" +
                            f"if sys.argv[1] == {operation!r}:\n" +
                            "    print('fatal: simulated failure', file=sys.stderr)\n" +
                            "    sys.exit(128)\n" +
                            f"os.execv({real_git!r}, [{real_git!r}, *sys.argv[1:]])\n")
            stub.chmod(0o755)
            self.assertEqual(self.run_gate(2), f"check-clippy-baseline: {reason}\n")

    def test_missing_cargo_is_a_refusal(self):
        (self.bin / "cargo").write_text("#!/bin/sh\nexit 127\n")
        self.assertIn("unreadable run at base:", self.run_gate(2))

    def test_concurrent_checks_keep_their_temporary_folders_separate(self):
        def run():
            return subprocess.run([self.driver_shell, "tools/check-clippy-baseline.sh", self.base],
                                  cwd=self.repo, env=self.env, capture_output=True, text=True,
                                  timeout=15)
        with ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(lambda _: run(), range(2)))
        for result in results:
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual(result.stderr, "")
        self.assertEqual(list(self.scratch.iterdir()), [])

    def test_signal_before_the_shell_records_its_child_still_reaps_it(self):
        driver = self.repo / "tools/check-clippy-baseline.sh"
        driver.write_text(driver.read_text().replace(
            "runner=$!", 'printf "%s" "$!" > "$FIXTURE_RUNNER_PID"; kill -INT $$\nrunner=$!'))
        pid_file = self.root / "runner-pid"
        ready = self.root / "cargo-pid"
        self.env["FIXTURE_RUNNER_PID"] = str(pid_file)
        self.env["FIXTURE_WAIT"] = str(ready)
        for attempt in range(20):
            with self.subTest(attempt=attempt):
                process = subprocess.Popen(
                    [self.driver_shell, "tools/check-clippy-baseline.sh", self.base],
                    cwd=self.repo, env=self.env, stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE, text=True)
                try:
                    stdout, stderr = process.communicate(timeout=10)
                    self.assertEqual(process.returncode, 130, stdout + stderr)
                    self.assertEqual(stderr, "")
                    with self.assertRaises(ProcessLookupError):
                        os.kill(int(pid_file.read_text()), 0)
                    if ready.exists():
                        with self.assertRaises(ProcessLookupError):
                            os.kill(int(ready.read_text()), 0)
                    self.assertEqual(list(self.scratch.iterdir()), [])
                finally:
                    if process.poll() is None:
                        for path in (pid_file, ready):
                            if path.exists():
                                try:
                                    os.kill(int(path.read_text()), signal.SIGTERM)
                                except ProcessLookupError:
                                    pass
                        process.kill()
                        process.communicate(timeout=8)
                    pid_file.unlink(missing_ok=True)
                    ready.unlink(missing_ok=True)

    def test_signal_during_process_creation_still_reaps_the_child(self):
        pid_file = self.root / "spawned-pid"
        program = """
import importlib.util
import os
from pathlib import Path
import signal
import subprocess
import sys
spec = importlib.util.spec_from_file_location("baseline", sys.argv[1])
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
original = subprocess.Popen

def interrupted_spawn(*args, **kwargs):
    child = original(*args, **kwargs)
    Path(sys.argv[2]).write_text(str(child.pid))
    os.kill(os.getpid(), signal.SIGTERM)
    return child

subprocess.Popen = interrupted_spawn
module.Runner().run([sys.executable, "-c", "import time; time.sleep(30)"], "failed")
"""
        result = subprocess.run([sys.executable, "-c", program,
                                 str(self.repo / "tools/clippy-baseline-compare.py"), str(pid_file)],
                                env=self.env, capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 143, result.stderr)
        pid = int(pid_file.read_text())
        try:
            with self.assertRaises(ProcessLookupError):
                os.kill(pid, 0)
        finally:
            try:
                os.killpg(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass

    def test_interrupts_remove_the_base_and_target_and_stop_cargo(self):
        for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
            with self.subTest(signal=sig):
                ready = self.root / "ready"
                self.env["FIXTURE_WAIT"] = str(ready)
                process = subprocess.Popen([self.driver_shell, "tools/check-clippy-baseline.sh", self.base],
                                           cwd=self.repo, env=self.env, stdout=subprocess.PIPE,
                                           stderr=subprocess.PIPE, text=True)
                try:
                    deadline = time.monotonic() + 8
                    while not ready.exists() and process.poll() is None and time.monotonic() < deadline:
                        time.sleep(0.02)
                    self.assertTrue(ready.exists(), "base cargo did not start")
                    cargo_pid = int(ready.read_text())
                    process.send_signal(sig)
                    stdout, stderr = process.communicate(timeout=8)
                    self.assertEqual(process.returncode, 128 + sig, stdout + stderr)
                    self.assertEqual(stderr, "")
                    self.assertEqual(list(self.scratch.iterdir()), [])
                    with self.assertRaises(ProcessLookupError):
                        os.kill(cargo_pid, 0)
                finally:
                    if process.poll() is None:
                        process.kill()
                        process.communicate()
                    ready.unlink(missing_ok=True)


suite = unittest.TestSuite()
for shell in ("sh", "dash", "bash"):
    if shutil.which(shell, path=ENV["PATH"]) is None:
        print(f"SKIP shell {shell}: unavailable", flush=True)
        continue
    shell_tests = type(f"BaselineTests_{shell}", (BaselineTests,), {"driver_shell": shell})
    suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(shell_tests))
result = unittest.TextTestRunner(verbosity=2).run(suite)
sys.exit(not result.wasSuccessful())
PYTEST
