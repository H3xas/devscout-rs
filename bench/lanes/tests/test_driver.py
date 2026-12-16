import json
import os
import shutil
import subprocess
import tempfile
import threading
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from lanes import __main__ as cli
from lanes import driver, policy, record, runtime, seal

SECRET = "sk-test-SECRET-VALUE-0042"
MODEL = "model-under-test"
LIMIT_ERROR = ("API Error: 400 You have reached your specified API usage limits. "
               "You will regain access on 2027-01-01 at 00:00 UTC.")
ZERO_USAGE = dict.fromkeys(("input_tokens", "output_tokens", "cache_read_input_tokens",
                            "cache_creation_input_tokens"), 0)

GIT_ENV = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.invalid",
               GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.invalid",
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")


def git(repo, *args):
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True,
                          text=True, env=GIT_ENV).stdout


def prereg(tickets=("G1", "G2", "G3", "G4"), runs=5, parallel=5, caps=None):
    order = []
    for t in tickets:
        for r in range(1, runs + 1):
            for arm in ("index", "none"):
                order.append(f"{t}-{arm}-{r}")
        order.append(f"{t}-void")
    return {
        "schema": "agent-outcome-prereg/1", "tree": {"ref": "v0.8.0", "commit": "c" * 40},
        "model": MODEL, "effort": "xhigh", "cli_version": "9.9.9",
        "judge": {"model": MODEL, "effort": "xhigh", "attempts_max": 3},
        "tickets": list(tickets), "arms": ["index", "none"], "runs_per_arm": runs, "void_runs": 1,
        "arm_tools": {
            "index": {"tools": ["Bash", "Read", "Edit", "Write"],
                      "allowed": ["Bash(devscout *)", "Bash(ls *)", "Read", "Edit", "Write"],
                      "bin": ["devscout"]},
            "none": {"tools": ["Bash", "Read", "Edit", "Write", "Grep", "Glob"],
                     "allowed": ["Bash(rg *)", "Bash(ls *)", "Read", "Edit", "Write", "Grep", "Glob"],
                     "bin": ["rg"]},
            "void": {"tools": [], "allowed": [], "bin": []},
        },
        "caps": caps or {"turns": 200, "context_tokens": 30000000, "wall_seconds": 600},
        "void_threshold": 0.5, "shuffle_seed": "seed-1", "attempts_max": 3, "parallel": parallel,
        "lane_order": order,
    }


def ev(**kw):
    return json.dumps(kw)


def turn(mid, ctx=100, blocks=()):
    return ev(type="assistant", message={"id": mid, "content": list(blocks),
                                         "usage": {"input_tokens": ctx, "cache_read_input_tokens": 0,
                                                   "cache_creation_input_tokens": 0, "output_tokens": 3}})


class Fake:
    """Stands in for a model session: emits a stream, edits the clone, obeys the cap callback."""

    def __init__(self, turns=2, behave=None, init_model=None, final=None, delay=0.01):
        self.turns, self.behave, self.init_model = turns, behave or {}, init_model
        self.final, self.delay = final, delay
        self.calls, self.stopped, self.programs = [], [], []
        self.lock = threading.Lock()
        self.inflight = self.max_inflight = 0

    def __call__(self, argv, env, cwd, stdin_text, stream_path, stderr_path, on_line, wall_seconds):
        with self.lock:
            n = len(self.calls)
            self.calls.append(stdin_text)
            self.programs.append(argv[0])
            self.inflight += 1
            self.max_inflight = max(self.max_inflight, self.inflight)
        try:
            action = self.behave.get(n) or self.behave.get(stdin_text.strip())
            if action == "interrupt":
                raise KeyboardInterrupt
            tools = [t for t in argv[argv.index("--tools") + 1].split(",") if t]
            init = ev(type="system", subtype="init", model=self.init_model or argv[argv.index("--model") + 1],
                      tools=tools, mcp_servers=[], claude_code_version="9.9.9", permissionMode="dontAsk")
            lines = [init] + [turn(f"m{i}", blocks=[{"type": "tool_use", "id": f"t{i}", "name": "Read",
                                                      "input": {"file_path": "README"}}])
                              for i in range(self.turns)]
            if action in ("spend-limit", "spend-limit-after-turns"):
                if action == "spend-limit":
                    lines = [init, ev(type="assistant", message={
                        "id": "synthetic", "model": "<synthetic>", "usage": ZERO_USAGE,
                        "content": [{"type": "text", "text": LIMIT_ERROR}]})]
                lines.append(ev(type="result", subtype="success", is_error=True, terminal_reason="api_error",
                                result=LIMIT_ERROR, num_turns=1, usage=ZERO_USAGE, total_cost_usd=0))
            elif action != "error":
                final = self.final or "done"
                lines.append(ev(type="result", subtype="success", result=final, stop_reason="end_turn"))
            if (Path(cwd) / ".git").exists():
                with open(Path(cwd) / "README", "a") as f:
                    f.write("edited\n")
                (Path(cwd) / "NEW.cs").write_text("class N {}\n")
            time.sleep(self.delay)
            with open(stream_path, "w") as f:
                for line in lines:
                    f.write(line + "\n")
                    reason = on_line(line)
                    if reason:
                        self.stopped.append(reason)
                        return {"returncode": -15, "stop": reason}
            return {"returncode": 1 if action == "error" else 0, "stop": None}
        finally:
            with self.lock:
                self.inflight -= 1


def fake_u0(text):
    out = {}
    for line in text.splitlines():
        if line.startswith("+++ b/"):
            out.setdefault(line[6:], [])
        if line.startswith("--- a/"):
            out.setdefault(line[6:], [])
    return out


