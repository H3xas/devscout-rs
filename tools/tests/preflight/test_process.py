from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import signal
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import Mock, patch

from support import TOOLS
from preflight_input import Runner


def wait_for_ready_pid(ready: Path, deadline: float) -> int | None:
    while time.monotonic() < deadline:
        try:
            record = ready.read_bytes()
        except FileNotFoundError:
            record = b""
        if re.fullmatch(rb"[1-9][0-9]{0,9}\n", record):
            pid = int(record)
            if pid <= 2**31 - 1:
                return pid if time.monotonic() < deadline else None
        time.sleep(0.01)
    return None


class ProcessTests(unittest.TestCase):
    def test_wait_for_ready_pid_rejects_incomplete_publications(self):
        with tempfile.TemporaryDirectory() as temp:
            ready = Path(temp) / "ready"
            publications = iter((b"", b"12", b"12x\n", b"0\n", b"2147483648\n", b"12345\n"))

            def publish(_interval):
                ready.write_bytes(next(publications))

            with patch.object(time, "monotonic", return_value=0), patch.object(time, "sleep", side_effect=publish) as poll:
                self.assertEqual(wait_for_ready_pid(ready, 8), 12345)
            self.assertEqual(poll.call_count, 6)

    def test_wait_for_ready_pid_times_out_on_unterminated_numeric_prefix(self):
        with tempfile.TemporaryDirectory() as temp:
            ready = Path(temp) / "ready"
            ready.write_bytes(b"12")
            with patch.object(time, "monotonic", side_effect=[0, 8]), patch.object(time, "sleep") as poll:
                self.assertIsNone(wait_for_ready_pid(ready, 8))
            poll.assert_called_once_with(0.01)

    def test_child_exit_between_timeout_and_kill_preserves_signal_status(self):
        runner = Runner()
        runner.child = Mock(pid=12345)
        runner.child.wait.side_effect = [subprocess.TimeoutExpired("fixture", 5), 0]
        with patch("preflight_input.signal.signal"), patch("preflight_input.os.killpg", side_effect=[None, ProcessLookupError(), ProcessLookupError()]):
            with self.assertRaises(SystemExit) as stopped:
                runner.interrupt(signal.SIGTERM, None)
        self.assertEqual(stopped.exception.code, 143)

    def test_descendant_is_stopped_when_its_parent_exits_on_term(self):
        with tempfile.TemporaryDirectory() as temp:
            ready = Path(temp) / "ready"
            program = """
import sys
sys.path.insert(0,sys.argv[1])
from preflight_input import Runner
child="import os,signal,sys,time; from pathlib import Path; signal.signal(signal.SIGTERM,signal.SIG_IGN); Path(sys.argv[1]).write_text(str(os.getpid()));\\nwhile True:\\n Path(sys.argv[1]+'-heartbeat').write_text(str(time.monotonic_ns())); time.sleep(0.01)"
parent="import subprocess,sys,time; subprocess.Popen([sys.executable,'-c',sys.argv[1],sys.argv[2]]); time.sleep(30)"
Runner().run([sys.executable,'-c',parent,child,sys.argv[2]],'fixture descendant')
"""
            process = subprocess.Popen([sys.executable, "-c", program, str(TOOLS), str(ready)], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                deadline = time.monotonic() + 8
                while not ready.exists() and time.monotonic() < deadline:
                    time.sleep(0.01)
                self.assertTrue(ready.exists())
                process.terminate()
                out, err = process.communicate(timeout=8)
                self.assertEqual(process.returncode, 143, out + err)
                heartbeat = Path(str(ready) + "-heartbeat")
                before = heartbeat.read_bytes()
                time.sleep(0.15)
                self.assertEqual(heartbeat.read_bytes(), before)
            finally:
                if ready.exists():
                    try:
                        os.kill(int(ready.read_text()), signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                if process.poll() is None:
                    process.kill()
                    process.communicate(timeout=5)

    def test_shell_launch_race_keeps_stop_record_until_child_is_reaped(self):
        for wrapper, script in (("preflight.sh", "preflight.py"), ("check-clippy-baseline.sh", "clippy-baseline-compare.py")):
            for attempt in range(3):
                with self.subTest(wrapper=wrapper, attempt=attempt), tempfile.TemporaryDirectory() as temp:
                    root = Path(temp)
                    (root / "tools").mkdir()
                    (root / "scratch").mkdir()
                    shell = (TOOLS / wrapper).read_text().replace("runner=$!", 'printf "%s" "$!" > "$FIXTURE_PID"; kill -INT $$\nrunner=$!')
                    (root / "tools" / wrapper).write_text(shell)
                    shutil.copyfile(TOOLS / "preflight_input.py", root / "tools/preflight_input.py")
                    work_arg = "1" if script == "preflight.py" else "2"
                    (root / "tools" / script).write_text("import sys\nfrom pathlib import Path\nfrom preflight_input import Runner\n" +
                        f"Runner(Path(sys.argv[{work_arg}])/'stop').run([sys.executable,'-c','import time; time.sleep(30)'],'fixture')\n")
                    env = dict(os.environ, TMPDIR=str(root / "scratch"), FIXTURE_PID=str(root / "pid"))
                    result = subprocess.run(["sh", str(root / "tools" / wrapper), "HEAD"], env=env,
                                            capture_output=True, timeout=10)
                    self.assertEqual(result.returncode, 130, result.stdout + result.stderr)
                    with self.assertRaises(ProcessLookupError):
                        os.kill(int((root / "pid").read_text()), 0)
                    self.assertEqual(list((root / "scratch").iterdir()), [])

    def test_spawn_race_reaps_child_before_return(self):
        with tempfile.TemporaryDirectory() as temp:
            pid_file = Path(temp) / "pid"
            program = """
import os, signal, subprocess, sys
from pathlib import Path
sys.path.insert(0, sys.argv[1])
from preflight_input import Runner
original = subprocess.Popen
def spawn(*args, **kwargs):
    child = original(*args, **kwargs)
    Path(sys.argv[2]).write_text(str(child.pid))
    os.kill(os.getpid(), signal.SIGTERM)
    return child
subprocess.Popen = spawn
Runner().run([sys.executable, '-c', 'import time; time.sleep(30)'], 'fixture')
"""
            result = subprocess.run([sys.executable, "-c", program, str(TOOLS), str(pid_file)], capture_output=True, timeout=15)
            self.assertEqual(result.returncode, 143, result.stderr)
            with self.assertRaises(ProcessLookupError):
                os.kill(int(pid_file.read_text()), 0)

    def test_interrupts_reap_base_and_candidate_children_before_cleanup(self):
        for side in ("base", "candidate"):
            for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
                with self.subTest(side=side, signal=sig), tempfile.TemporaryDirectory() as temp:
                    child_program = r"""
import os, sys, time
from pathlib import Path
ready = Path(sys.argv[1])
staged = ready.with_suffix(".tmp")
staged.write_bytes(f"{os.getpid()}\n".encode("ascii"))
staged.replace(ready)
time.sleep(30)
"""
                    program = """
import sys, tempfile
sys.path.insert(0, sys.argv[1])
from preflight_input import Runner
runner = Runner()
with tempfile.TemporaryDirectory(dir=sys.argv[2], prefix='scratch-') as work:
    runner.run([sys.executable, '-c', sys.argv[5], sys.argv[3]], sys.argv[4])
"""
                    root = Path(temp)
                    ready = root / "ready"
                    process = subprocess.Popen(
                        [sys.executable, "-c", program, str(TOOLS), temp, str(ready), side, child_program],
                        stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                    )
                    try:
                        pid = wait_for_ready_pid(ready, time.monotonic() + 8)
                        if pid is None:
                            self.fail("child did not publish a complete PID before the readiness deadline")
                        process.send_signal(sig)
                        out, err = process.communicate(timeout=10)
                        self.assertEqual(process.returncode, 128 + sig, out + err)
                        with self.assertRaises(ProcessLookupError):
                            os.kill(pid, 0)
                        self.assertEqual(list(root.glob("scratch-*")), [])
                    finally:
                        if process.poll() is None:
                            process.kill()
                            process.communicate()

    def test_parallel_runner_scratch_is_isolated(self):
        program = """
import sys,tempfile
from pathlib import Path
sys.path.insert(0, sys.argv[1])
from preflight_input import Runner
with tempfile.TemporaryDirectory(dir=sys.argv[2], prefix='comparison-') as work:
    runner=Runner()
    for side in ('base','candidate'):
        runner.run([sys.executable,'-c',"import sys; from pathlib import Path; p=Path(sys.argv[1]); p.mkdir(); (p/'artifact').write_text('built')",str(Path(work)/side)],side)
    print(work)
"""
        with tempfile.TemporaryDirectory() as temp, ThreadPoolExecutor(max_workers=2) as pool:
            def run(_):
                return subprocess.run([sys.executable, "-c", program, str(TOOLS), temp], capture_output=True, timeout=10)
            results = list(pool.map(run, range(2)))
            self.assertTrue(all(r.returncode == 0 for r in results))
            self.assertNotEqual(results[0].stdout, results[1].stdout)
            self.assertEqual(list(Path(temp).iterdir()), [])


if __name__ == "__main__":
    unittest.main()