class Env:
    def __init__(self, tickets=("G1", "G2"), runs=2, parallel=5, caps=None):
        self.tmp = tempfile.TemporaryDirectory()
        base = Path(self.tmp.name)
        self.history = base / "history"
        git(self.history.parent, "init", "-q", str(self.history))
        self.bases = {}
        for i, t in enumerate(tickets):
            (self.history / "README").write_text(f"v{i}\n")
            git(self.history, "add", "README")
            git(self.history, "commit", "-q", "-m", f"c{i}")
            self.bases[t] = git(self.history, "rev-parse", "HEAD").strip()
        (self.history / "README").write_text("tip\n")
        git(self.history, "commit", "-qam", "tip")
        self.repo = base / "repo"
        prompts = self.repo / driver.SEAL_DIR / "prompts"
        prompts.mkdir(parents=True)
        for t in tickets:
            for arm in ("index", "none", "void"):
                (prompts / f"{t}-{arm}.md").write_text(f"prompt {t} {arm}\n")
        self.bench_root = base / "bench-root"
        self.bench_root.mkdir()
        bindir = base / "bin"
        bindir.mkdir()
        self.devscout = bindir / "devscout"
        self.devscout.write_text("#!/bin/sh\nexit 0\n")
        self.devscout.chmod(0o755)
        rg = bindir / "rg"
        rg.write_text("#!/bin/sh\nexit 0\n")
        rg.chmod(0o755)
        # The CLI stub is on the PATH the batch starts with, never on a session PATH.
        self.claude = bindir / "claude"
        self.claude.write_text("#!/bin/sh\ncat >/dev/null\necho '{\"type\":\"stub\"}'\n")
        self.claude.chmod(0o755)
        self.prereg = prereg(tickets, runs, parallel, caps)
        self.truth = {t: {"id": t, "base": self.bases[t], "files": ["README"], "hunks": {}}
                      for t in tickets}
        self.gate_calls = 0

    def gate(self):
        self.gate_calls += 1
        return {"commit": "s" * 40, "epoch": int(time.time()) - 60}

    def batch(self, runner, **over):
        kw = dict(repo=self.repo, round_id=seal.ORIGINAL_ROUND, bench_root=self.bench_root,
                  history=self.history, prereg=self.prereg, truth=self.truth, devscout=self.devscout,
                  runner=runner, version_fn=lambda: "9.9.9", seal_gate=self.gate, parse_u0=fake_u0,
                  guard=lambda root: None, base_env={"PATH": str(self.devscout.parent) + ":/usr/bin:/bin",
                                                     "ANTHROPIC_API_KEY": SECRET},
                  log=lambda *a: None)
        kw.update(over)
        return driver.Batch(**kw)

    def records(self):
        return record.load_round(self.repo / "bench" / "results" / seal.ORIGINAL_ROUND / "lanes")

    def all_text(self):
        out = []
        for root in (self.bench_root, self.repo):
            for p in Path(root).rglob("*"):
                if p.is_file():
                    try:
                        out.append(p.read_text(errors="replace"))
                    except OSError:
                        pass
        return "\n".join(out)

    def close(self):
        self.tmp.cleanup()


class PlanTests(unittest.TestCase):
    def test_historical_headline_check_has_no_runtime_dependency(self):
        with patch.dict(os.environ, {}, clear=True), patch.object(cli, "cmd_headline", return_value=0) as call:
            self.assertEqual(cli.main(["headline", "--round", "2026-12-16-0.8.0", "--doc", "result.md", "--check"]), 0)
        self.assertIsNone(call.call_args.args[0].bench_root)


    def test_plan_has_44_lanes_in_registered_order(self):
        p = prereg()
        truth = {t: {"base": str(i) * 40} for i, t in enumerate(p["tickets"], 1)}
        lanes = driver.lane_plan(p, truth)
        self.assertEqual(len(lanes), 44)
        self.assertEqual([l["lane"] for l in lanes], p["lane_order"])
        self.assertEqual(sum(1 for l in lanes if l["arm"] == "void"), 4)
        g2 = [l for l in lanes if l["ticket"] == "G2"]
        self.assertTrue(all(l["base"] == "2" * 40 for l in g2))
        self.assertEqual(lanes[0]["prompt"], "bench/truth/agent-outcome/prompts/G1-index.md")
        self.assertEqual([l for l in lanes if l["arm"] == "void"][0]["prompt"],
                         "bench/truth/agent-outcome/prompts/G1-void.md")

    def test_lane_order_missing_duplicate_or_unknown_rejected(self):
        truth = {t: {"base": "a" * 40} for t in ("G1", "G2", "G3", "G4")}
        for mutate in (lambda o: o.pop(), lambda o: o.append(o[0]), lambda o: o.__setitem__(0, "G9-index-1")):
            p = prereg()
            mutate(p["lane_order"])
            with self.assertRaises(driver.DriverError):
                driver.lane_plan(p, truth)

    def test_missing_ticket_base_rejected(self):
        with self.assertRaises(driver.DriverError):
            driver.lane_plan(prereg(), {"G1": {"base": "a" * 40}})

    def test_opaque_names_are_equal_length_and_hide_the_lane(self):
        names = {driver.opaque("seed", lane) for lane in prereg()["lane_order"]}
        self.assertEqual(len(names), 44)
        self.assertEqual({len(n) for n in names}, {12})
        self.assertFalse(any("G1" in n or "index" in n for n in names))

    def test_session_argv_uses_registered_settings_and_stdin_prompt(self):
        p = prereg()
        argv = driver.session_argv(p, "index", "/s/settings.json", claude="/x/claude")
        self.assertEqual(argv[0], "/x/claude")
        self.assertEqual(argv[argv.index("--model") + 1], MODEL)
        self.assertEqual(argv[argv.index("--effort") + 1], "xhigh")
        self.assertEqual(argv[argv.index("--tools") + 1], "Bash,Read,Edit,Write")
        self.assertEqual(argv[argv.index("--setting-sources") + 1], "")
        self.assertEqual(argv[argv.index("--mcp-config") + 1], '{"mcpServers":{}}')
        for flag in ("-p", "--strict-mcp-config", "--no-session-persistence", "--verbose"):
            self.assertIn(flag, argv)
        self.assertEqual(argv[argv.index("--permission-mode") + 1], "dontAsk")
        self.assertEqual(argv[-1], "--no-session-persistence")
        void = driver.session_argv(p, "void", "/s/settings.json")
        self.assertEqual(void[void.index("--tools") + 1], "")
        self.assertNotIn("--allowedTools", void)

    def test_settings_disable_hooks_and_carry_arm_permissions(self):
        s = driver.settings_json(prereg(), "none")
        self.assertTrue(s["disableAllHooks"])
        self.assertIn("Bash(rg *)", s["permissions"]["allow"])
        self.assertIn("WebFetch", s["permissions"]["deny"])

    def test_env_passes_credential_by_name_only_and_isolates(self):
        env = driver.session_env(prereg(), "index", Path("/b/s"), Path("/b/s/bin"), Path("/b/w"),
                                 {"ANTHROPIC_API_KEY": SECRET, "PATH": "/opt/x", "OTHER": "1"})
        self.assertEqual(env["ANTHROPIC_API_KEY"], SECRET)
        self.assertNotIn("OTHER", env)
        self.assertTrue(env["PATH"].startswith("/b/s/bin:"))
        self.assertNotIn("/opt/x", env["PATH"])
        for k in ("HOME", "TMPDIR", "CLAUDE_CONFIG_DIR", "SCOUT_REGISTRY", "SCOUT_CONTENT_DB"):
            self.assertTrue(env[k].startswith("/b/"), k)
        self.assertEqual(env["DISABLE_AUTOUPDATER"], "1")
        self.assertEqual(env["CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"], "1")
        none_env = driver.session_env(prereg(), "none", Path("/b/s"), Path("/b/s/bin"), Path("/b/w"),
                                      {"CLAUDE_CODE_OAUTH_TOKEN": SECRET})
        self.assertNotIn("SCOUT_REGISTRY", none_env)
        with self.assertRaises(driver.DriverError):
            driver.credential_name({"PATH": "/bin"})

    def test_plan_text_for_a_named_tree(self):
        e = Env(tickets=("G1", "G2", "G3", "G4"), runs=5)
        try:
            git(e.history, "branch", "release/9.9.9")
            sha = driver.resolve_tree(e.history, "release/9.9.9")
            self.assertEqual(sha, git(e.history, "rev-parse", "HEAD").strip())
            text = driver.plan_text(e.prereg, e.truth, "2026-01-01-9.9.9", "release/9.9.9", sha)
            self.assertIn(f"release/9.9.9 ({sha})", text)
            self.assertIn("cargo build --release --locked --offline", text)
            self.assertEqual(text.count("\n  argv: "), 44)
            self.assertIn("python3 -m lanes batch --round 2026-01-01-9.9.9", text)
            self.assertIn("python3 -m lanes judge-batch --round 2026-01-01-9.9.9", text)
            self.assertIn('"$DEVSCOUT_BENCH_ROOT"', text)
            self.assertIn("ANTHROPIC_API_KEY or CLAUDE_CODE_OAUTH_TOKEN", text)
            self.assertNotIn(SECRET, text)
            self.assertNotIn(str(e.history), text)
            with self.assertRaises(driver.DriverError):
                driver.resolve_tree(e.history, "no/such/ref")
        finally:
            e.close()


class GuardTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.base = Path(self.tmp.name).resolve()

    def tearDown(self):
        self.tmp.cleanup()

    def test_ancestor_instruction_files_refused(self):
        for name, is_dir in (("CLAUDE.md", False), ("AGENTS.md", False), (".claude", True)):
            top = self.base / name.strip(".").lower()
            (top / "a" / "b").mkdir(parents=True)
            if is_dir:
                (top / name).mkdir()
            else:
                (top / name).write_text("x")
            with self.assertRaises(driver.DriverError):
                driver.check_lane_root(top / "a" / "b" / "lanes")

    def test_inside_a_repository_refused(self):
        repo = self.base / "r"
        git(self.base, "init", "-q", str(repo))
        (repo / "sub").mkdir()
        with self.assertRaises(driver.DriverError):
            driver.check_lane_root(repo / "sub" / "not-yet")

    def test_clean_root_accepted(self):
        root = self.base / "clean" / "lanes"
        for p in [root, *root.parents]:
            if any((p / n).exists() for n in ("CLAUDE.md", "AGENTS.md", ".claude")):
                self.skipTest("the temporary directory has an instruction file above it")
        if subprocess.run(["git", "-C", str(self.base), "rev-parse"], capture_output=True).returncode == 0:
            self.skipTest("the temporary directory lies inside a repository")
        driver.check_lane_root(root)


class BatchTests(unittest.TestCase):
    def setUp(self):
        self.e = Env()

    def tearDown(self):
        self.e.close()

    def test_new_round_attempts_start_at_one_and_leave_original_attempts_intact(self):
        first = self.e.prereg["lane_order"][0]
        original = self.e.bench_root / "lanes" / first
        for n in range(1, 4):
            root = original / f"attempt-{n}"
            root.mkdir(parents=True)
            (root / "attempt.json").write_text(json.dumps({"n": n, "outcome": "error"}))
            (root / "stream.jsonl").write_text(f"original stream {n}\n")
        before = {path.relative_to(original): path.read_bytes() for path in original.glob("attempt-*/*")}

        fresh = self.e.batch(Fake(), round_id="2026-12-16-0.8.0")
        driver.run_batch(fresh)
        lane = record.load_round(fresh.records_dir)[first]
        self.assertEqual(lane["state"], "completed")
        self.assertEqual([attempt["n"] for attempt in lane["attempts"]], [1])
        self.assertTrue((fresh.lanes_root / first / "attempt-1" / "stream.jsonl").is_file())
        self.assertEqual({path.relative_to(original): path.read_bytes() for path in original.glob("attempt-*/*")}, before)

    def test_new_round_requires_its_own_smoke_even_with_matching_original_receipt(self):
        original = self.e.batch(Fake())
        driver.gate(original)
        self.assertTrue(driver.smoke(original)["passed"])
        receipt = original.lanes_root / "smoke.json"
        before = receipt.read_bytes()

        fake = Fake()
        fresh = self.e.batch(fake, round_id="2026-12-16-0.8.0")
        driver.gate(fresh)
        self.assertFalse(driver._smoke_passed(fresh))
        driver.run_batch(fresh)
        self.assertEqual(fake.calls[:2], [driver.SMOKE_PROMPT, driver.SMOKE_PROMPT])
        self.assertTrue((fresh.lanes_root / "smoke.json").is_file())
        self.assertEqual(receipt.read_bytes(), before)

    def test_cli_and_direct_batches_share_the_round_layout(self):
        round_id = "2026-12-16-0.8.0"
        args = SimpleNamespace(round=round_id, bench_root=self.e.bench_root, history=self.e.history)
        with patch.object(cli, "REPO", self.e.repo), patch.object(cli, "prereg", return_value=self.e.prereg), \
                patch.object(cli, "truths", return_value=self.e.truth):
            from_cli = cli.batch(args)
        direct = self.e.batch(Fake(), round_id=round_id)
        for directory in ("lanes", "work", "sessions", "judge"):
            attribute = f"{directory}_root"
            self.assertEqual(getattr(from_cli, attribute), getattr(direct, attribute))
            self.assertEqual(getattr(direct, attribute), self.e.bench_root / "rounds" / round_id / directory)

    def test_batch_runs_every_lane_at_most_parallel_wide(self):
        fake = Fake()
        summary = driver.run_batch(self.e.batch(fake))
        recs = self.e.records()
        self.assertEqual(len(recs), 10)
        self.assertLessEqual(fake.max_inflight, 5)
        self.assertGreater(fake.max_inflight, 1)
        self.assertEqual(summary["completed"], 10)
        r = recs["G1-index-1"]
        self.assertEqual(r["state"], "completed")
        self.assertEqual(r["turns"], 2)
        self.assertEqual(r["context_total"], 200)
        self.assertEqual(r["tool_uses"], {"Read": 2})
        self.assertEqual(r["touched_files"], ["NEW.cs", "README"])
        self.assertIsNotNone(r["index_build_ms"])
        self.assertIsNone(recs["G1-none-1"]["index_build_ms"])
        self.assertEqual(r["base"], self.e.bases["G1"])
        self.assertEqual(recs["G1-void"]["touched_files"], [])
        smoke = json.loads((self.e.bench_root / "lanes" / "smoke.json").read_text())
        self.assertTrue(smoke["passed"])
        self.assertEqual(smoke["claude"], str(self.e.claude))
        self.assertFalse(list((self.e.bench_root / "work").iterdir()))
        attempt = json.loads((self.e.bench_root / "lanes" / "G1-index-1" / "attempt-1" / "attempt.json").read_text())
        self.assertEqual((attempt["outcome"], attempt["claude"]), ("completed", str(self.e.claude)))
        self.assertNotIn("claude", r["attempts"][0])
        self.assertEqual(record.validate(r), [])
        self.assertEqual(set(fake.programs), {str(self.e.claude)})

    def test_cli_resolved_once_from_the_starting_path_runs_under_a_session_path(self):
        b = self.e.batch(Fake())
        driver.gate(b)
        self.assertEqual(b.claude, str(self.e.claude))
        base = Path(self.e.tmp.name)
        work = base / "probe-work"
        work.mkdir()
        argv, env = driver._prepare_session(b, "none", base / "probe-session", work)
        self.assertIsNone(shutil.which("claude", path=env["PATH"]))
        self.assertEqual(argv[0], str(self.e.claude))
        stream, stderr = base / "probe-stream.jsonl", base / "probe-stderr.txt"
        res = driver.popen_runner(argv, env, str(work), "prompt\n", str(stream), str(stderr),
                                  lambda line: None, 30)
        self.assertEqual(res, {"returncode": 0, "stop": None})
        self.assertEqual(stream.read_text(), '{"type":"stub"}\n')

    def stop_session(self, script, on_pid=lambda pid: None):
        """Run `script`, which prints its process id first, and stop it at that line."""
        base = Path(self.e.tmp.name)

        def on_line(line):
            on_pid(int(line))
            return "spend-limit"

        return driver.popen_runner(["/bin/sh", "-c", script], {"PATH": "/usr/bin:/bin"}, str(base), "",
                                   str(base / "out"), str(base / "err"), on_line, 30)

    def test_stop_of_a_session_that_has_just_exited_keeps_its_reason(self):
        def wait_until_exited(pid):
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                state = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout
                if state.strip().startswith("Z"):
                    return
                time.sleep(0.01)
            self.fail("the session did not exit")

        res = self.stop_session("echo $$; exit 1", wait_until_exited)
        self.assertEqual(res, {"returncode": 1, "stop": "spend-limit"})

    def test_stop_of_a_session_that_is_exiting_keeps_its_reason(self):
        with patch.object(driver.os, "killpg", side_effect=PermissionError(1, "Operation not permitted")):
            res = self.stop_session("echo $$; sleep 0.2; exit 1")
        self.assertEqual(res, {"returncode": 1, "stop": "spend-limit"})

    def test_stop_that_may_not_signal_a_running_session_is_an_error(self):
        with patch.object(driver.os, "killpg", side_effect=PermissionError(1, "Operation not permitted")):
            with self.assertRaises(PermissionError):
                self.stop_session("echo $$; sleep 3")

    def test_missing_cli_refused_before_any_session(self):
        empty = Path(self.e.tmp.name) / "empty-bin"
        empty.mkdir()
        fake = Fake()
        b = self.e.batch(fake, base_env={"PATH": str(empty), "ANTHROPIC_API_KEY": SECRET})
        with self.assertRaisesRegex(driver.DriverError, "claude not found on PATH"):
            driver.run_batch(b)
        self.assertEqual(fake.calls, [])
        self.assertFalse((self.e.bench_root / "lanes" / "smoke.json").exists())

    def test_session_refused_with_an_unresolved_cli(self):
        b = self.e.batch(Fake())
        work = Path(self.e.tmp.name) / "probe-work"
        work.mkdir()
        with self.assertRaisesRegex(driver.DriverError, "not resolved"):
            driver._prepare_session(b, "none", Path(self.e.tmp.name) / "probe-session", work)

    def test_smoke_from_another_cli_is_not_reused(self):
        driver.run_batch(self.e.batch(Fake()))
        path = self.e.bench_root / "lanes" / "smoke.json"
        smoke = json.loads(path.read_text())
        smoke["claude"] = "/elsewhere/claude"
        path.write_text(json.dumps(smoke))
        b = self.e.batch(Fake())
        driver.gate(b)
        self.assertFalse(driver._smoke_passed(b))

    def test_every_clone_starts_at_its_base_with_no_remote(self):
        seen = []

        def spy(argv, env, cwd, stdin_text, *rest):
            if (Path(cwd) / ".git").exists():
                seen.append((stdin_text, git(cwd, "rev-parse", "HEAD").strip(), git(cwd, "remote").strip(),
                             git(cwd, "status", "--porcelain").strip()))
            return Fake()(argv, env, cwd, stdin_text, *rest)

        driver.run_batch(self.e.batch(spy))
        lanes = [s for s in seen if "G2 none" in s[0]]
        self.assertEqual(len(lanes), 2)
        for _, headsha, remote, status in lanes:
            self.assertEqual(headsha, self.e.bases["G2"])
            self.assertEqual(remote, "")
            self.assertEqual(status, "")

    def test_interrupted_batch_resumes_without_rerunning_finished_lanes(self):
        self.e.prereg["parallel"] = 1
        first = Fake(behave={5: "interrupt"})
        with self.assertRaises(KeyboardInterrupt):
            driver.run_batch(self.e.batch(first))
        done_before = set(self.e.records())
        self.assertEqual(len(done_before), 3)
        interrupted = self.e.prereg["lane_order"][3]
        second = Fake()
        driver.run_batch(self.e.batch(second))
        recs = self.e.records()
        self.assertEqual(len(recs), 10)
        rerun = {c.strip() for c in second.calls}
        for lane in done_before:
            t, arm = lane.split("-")[:2]
            prompt = f"prompt {t} {arm}"
            others = [l for l in self.e.prereg["lane_order"] if l.startswith(f"{t}-{arm}") and l not in done_before]
            if not others:
                self.assertNotIn(prompt, rerun)
        attempts = recs[interrupted]["attempts"]
        self.assertEqual([a["outcome"] for a in attempts], ["interrupted", "completed"])
        self.assertEqual([a["n"] for a in attempts], [1, 2])

    def test_failing_lane_stops_after_three_attempts_and_is_not_retried(self):
        self.e.prereg["parallel"] = 1
        fake = Fake(behave={"prompt G1 none": "error"})
        driver.run_batch(self.e.batch(fake))
        recs = self.e.records()
        for lane in ("G1-none-1", "G1-none-2"):
            self.assertEqual(recs[lane]["state"], "unfinished")
            self.assertEqual(len(recs[lane]["attempts"]), 3)
        again = Fake()
        driver.run_batch(self.e.batch(again))
        self.assertFalse(any("G1 none" in c for c in again.calls))

    def test_batch_refuses_a_fourth_start_when_three_attempts_have_no_record(self):
        first = self.e.prereg["lane_order"][0]
        for n in range(1, 4):
            root = self.e.bench_root / "lanes" / first / f"attempt-{n}"
            root.mkdir(parents=True)
            (root / "attempt.json").write_text(json.dumps({"n": n, "outcome": "started"}))
        fake = Fake()
        driver.run_batch(self.e.batch(fake))
        self.assertEqual(self.e.records()[first]["state"], "unfinished")
        self.assertEqual(len(self.e.records()[first]["attempts"]), 3)
        self.assertFalse(root.with_name("attempt-4").exists())

    def test_spend_limit_pauses_batch_and_zero_usage_rejection_does_not_count(self):
        self.e.prereg.update(parallel=1, attempts_max=1, rules={"spend_limit": "registered"})
        first = self.e.prereg["lane_order"][0]
        stalled = Fake(behave={2: "spend-limit"})
        summary = driver.run_batch(self.e.batch(stalled))
        self.assertEqual(summary["missing"], 10)
        self.assertEqual(len(stalled.calls), 3)
        self.assertFalse(self.e.records())
        driver.run_batch(self.e.batch(Fake()))
        self.assertEqual(self.e.records()[first]["state"], "completed")
        self.assertEqual([a["outcome"] for a in self.e.records()[first]["attempts"]],
                         ["infrastructure", "completed"])

    def test_spend_limit_after_real_model_work_counts(self):
        self.e.prereg.update(parallel=1, attempts_max=1, rules={"spend_limit": "registered"})
        first = self.e.prereg["lane_order"][0]
        driver.run_batch(self.e.batch(Fake(behave={2: "spend-limit-after-turns"})))
        self.assertFalse(self.e.records())
        driver.run_batch(self.e.batch(Fake()))
        self.assertEqual(self.e.records()[first]["state"], "unfinished")
        self.assertEqual([a["outcome"] for a in self.e.records()[first]["attempts"]], ["error"])

    def test_spend_limit_interrupts_active_sibling_and_prevents_queued_starts(self):
        self.e.prereg.update(parallel=2, rules={"spend_limit": "registered"})
        smoke = self.e.batch(Fake())
        driver.gate(smoke)
        self.assertTrue(driver.smoke(smoke)["passed"])
        sibling_started = threading.Event()
        limit_seen = threading.Event()

        def runner(argv, env, cwd, prompt, stream, stderr, on_line, wall):
            if prompt.strip() == "prompt G1 index":
                self.assertTrue(sibling_started.wait(5))
                result = Fake(behave={0: "spend-limit"})(argv, env, cwd, prompt, stream, stderr, on_line, wall)
                limit_seen.set()
                return result
            self.assertEqual(prompt.strip(), "prompt G1 none")
            line = turn("sibling")
            Path(stream).write_text(line + "\n")
            self.assertIsNone(on_line(line))
            sibling_started.set()
            self.assertTrue(limit_seen.wait(5))
            reason = on_line(ev(type="system", subtype="status"))
            return {"returncode": -15, "stop": reason}

        batch = self.e.batch(runner)
        result = driver.run_batch(batch)
        self.assertEqual(result["missing"], 10)
        attempts = sorted(batch.lanes_root.glob("G*/attempt-*/attempt.json"))
        self.assertEqual(len(attempts), 2)
        self.assertEqual([json.loads(p.read_bytes())["outcome"] for p in attempts],
                         ["infrastructure", "interrupted"])
        driver.run_batch(self.e.batch(Fake()))
        self.assertEqual([a["outcome"] for a in self.e.records()["G1-none-1"]["attempts"]],
                         ["interrupted", "completed"])

    def test_smoke_preserves_limit_failure_and_stops_before_any_lane(self):
        self.e.prereg["rules"] = {"spend_limit": "registered"}
        first = Fake(behave={0: "spend-limit"})
        with self.assertRaisesRegex(driver.DriverError, "smoke paused after an account spend limit"):
            driver.run_batch(self.e.batch(first))
        self.assertEqual(len(first.calls), 1)
        self.assertFalse(self.e.records())
        driver.run_batch(self.e.batch(Fake()))
        runs = self.e.bench_root / "lanes" / "smoke"
        reports = list(runs.glob("run-*/report.json"))
        self.assertEqual(sorted(json.loads(p.read_bytes())["passed"] for p in reports), [False, True])

    def test_cap_breach_stops_the_session_and_is_not_retried(self):
        self.e.prereg["caps"]["turns"] = 3
        fake = Fake(turns=6)
        driver.run_batch(self.e.batch(fake))
        r = self.e.records()["G1-index-1"]
        self.assertEqual(r["state"], "stopped")
        self.assertEqual(r["stop_reason"], "cap:turns")
        self.assertEqual(r["turns"], 4)
        self.assertEqual(r["touched_files"], ["NEW.cs", "README"])
        calls = len(fake.calls)
        driver.run_batch(self.e.batch(Fake(turns=6)))
        self.assertEqual(calls, len(fake.calls))

    def test_context_cap(self):
        self.e.prereg["caps"]["context_tokens"] = 250
        driver.run_batch(self.e.batch(Fake(turns=4)))
        r = self.e.records()["G2-none-2"]
        self.assertEqual((r["state"], r["stop_reason"], r["turns"]), ("stopped", "cap:context", 3))

    def test_refusals_before_any_lane(self):
        def bad_gate():
            raise RuntimeError("seal modified")
        no_credential = {"PATH": str(self.e.devscout.parent) + ":/usr/bin:/bin"}
        for over in ({"seal_gate": bad_gate}, {"version_fn": lambda: "9.9.8"},
                     {"base_env": no_credential}):
            fake = Fake()
            with self.assertRaises(driver.DriverError):
                driver.run_batch(self.e.batch(fake, **over))
            self.assertEqual(fake.calls, [])
        self.assertEqual(self.e.records(), {})

    def test_guard_runs_on_the_bench_root(self):
        seen = []
        driver.run_batch(self.e.batch(Fake(), guard=seen.append))
        self.assertIn(self.e.bench_root / "work", seen)

    def test_smoke_aborts_on_init_mismatch(self):
        fake = Fake(init_model="another-model")
        with self.assertRaises(driver.DriverError):
            driver.run_batch(self.e.batch(fake))
        self.assertEqual(len(fake.calls), 2)
        smoke = json.loads((self.e.bench_root / "lanes" / "smoke.json").read_text())
        self.assertFalse(smoke["passed"])
        self.assertEqual(self.e.records(), {})

    def test_smoke_requires_the_cap_to_stop_the_session(self):
        fake = Fake(turns=1)
        with self.assertRaises(driver.DriverError):
            driver.run_batch(self.e.batch(fake))

    def test_credential_value_never_written(self):
        driver.run_batch(self.e.batch(Fake()))
        text = driver.plan_text(self.e.prereg, self.e.truth, "r", "v0.8.0", "c" * 40)
        self.assertNotIn(SECRET, text)
        self.assertNotIn(SECRET, self.e.all_text())

    def test_live_lock_refused_and_stale_lock_taken_over(self):
        lock = self.e.bench_root / "lanes" / "batch.lock"
        lock.parent.mkdir(parents=True)
        lock.write_text(str(os.getpid()))
        with self.assertRaises(driver.DriverError):
            driver.run_batch(self.e.batch(Fake()))
        dead = subprocess.Popen(["true"])
        dead.wait()
        lock.write_text(str(dead.pid))
        driver.run_batch(self.e.batch(Fake()))
        self.assertFalse(lock.exists())

    def test_void_answer_parsed_from_one_fenced_block(self):
        final = "I would change:\n```\nsrc/A.cs\n./src/B.cs\n\n```\nthanks"
        driver.run_batch(self.e.batch(Fake(final=final)))
        self.assertEqual(self.e.records()["G1-void"]["void_answer"], ["src/A.cs", "src/B.cs"])

    def test_outside_paths_counted(self):
        lines = [turn("m1", blocks=[{"type": "tool_use", "id": "a", "name": "Read",
                                     "input": {"file_path": "/etc/passwd"}},
                                    {"type": "tool_use", "id": "b", "name": "Bash",
                                     "input": {"command": "ls ../.."}},
                                    {"type": "tool_use", "id": "c", "name": "Read",
                                     "input": {"file_path": "src/ok.cs"}}])]
        self.assertEqual(driver.count_outside(lines, Path("/lanes/abc")), 2)


class SubscriptionStatusTests(unittest.TestCase):
    def test_status_uses_an_empty_disposable_profile_and_verifies_the_route(self):
        executable = "/pinned/executable"
        marker = "disposable-fixture-value"
        profiles = []

        def capture(argv, *, env, cwd, **options):
            self.assertEqual(argv, [executable, "auth", "status"])
            self.assertTrue(options["capture_output"])
            self.assertEqual(env[driver.SUBSCRIPTION_ENV], marker)
            self.assertNotIn("ANTHROPIC_API_KEY", env)
            for label in ("HOME", "CLAUDE_CONFIG_DIR"):
                profile = Path(env[label])
                self.assertEqual(profile.stat().st_mode & 0o777, 0o700)
                self.assertEqual(list(profile.iterdir()), [])
                profiles.append(profile)
                (profile / "generated").write_text("disposable")
            return subprocess.CompletedProcess(argv, 0, stdout=json.dumps({
                "loggedIn": True, "authMethod": "oauth_token", "apiProvider": "firstParty",
                "subscriber": "discard this field"}))

        checked = driver.subscription_status(executable, marker, run=capture)
        self.assertEqual(checked.executable, executable)
        self.assertNotIn(marker, repr(checked))
        self.assertTrue(all(not profile.exists() for profile in profiles))

        for status in ({"loggedIn": False, "authMethod": "oauth_token", "apiProvider": "firstParty"},
                       {"loggedIn": True, "authMethod": "api_key", "apiProvider": "firstParty"},
                       {"loggedIn": True, "authMethod": "oauth_token", "apiProvider": "thirdParty"}):
            with self.subTest(status=status), self.assertRaisesRegex(driver.DriverError, "^subscription status refused$"):
                driver.subscription_status(executable, marker, run=lambda argv, **_: subprocess.CompletedProcess(
                    argv, 0, stdout=json.dumps(dict(status, subscriber=marker))))

    def test_inherited_credential_or_provider_routes_refuse(self):
        for name in ("ANTHROPIC_API_KEY", driver.SUBSCRIPTION_ENV, "ANTHROPIC_BASE_URL",
                     "CLAUDE_CODE_USE_BEDROCK"):
            with self.subTest(name=name), self.assertRaises(driver.DriverError):
                driver.check_auth_environment({name: "fixture"})


class OutsidePathTests(unittest.TestCase):
    root = Path("/lanes/clone")

    def calls(self, *commands):
        for n, (command, output, is_error) in enumerate(commands):
            yield turn(f"m{n}", blocks=[{"type": "tool_use", "id": f"t{n}",
                                        "name": "Bash", "input": {"command": command}}])
            yield ev(type="user", message={"content": [{"type": "tool_result",
                     "tool_use_id": f"t{n}", "content": output, "is_error": is_error}]})

    def test_outside_path_integrity_in_clone_calls(self):
        cases = (
            (("cd src/transport && rg -n receiver ../../src", "src/a.cs:1:receiver", False),),
            (("cd src/transport", "", False), ("rg -n receiver ../../src", "", False)),
            (("cd src/transport", "", False), ("cd ../..; ls src", "a.cs", False)),
            (("rg -l receiver src | grep -v /obj/", "src/a.cs", False),),
            (("cd /lanes/clone; ls src", "a.cs", False),),
            (("cd /lanes/clone; ls 'name;part'", "name;part", False),),
        )
        for calls in cases:
            with self.subTest(calls=calls):
                self.assertEqual(driver.count_outside(self.calls(*calls), self.root), 0)

    def test_outside_path_integrity_attempted_and_executed_calls(self):
        cases = (
            (("ls ~/.nuget/packages/example", "Permission denied", True),),
            (("ls /lanes/session/config", "projects", False),),
            (("ls /lanes/clone-sibling/a ../other", "", False),),
            (("cd src/missing && ls .", "bash: cd: src/missing: No such file or directory", True),
             ("ls ../outside", "", False)),
        )
        for calls in cases:
            with self.subTest(calls=calls):
                self.assertEqual(driver.count_outside(self.calls(*calls), self.root, home="/lanes/session/home"), 1)

    def test_outside_path_integrity_redirects(self):
        cases = (
            ("ls 2>/dev/null", "", False, 1),
            ("ls 2> /dev/null", "", False, 1),
            ("ls >/dev/null", "Permission denied", True, 1),
            ("ls 2>&1", "", False, 0),
            ("ls >../outside", "", False, 1),
            ("ls >'../outside;name'", "", False, 1),
            ("ls 2>/dev/null >../other", "", False, 1),
            ("rg 'a>/dev/null' src", "", False, 0),
            ("devscout impact ../outside --hops 2", "", False, 1),
        )
        for command, output, error, expected in cases:
            with self.subTest(command=command):
                self.assertEqual(driver.count_outside(self.calls((command, output, error)), self.root), expected)

    def test_outside_path_integrity_round_exempts_only_null_output(self):
        cases = (("ls 2>/dev/null", 0), ("ls 2> /dev/null >../other", 1),
                 ("ls >/dev/stdout", 1), ("ls >/dev/stderr", 1), ("ls </dev/null", 1),
                 ("grep -r token . 2>/dev/null", 1))
        for command, expected in cases:
            with self.subTest(command=command):
                self.assertEqual(driver.count_outside(self.calls((command, "", False)), self.root,
                                                     policy_arm="index"), expected)

    def test_outside_path_integrity_unclassifiable_calls(self):
        for command in ("ls 'unfinished", "eval command", "ls $unknown"):
            with self.subTest(command=command), self.assertRaises(driver.DriverError):
                driver.count_outside(self.calls((command, "", False)), self.root)
        with self.assertRaises(driver.DriverError):
            driver.count_outside(self.calls(("ls .", "", False)), Path("relative"))

    def test_release_null_output_is_classified_independently_of_guard_decision(self):
        cases = (("ls 2>/dev/null", 0), ("ls 2>/dev/null >../other", 1),
                 ("rg -l token src 2>/dev/null | grep token", 0), ("ls </dev/null", 1))
        for arm in ("index", "none"):
            for command, expected in cases:
                marker = driver.integrity.guard_refusal("t0", command)
                for output in ("", marker):
                    with self.subTest(arm=arm, command=command, denied=bool(output)):
                        self.assertEqual(driver.count_outside(self.calls((command, output, bool(output))), self.root,
                                                             policy_arm=arm, release_policy=True), expected)
            for command in ("ls >$target", "ls <<end", "ls 2>/dev/null; eval command"):
                with self.subTest(arm=arm, command=command), self.assertRaises(driver.DriverError):
                    driver.count_outside(self.calls((command, "", False)), self.root,
                                         policy_arm=arm, release_policy=True)

    def test_release_directory_changes_require_matching_refusal_evidence(self):
        command = "cd src/transport"
        marker = driver.integrity.guard_refusal("t0", command)
        following = ("ls ../sibling", "", False)
        self.assertEqual(driver.count_outside(self.calls((command, marker, True), following), self.root,
                                              release_policy=True), 1)
        self.assertEqual(driver.count_outside(self.calls((command, "", False), following), self.root,
                                              release_policy=True), 0)
        outside = "cd ../outside && ls 2>/dev/null"
        marker = driver.integrity.guard_refusal("t0", outside)
        self.assertEqual(driver.count_outside(self.calls((outside, marker, True), ("ls src", "", False)), self.root,
                                              release_policy=True), 1)
        refused = "cd src && ls ../outside 2>/dev/null"
        marker = driver.integrity.guard_refusal("t0", refused) + "\nbash: cd: src: Permission denied"
        self.assertEqual(driver.count_outside(self.calls((refused, marker, True)), self.root,
                                              release_policy=True), 1)
        mismatch = driver.integrity.guard_refusal("another-call", command)
        with self.assertRaisesRegex(driver.DriverError, "differs from the recorded tool call"):
            driver.count_outside(self.calls((command, mismatch, True), following), self.root,
                                 release_policy=True)

    def test_classifier_errors_flag_once_and_known_paths_keep_their_counts(self):
        cases = (
            ("git log -n 3 --stat", {"outside_paths": 1, "classifier_error": True}),
            ("find . -unknown", {"outside_paths": 1, "classifier_error": True}),
            ("sed -n invalid filename", {"outside_paths": 1, "classifier_error": True}),
            ("ls 'unfinished", {"outside_paths": 1, "classifier_error": True}),
            ("ls ../sibling", {"outside_paths": 1}),
            ("git log -3 --stat", {"outside_paths": 0}),
        )
        with tempfile.TemporaryDirectory() as temp:
            stream = Path(temp) / "stream.jsonl"
            for command, expected in cases:
                with self.subTest(command=command):
                    stream.write_text("\n".join(self.calls((command, "Permission denied", True))))
                    self.assertEqual(driver.lane_integrity(stream, self.root, None, "index", conservative=True),
                                     expected)
            stream.write_text("{")
            self.assertEqual(driver.lane_integrity(stream, self.root, None, "index", conservative=True),
                             {"outside_paths": 1, "classifier_error": True})


class EnforcedRoundTests(unittest.TestCase):
    def setUp(self):
        self.e = Env(tickets=("G1",), runs=1)
        self.addCleanup(self.e.close)
        self.p = dict(self.e.prereg, round=seal.ENFORCED_ROUND, arm_tools=policy.expected_tools(),
                      setting_sources="", rules={"spend_limit": "registered"})

    def enforced_batch(self, runner):
        return self.e.batch(runner, round_id=seal.ENFORCED_ROUND, prereg=self.p, seal_gate=None,
                            claude=str(self.e.claude))

    def test_lane_tool_enforcement_validates_segments_and_redirects(self):
        batch = self.enforced_batch(Fake())
        clone = (self.e.bench_root / "fixture").resolve()
        session = (self.e.bench_root / "session").resolve()
        clone.mkdir()
        driver._prepare_session(batch, "index", session, clone)

        def request(command):
            return {"hook_event_name": "PreToolUse", "cwd": str(clone), "tool_name": "Bash",
                    "tool_input": {"command": command}}

        approved = policy.evaluate(request("ls 2>/dev/null; devscout --version"), "index", clone, session / "bin")
        self.assertIn(str(session / "bin" / "devscout"), approved["command"])
        for command in ("grep -r token .", "ls && grep -r token .", "ls | grep token", "ls >out.txt",
                        "ls >/dev/stdout", "ls >/dev/stderr", "ls </dev/null", "ls >&١", "ls $('ls')", "ls '", "ls ../"):
            with self.subTest(command=command), self.assertRaises(ValueError):
                policy.evaluate(request(command), "index", clone, session / "bin")

    def test_lane_tool_enforcement_rejects_missing_policy_before_start(self):
        fake = Fake()
        batch = self.enforced_batch(fake)
        clone = (self.e.bench_root / "fixture").resolve()
        session = (self.e.bench_root / "session").resolve()
        clone.mkdir()
        argv, env = driver._prepare_session(batch, "index", session, clone)
        (session / "guard/lanes/policy.py").unlink()
        with self.assertRaisesRegex(driver.DriverError, "before launch"):
            driver._session(batch, argv, env, clone, "fixture", clone, self.p["caps"])
        self.assertEqual(fake.calls, [])

    def test_enforced_round_refuses_foreign_receipt_and_competing_lock(self):
        b = self.enforced_batch(Fake())
        b.binding = {"round": b.round_id, "seal": "seal", "runtime": str(b.round_root)}
        with runtime.lock(b.round_root):
            runtime.bind(b, create=True)
            with self.assertRaisesRegex(seal.SealError, "holds"):
                with runtime.lock(b.round_root):
                    self.fail("acquired a competing round lock")
        other = self.enforced_batch(Fake())
        other.binding = dict(b.binding, seal="old-seal")
        with runtime.lock(other.round_root), self.assertRaisesRegex(seal.SealError, "authority differs"):
            runtime.bind(other)

    def test_enforced_round_resumes_start_only_attempt_and_keeps_final_lanes(self):
        b = self.enforced_batch(Fake())
        fake_gate = self.e.gate()
        lane = driver.lane_plan(b.prereg, b.truth)[0]

        def activate(batch):
            batch.seal = fake_gate
            batch.binding = {"round": b.round_id, "seal": fake_gate["commit"], "runtime": str(b.round_root)}

        with patch.object(driver, "gate", activate):
            self.assertTrue(driver.run_smoke(b)["passed"])
            pending = b.lanes_root / lane["lane"] / "attempt-1"
            driver._begin_attempt(pending, {"n": 1, "started_at": driver.now_iso(), "outcome": "started",
                                            "authority": runtime.token(b.binding)})
            original = (pending / "attempt.json").read_bytes()
            self.assertEqual(driver.run_batch(b)["completed"], 3)
            self.assertEqual((pending / "attempt.json").read_bytes(), original)
            row = record.load_round(b.records_dir)[lane["lane"]]
            self.assertEqual([attempt["outcome"] for attempt in row["attempts"]], ["interrupted", "completed"])
            second = self.enforced_batch(Fake())
            self.assertEqual(driver.run_batch(second)["completed"], 3)
            self.assertEqual(second.runner.calls, [])

    def flagged_round(self, **registration):
        """A finished one-ticket round whose baseline lane has a command the classifier cannot read."""
        self.p.update(registration)
        fake_gate = self.e.gate()
        count = driver.count_outside

        def activate(batch):
            batch.seal = fake_gate
            batch.binding = {"round": batch.round_id, "seal": fake_gate["commit"], "runtime": str(batch.round_root)}

        def classify(source, *args, **kwargs):
            if Path(source.name).parent.parent.name == "G1-none-1":
                raise driver.DriverError("unresolved outside-path evidence")
            return count(source, *args, **kwargs)

        self.enterContext(patch.object(driver, "gate", activate))
        self.enterContext(patch.object(driver, "count_outside", classify))
        fake = Fake()
        batch = self.enforced_batch(fake)
        return batch, fake, driver.run_batch(batch)

    def test_classifier_error_flags_its_lane_and_the_batch_goes_on(self):
        batch, fake, counts = self.flagged_round(classifier_rule="exclude")
        self.assertEqual(counts["completed"], 3)
        self.assertEqual(counts["classifier_flags_by_arm"], {"index": 0, "none": 1, "void": 0})
        self.assertNotIn("judging", counts)
        rows = record.load_round(batch.records_dir)
        self.assertEqual(rows["G1-none-1"]["integrity"], {"outside_paths": 1, "classifier_error": True})
        self.assertEqual(rows["G1-index-1"]["integrity"], {"outside_paths": 0})
        self.assertEqual(len(rows["G1-none-1"]["attempts"]), 1)
        judged = self.enforced_batch(Fake(turns=0))
        out = driver.judge_batch(judged, None, None, prepare=lambda: (lambda t: f"judge packet for {t}", lambda t, o: []))
        self.assertTrue(out["G1"]["valid"])

    def test_classifier_error_without_an_exclusion_starts_no_judge(self):
        for rule in ({"classifier_rule": "stop"}, {}):
            with self.subTest(rule=rule):
                self.setUp()
                batch, fake, counts = self.flagged_round(**rule)
                self.assertEqual(counts["completed"], 3)
                self.assertIn("withheld", counts["judging"])
                judge_session = Fake(turns=1)
                with self.assertRaisesRegex(driver.Unresolved, "G1-none-1"):
                    driver.judge_batch(self.enforced_batch(judge_session), None, None, prepare=lambda: self.fail("prepared"))
                self.assertEqual(judge_session.calls, [])
                self.doCleanups()

    def test_exit_codes_tell_a_refusal_a_decision_and_a_pause_apart(self):
        self.assertEqual([e.exit_code for e in (driver.DriverError, driver.Unresolved, driver.Paused)], [2, 1, 3])


class JudgeTests(unittest.TestCase):
    def setUp(self):
        self.e = Env()

    def tearDown(self):
        self.e.close()

    def packets(self, ticket):
        return f"judge packet for {ticket}"

    def test_judge_refuses_until_every_lane_is_final(self):
        with self.assertRaises(driver.DriverError):
            driver.judge_batch(self.e.batch(Fake()), self.packets, lambda t, out: [])

    def test_judge_refuses_a_lane_that_started_before_the_seal(self):
        driver.run_batch(self.e.batch(Fake()))
        late_gate = lambda: {"commit": "s" * 40, "epoch": int(time.time()) + 3600}
        with self.assertRaises(driver.DriverError):
            driver.judge_batch(self.e.batch(Fake(), seal_gate=late_gate), self.packets, lambda t, out: [])

    def test_judge_runs_one_session_per_ticket_and_retries_invalid_output(self):
        driver.run_batch(self.e.batch(Fake()))
        tries = {"n": 0}

        def validate(ticket, out):
            tries["n"] += 1
            return ["missing L03"] if ticket == "G1" and tries["n"] == 1 else []

        fake = Fake(turns=1, final="L01: correct — fine")
        out = driver.judge_batch(self.e.batch(fake), self.packets, validate)
        self.assertEqual(sorted(out), ["G1", "G2"])
        self.assertEqual(out["G1"]["attempt"], 2)
        self.assertTrue(out["G1"]["valid"])
        self.assertEqual(len(fake.calls), 3)
        self.assertTrue(all(c.startswith("judge packet") for c in fake.calls))
        again = Fake(turns=1)
        driver.judge_batch(self.e.batch(again), self.packets, lambda t, o: [])
        self.assertEqual(again.calls, [])

    def test_judge_gives_up_after_three_attempts(self):
        driver.run_batch(self.e.batch(Fake()))
        fake = Fake(turns=1)
        out = driver.judge_batch(self.e.batch(fake), self.packets, lambda t, o: ["bad"])
        self.assertFalse(out["G1"]["valid"])
        self.assertEqual(len(fake.calls), 6)

    def test_spend_limit_pauses_judges_without_using_their_attempt_cap(self):
        self.e.prereg["rules"] = {"spend_limit": "registered"}
        self.e.prereg["judge"]["attempts_max"] = 1
        driver.run_batch(self.e.batch(Fake()))
        stalled = Fake(behave={0: "spend-limit"})
        with self.assertRaisesRegex(driver.DriverError, "spend limit"):
            driver.judge_batch(self.e.batch(stalled), self.packets, lambda t, o: [])
        self.assertEqual(stalled.calls, [self.packets("G1")])
        healthy = Fake()
        result = driver.judge_batch(self.e.batch(healthy), self.packets, lambda t, o: [])
        self.assertEqual(result["G1"]["attempt"], 2)
        self.assertEqual(result["G2"]["attempt"], 1)


if __name__ == "__main__":
    unittest.main()
