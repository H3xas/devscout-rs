"""Agent-outcome lane driver.

`plan_text` is the dry run: the measured tree, every lane in registered order with its argv and
the names (never the values) of its environment, and the exact batch and judge commands.
`run_batch` runs the lanes; `judge_batch` runs the blind judge afterwards. Both refuse to start
unless the sealed set is committed and unchanged, so no lane can precede its predictions.

Lane settings come only from the sealed preregistration: model, effort, toolsets, caps and
lane order are read from it, never from this file. A lane that reaches a registered cap is
stopped and never retried; a lane with no final record (a killed batch, an API or transport
error) is re-run from a fresh clone, every attempt kept, at most `attempts_max` in all.
"""

import concurrent.futures
import dataclasses
import functools
import hashlib
import json
import os
import re
import shlex
import shutil
import signal
import subprocess
import tempfile
import threading
import time
from datetime import datetime, timezone
from pathlib import Path

from lanes import record, seal, usage

SEAL_DIR = seal.SHARED_DIR
CREDENTIAL_VARS = ("ANTHROPIC_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN")
INSTRUCTION_NAMES = ("CLAUDE.md", "AGENTS.md", ".claude")
BASE_PATH = "/usr/bin:/bin"
ALWAYS_DENY = ["WebFetch", "WebSearch"]
SMOKE_PROMPT = ("List the files at the top of this directory, then read the first one you find "
                "and reply with its first line.\n")
FENCE_RE = re.compile(r"```[^\n]*\n(.*?)```", re.S)

@dataclasses.dataclass
class BatchControl:
    abort: threading.Event = dataclasses.field(default_factory=threading.Event)
    starts: object = dataclasses.field(default_factory=threading.Lock)
    spend_limited: bool = False

    def reset(self):
        self.abort.clear()
        self.spend_limited = False

    def stop(self, *, spend_limit=False):
        with self.starts:
            self.spend_limited |= spend_limit
            self.abort.set()


class DriverError(RuntimeError):
    pass


def now_iso():
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def iso_epoch(text):
    return int(datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc).timestamp())


# ---------------------------------------------------------------- plan

def expected_lanes(prereg):
    out = []
    for t in prereg["tickets"]:
        for arm in prereg["arms"]:
            for r in range(1, prereg["runs_per_arm"] + 1):
                out.append(f"{t}-{arm}-{r}")
        for v in range(prereg.get("void_runs", 1)):
            out.append(f"{t}-void" if prereg.get("void_runs", 1) == 1 else f"{t}-void-{v + 1}")
    return out


def validate_order(prereg):
    order = list(prereg.get("lane_order") or [])
    expected = expected_lanes(prereg)
    dupes = sorted({l for l in order if order.count(l) > 1})
    missing = sorted(set(expected) - set(order))
    unknown = sorted(set(order) - set(expected))
    if dupes or missing or unknown:
        raise DriverError(f"lane_order: duplicate {dupes}, missing {missing}, unknown {unknown}")
    return order


def parse_lane(lane):
    parts = lane.split("-")
    if parts[1] == "void":
        return parts[0], "void", int(parts[2]) if len(parts) > 2 else 0
    return parts[0], parts[1], int(parts[2])


def prompt_rel(ticket, arm):
    return f"{SEAL_DIR}/prompts/{ticket}-{arm}.md"


def lane_plan(prereg, truth_by_ticket, tree=None):
    """-> the lanes in registered order; `tree` names the measured devscout build, not the bases."""
    out = []
    for lane in validate_order(prereg):
        ticket, arm, run = parse_lane(lane)
        base = (truth_by_ticket.get(ticket) or {}).get("base")
        if not base or not re.fullmatch(r"[0-9a-f]{40}", base):
            raise DriverError(f"{ticket}: no sealed base sha")
        out.append({"lane": lane, "ticket": ticket, "arm": arm, "run": run, "base": base,
                    "prompt": prompt_rel(ticket, arm), "tree": tree})
    return out


def load_truth(repo, tickets):
    out = {}
    for t in tickets:
        p = Path(repo) / SEAL_DIR / f"{t}-truth.json"
        out[t] = json.loads(p.read_text(encoding="utf-8"))
    return out


def opaque(seed, name, n=12):
    return hashlib.sha256(f"{seed}:{name}".encode()).hexdigest()[:n]


def resolve_tree(repo, ref):
    p = subprocess.run(["git", "-C", str(repo), "rev-parse", "--verify", "--quiet", "--end-of-options",
                        f"{ref}^{{commit}}"], capture_output=True, text=True)
    if p.returncode != 0:
        raise DriverError(f"{ref}: not a commit in this repository")
    return p.stdout.strip()


def arm_spec(prereg, arm):
    spec = (prereg.get("arm_tools") or {}).get(arm)
    if spec is None:
        raise DriverError(f"arm {arm!r} has no registered toolset")
    return spec


def settings_json(prereg, arm):
    spec = arm_spec(prereg, arm)
    return {"disableAllHooks": True,
            "permissions": {"allow": list(spec.get("allowed", [])),
                            "deny": ALWAYS_DENY + [d for d in spec.get("deny", []) if d not in ALWAYS_DENY]}}


def session_argv(prereg, arm, settings_path, claude="claude", model=None, effort=None):
    """The session command. The prompt goes on stdin: several options take a variable number of
    values, so a trailing prompt argument could be read as one more tool name."""
    spec = arm_spec(prereg, arm)
    argv = [claude, "-p",
            "--model", model or prereg["model"],
            "--effort", effort or prereg["effort"],
            "--output-format", "stream-json", "--verbose",
            "--tools", ",".join(spec.get("tools", []))]
    if spec.get("allowed"):
        argv += ["--allowedTools", ",".join(spec["allowed"])]
    argv += ["--permission-mode", "dontAsk",
             "--setting-sources", prereg.get("setting_sources", ""),
             "--settings", str(settings_path)]
    if prereg.get("restricted"):
        argv.append("--restricted")
    argv += ["--strict-mcp-config", "--mcp-config", '{"mcpServers":{}}',
             "--no-session-persistence"]
    return argv


def credential_name(base_env):
    for name in CREDENTIAL_VARS:
        if base_env.get(name):
            return name
    raise DriverError("no credential in the environment: set one of " + " or ".join(CREDENTIAL_VARS))


def session_env(prereg, arm, sess_dir, bin_dir, work_dir, base_env):
    sess_dir = Path(sess_dir)
    env = {
        "PATH": f"{bin_dir}:{BASE_PATH}",
        "HOME": str(sess_dir / "home"),
        "TMPDIR": str(sess_dir / "tmp"),
        "CLAUDE_CONFIG_DIR": str(sess_dir / "config"),
        "DISABLE_AUTOUPDATER": "1",
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
        "LANG": "en_US.UTF-8",
    }
    if arm == "index":
        env["SCOUT_REGISTRY"] = str(sess_dir / "state" / "repos.json")
        env["SCOUT_CONTENT_DB"] = str(sess_dir / "state" / "content.db")
    name = credential_name(base_env)
    env[name] = base_env[name]
    return env


ENV_NAMES = ["PATH", "HOME", "TMPDIR", "CLAUDE_CONFIG_DIR", "DISABLE_AUTOUPDATER",
             "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "LANG"]


def plan_text(prereg, truth_by_ticket, round_id, tree_ref, tree_sha):
    lanes = lane_plan(prereg, truth_by_ticket, tree_ref)
    caps = prereg["caps"]
    lines = [
        f"Measured tree: {tree_ref} ({tree_sha})",
        "Build (outside every repository, in the bench root):",
        f'  mkdir -p "$DEVSCOUT_BENCH_ROOT/tree-{tree_sha[:12]}" && git archive {tree_sha} | '
        f'tar -x -C "$DEVSCOUT_BENCH_ROOT/tree-{tree_sha[:12]}"',
        f'  cd "$DEVSCOUT_BENCH_ROOT/tree-{tree_sha[:12]}" && '
        'CARGO_TARGET_DIR="$DEVSCOUT_BENCH_ROOT/target" cargo build --release --locked --offline',
        '  DEVSCOUT_BIN="$DEVSCOUT_BENCH_ROOT/target/release/devscout"',
        f"Model {prereg['model']}, effort {prereg['effort']}, CLI {prereg['cli_version']}; "
        f"caps: {caps['turns']} turns, {caps['context_tokens']} context tokens, "
        f"{caps['wall_seconds']} s wall; at most {prereg['parallel']} lanes in flight; "
        f"attempts at most {prereg['attempts_max']}.",
        f"Lanes ({len(lanes)}, registered order):",
    ]
    for i, l in enumerate(lanes, 1):
        argv = session_argv(prereg, l["arm"], "<session>/settings.json")
        names = ENV_NAMES + (["SCOUT_REGISTRY", "SCOUT_CONTENT_DB"] if l["arm"] == "index" else [])
        lines.append(f"{i:02d} {l['lane']:<12} ticket {l['ticket']} arm {l['arm']:<5} base {l['base'][:12]} "
                     f"prompt {l['prompt']}")
        if l["arm"] == "index":
            lines.append("  before: devscout map .   (index build time recorded apart)")
        lines.append("  argv: " + " ".join(shlex.quote(a) for a in argv) + f" < {l['prompt']}")
        lines.append("  env:  " + " ".join(names) + " + " + " or ".join(CREDENTIAL_VARS) + " (by name)")
    cd = 'cd "$(git rev-parse --show-toplevel)/bench"'
    lines += [
        "Operator commands, in order (environment: DEVSCOUT_BENCH_ROOT, MASSTRANSIT_HISTORY, DEVSCOUT_BIN,",
        "and " + " or ".join(CREDENTIAL_VARS) + "):",
        f'  {cd} && python3 -m lanes batch --round {round_id} --bench-root "$DEVSCOUT_BENCH_ROOT" '
        '--history "$MASSTRANSIT_HISTORY" --devscout "$DEVSCOUT_BIN"',
        "  (re-running the same command resumes: completed and stopped lanes are skipped)",
        f'  {cd} && python3 -m lanes judge-batch --round {round_id} --bench-root "$DEVSCOUT_BENCH_ROOT"',
    ]
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------- guards

def check_lane_root(root):
    """Refuse a lane root inside a repository or under any instruction file a session would load."""
    root = Path(root).absolute()
    for p in [root, *root.parents]:
        for name in INSTRUCTION_NAMES:
            if (p / name).exists():
                raise DriverError(f"lane root has {name} in an ancestor directory")
    probe = root
    while not probe.exists():
        probe = probe.parent
    r = subprocess.run(["git", "-C", str(probe), "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    if r.returncode == 0:
        raise DriverError("lane root lies inside a git repository")


def count_outside(lines, cwd):
    """Tool calls whose path argument resolves outside the lane directory."""
    cwd = Path(os.path.realpath(cwd))
    p = usage.Parser()
    hits = 0
    seen = set()
    for line in lines:
        if isinstance(line, bytes):
            line = line.decode("utf-8", "replace")
        try:
            ev = json.loads(line)
        except ValueError:
            continue
        if not isinstance(ev, dict) or ev.get("type") != "assistant":
            continue
        for block in (ev.get("message") or {}).get("content") or []:
            if not isinstance(block, dict) or block.get("type") != "tool_use" or block.get("id") in seen:
                continue
            seen.add(block.get("id"))
            inp = block.get("input") or {}
            cands = [inp[k] for k in ("file_path", "path", "notebook_path") if isinstance(inp.get(k), str)]
            if isinstance(inp.get("command"), str):
                try:
                    toks = shlex.split(inp["command"])
                except ValueError:
                    toks = inp["command"].split()
                cands += [t for t in toks if t.startswith(("/", "~")) or ".." in t]
            for c in cands:
                c = os.path.expanduser(c) if c.startswith("~") else c
                full = Path(os.path.normpath(c if os.path.isabs(c) else cwd / c))
                if full != cwd and cwd not in full.parents:
                    hits += 1
                    break
    del p
    return hits


def pid_alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


class Lock:
    def __init__(self, path):
        self.path = Path(path)

    def __enter__(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        while True:
            try:
                fd = os.open(self.path, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
            except FileExistsError:
                try:
                    pid = int(self.path.read_text().strip() or "0")
                except (OSError, ValueError):
                    pid = 0
                if pid and pid_alive(pid):
                    raise DriverError(f"another batch holds the lock (pid {pid})")
                self.path.unlink(missing_ok=True)
                continue
            with os.fdopen(fd, "w") as f:
                f.write(str(os.getpid()))
            return self

    def __exit__(self, *exc):
        self.path.unlink(missing_ok=True)
        return False


# ---------------------------------------------------------------- sessions

def popen_runner(argv, env, cwd, stdin_text, stream_path, stderr_path, on_line, wall_seconds, *, control=None):
    """Run one session in its own process group, streaming stdout to `stream_path` line by line.
    `on_line` returns a stop reason to end the session early; the wall cap ends it as `cap:wall`."""
    stop = {"reason": None}
    control = control or BatchControl()
    with open(stream_path, "wb") as out, open(stderr_path, "wb") as err:
        with control.starts:
            if control.abort.is_set():
                return {"returncode": None, "stop": "interrupted"}
            proc = subprocess.Popen(argv, env=env, cwd=cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                    stderr=err, start_new_session=True)

        terminate_lock = threading.Lock()
        done = threading.Event()

        def signal_group(sig):
            try:
                os.killpg(proc.pid, sig)
            except ProcessLookupError:
                pass

        escalation = threading.Timer(5, signal_group, args=(signal.SIGKILL,))
        escalation.daemon = True

        def kill(reason):
            with terminate_lock:
                if stop["reason"] is None and not done.is_set():
                    stop["reason"] = reason
                    signal_group(signal.SIGTERM)
                    escalation.start()

        timer = threading.Timer(wall_seconds, kill, args=("cap:wall",))
        timer.start()

        def watch():
            while not done.wait(0.5):
                if control.abort.is_set():
                    kill("interrupted")
                    return

        threading.Thread(target=watch, daemon=True).start()
        try:
            try:
                proc.stdin.write(stdin_text.encode("utf-8"))
                proc.stdin.close()
            except BrokenPipeError:
                pass
            for raw in proc.stdout:
                out.write(raw)
                out.flush()
                if stop["reason"] is None:
                    reason = on_line(raw)
                    if reason:
                        kill(reason)
            rc = proc.wait()
        except BaseException:
            kill("interrupted")
            proc.wait()
            raise
        finally:
            timer.cancel()
            with terminate_lock:
                done.set()
                escalation.cancel()
            proc.stdout.close()
    return {"returncode": rc, "stop": stop["reason"]}


def _git(cwd, *args, check=True):
    env = {"PATH": BASE_PATH, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
           "HOME": str(cwd), "GIT_TERMINAL_PROMPT": "0"}
    p = subprocess.run(["git", "-C", str(cwd), *args], capture_output=True, env=env)
    if check and p.returncode != 0:
        raise DriverError(f"git {args[0]}: {p.stderr.decode(errors='replace').strip()}")
    return p.stdout


def fresh_clone(history, sha, dest):
    """A single-commit clone at `sha` with no remote, from a local history source."""
    if dest.exists():
        shutil.rmtree(dest)
    dest.mkdir(parents=True)
    _git(dest, "init", "-q")
    _git(dest, "fetch", "-q", "--depth", "1", f"file://{Path(history).absolute()}", sha)
    _git(dest, "checkout", "-q", "--detach", "FETCH_HEAD")
    head = _git(dest, "rev-parse", "HEAD").decode().strip()
    if head != sha:
        raise DriverError(f"clone head {head} is not {sha}")
    if _git(dest, "remote").strip():
        raise DriverError("clone has a remote")
    _git(dest, "update-ref", "-d", "FETCH_HEAD", check=False)
    fh = dest / ".git" / "FETCH_HEAD"
    if fh.exists():
        fh.unlink()


def void_answer(text):
    m = FENCE_RE.search(text or "")
    if not m:
        return []
    out = []
    for line in m.group(1).splitlines():
        line = line.strip().strip("`").strip()
        while line.startswith("./"):
            line = line[2:]
        line = line.lstrip("/")
        if line and line not in out:
            out.append(line)
    return out


@dataclasses.dataclass
class Batch:
    repo: Path
    round_id: str
    bench_root: Path
    history: Path
    prereg: dict
    truth: dict
    devscout: Path = None
    runner: object = popen_runner
    version_fn: object = None
    seal_gate: object = None
    parse_u0: object = None
    guard: object = check_lane_root
    base_env: dict = None
    claude: str = "claude"
    seal: dict = None
    log: object = print
    control: BatchControl = dataclasses.field(default_factory=BatchControl)

    def __post_init__(self):
        self.repo, self.bench_root, self.history = Path(self.repo), Path(self.bench_root), Path(self.history)
        seal.round_path(self.round_id)
        if self.base_env is None:
            self.base_env = dict(os.environ)
        if self.parse_u0 is None:
            from lanes import coverage
            self.parse_u0 = coverage.parse_u0
        if self.version_fn is None:
            self.version_fn = lambda: cli_version(self.claude)
        if self.runner is popen_runner:
            self.runner = functools.partial(popen_runner, control=self.control)

    @property
    def stop_on_spend_limit(self):
        return "spend_limit" in self.prereg.get("rules", {})

    @property
    def records_dir(self):
        return self.repo / "bench" / "results" / self.round_id / "lanes"

    @property
    def round_root(self):
        return seal.round_root(self.bench_root, self.round_id)

    @property
    def lanes_root(self):
        return self.round_root / "lanes"

    @property
    def work_root(self):
        return self.round_root / "work"

    @property
    def sessions_root(self):
        return self.round_root / "sessions"

    @property
    def judge_root(self):
        return self.round_root / "judge"

    @property
    def seed(self):
        return str(self.prereg.get("shuffle_seed", "")) + ":dir"


def resolve_claude(b):
    """The CLI as an absolute path, found once on the PATH of `base_env`. A session runs with its
    own PATH, which holds only the tools of its arm, so a bare name there would not resolve."""
    found = shutil.which(b.claude, path=b.base_env.get("PATH", ""))
    if not found:
        raise DriverError(f"{b.claude} not found on PATH")
    return str(Path(found).absolute())


def cli_version(claude):
    p = subprocess.run([claude, "--version"], capture_output=True, text=True)
    if p.returncode != 0 or not p.stdout.split():
        raise DriverError("cannot read the CLI version")
    return p.stdout.split()[0]


def default_seal_gate(repo, round_id=seal.ORIGINAL_ROUND):
    shared = SEAL_DIR if round_id != seal.ORIGINAL_ROUND else None
    return seal.require_sealed(repo, seal.round_path(round_id), shared_dir_rel=shared)


def gate(b):
    try:
        b.seal = (b.seal_gate or (lambda: default_seal_gate(b.repo, b.round_id)))()
    except Exception as e:
        raise DriverError(f"sealed set not committed and unchanged: {e}") from None
    b.claude = resolve_claude(b)
    version = b.version_fn()
    if version != b.prereg["cli_version"]:
        raise DriverError(f"CLI version {version} differs from the registered {b.prereg['cli_version']}")
    credential_name(b.base_env)
    b.guard(b.work_root)
    for arm in b.prereg["arms"] + ["void"]:
        tool_paths(b, arm)


def tool_paths(b, arm):
    out = {}
    for name in arm_spec(b.prereg, arm).get("bin", []):
        if name == "devscout":
            if not b.devscout or not Path(b.devscout).is_file():
                raise DriverError("the index arm needs --devscout pointing at the measured build")
            out[name] = str(Path(b.devscout).absolute())
        else:
            found = shutil.which(name, path=b.base_env.get("PATH", ""))
            if not found:
                raise DriverError(f"{name} not found on PATH")
            out[name] = found
    return out


def _prepare_session(b, arm, sess_dir, work_dir, model=None, effort=None, caps_override=None):
    if not Path(b.claude).is_absolute():
        raise DriverError(f"the CLI path {b.claude!r} is not resolved: run the gate first")
    if sess_dir.exists():
        shutil.rmtree(sess_dir)
    for sub in ("home", "tmp", "config", "state", "bin"):
        (sess_dir / sub).mkdir(parents=True)
    for name, target in tool_paths(b, arm).items():
        os.symlink(target, sess_dir / "bin" / name)
    settings = sess_dir / "settings.json"
    settings.write_text(json.dumps(settings_json(b.prereg, arm), indent=1) + "\n")
    argv = session_argv(b.prereg, arm, settings, claude=b.claude, model=model, effort=effort)
    env = session_env(b.prereg, arm, sess_dir, sess_dir / "bin", work_dir, b.base_env)
    return argv, env


def _session(b, argv, env, cwd, prompt, attempt_dir, caps):
    parser = usage.Parser()
    limit_seen = False

    def on_line(line):
        nonlocal limit_seen
        parser.feed(line)
        if b.stop_on_spend_limit and parser.account_limit():
            limit_seen = True
            b.control.stop(spend_limit=True)
            return "spend-limit"
        if b.control.abort.is_set():
            return "interrupted"
        if parser.turn_count > caps["turns"]:
            return "cap:turns"
        if parser.context_total > caps["context_tokens"]:
            return "cap:context"
        return None

    stream = attempt_dir / "stream.jsonl"
    if b.control.abort.is_set():
        return {"returncode": None, "stop": "interrupted"}, parser.summary()
    res = b.runner(argv, env, str(cwd), prompt, str(stream), str(attempt_dir / "stderr.txt"), on_line,
                   caps["wall_seconds"])
    summary = usage.parse_file(stream) if stream.exists() else parser.summary()
    if b.stop_on_spend_limit and summary["spend_limit"]:
        if res.get("stop") == "interrupted" and not limit_seen:
            summary.update(spend_limit=False, infrastructure=False)
        else:
            b.control.stop(spend_limit=True)
    return res, summary


def _write_attempt(attempt_dir, data):
    tmp = attempt_dir / ".attempt.json.tmp"
    tmp.write_text(json.dumps(data, indent=1, sort_keys=True) + "\n")
    os.replace(tmp, attempt_dir / "attempt.json")


def _read_attempts(root):
    out = []
    for d in sorted(root.glob("attempt-*"), key=lambda p: int(p.name.split("-")[1])):
        try:
            a = json.loads((d / "attempt.json").read_text())
        except (OSError, ValueError):
            a = {}
        if not isinstance(a, dict):
            a = {}
        a["n"] = int(d.name.split("-")[1])
        if a.get("outcome") in (None, "started"):
            a.update(outcome="interrupted", detail="no final state: the batch ended during this attempt")
        out.append(a)
    return out


def counted_attempts(attempts):
    return sum(a.get("outcome") != "infrastructure" for a in attempts)


def spend_outcome(summary):
    if summary["infrastructure"]:
        return "infrastructure", "account spend limit rejected the request before model work"
    return "error", "account spend limit interrupted model work or usage could not be verified"


def _sha(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def run_lane(b, lane):
    """One attempt of one lane. -> the record written, or None when the attempt failed."""
    ticket, arm, run = lane["ticket"], lane["arm"], lane["run"]
    root = b.lanes_root / lane["lane"]
    previous = [{k: a.get(k) for k in ("n", "started_at", "ended_at", "outcome", "detail")}
                for a in _read_attempts(root)]
    n = previous[-1]["n"] + 1 if previous else 1
    attempt_dir = root / f"attempt-{n}"
    work = b.work_root / opaque(b.seed, lane["lane"])
    sess = b.sessions_root / opaque(b.seed, f"{lane['lane']}#{n}")

    def write_attempt(data):
        # The CLI path stays in the bench root: committed lane records hold no absolute path.
        _write_attempt(attempt_dir, dict(data, claude=b.claude))

    with b.control.starts:
        if b.control.abort.is_set():
            return None
        if counted_attempts(previous) >= b.prereg["attempts_max"]:
            return _maybe_unfinished(b, lane, previous)
        attempt_dir.mkdir(parents=True)
        started = now_iso()
        write_attempt({"n": n, "started_at": started, "ended_at": None, "outcome": "started", "detail": ""})
    caps = b.prereg["caps"]
    try:
        if arm == "void":
            if work.exists():
                shutil.rmtree(work)
            work.mkdir(parents=True)
        else:
            fresh_clone(b.history, lane["base"], work)
        argv, env = _prepare_session(b, arm, sess, work)
        build_ms = None
        if arm == "index":
            t = time.perf_counter()
            p = subprocess.run([str(Path(b.devscout).absolute()), "map", "."], cwd=work, env=env,
                               capture_output=True)
            build_ms = round((time.perf_counter() - t) * 1000, 1)
            (attempt_dir / "map.log").write_bytes(p.stdout + p.stderr)
            if p.returncode != 0:
                raise DriverError(f"devscout map exited {p.returncode}")
        prompt = (b.repo / lane["prompt"]).read_text(encoding="utf-8")
        res, summary = _session(b, argv, env, work, prompt, attempt_dir, caps)
    except DriverError as e:
        write_attempt({"n": n, "started_at": started, "ended_at": now_iso(), "outcome": "error",
                                     "detail": str(e)})
        return _maybe_unfinished(b, lane, previous + [{"n": n, "started_at": started, "ended_at": now_iso(),
                                                       "outcome": "error", "detail": str(e)}])
    ended = now_iso()
    result = summary.get("result") or {}
    stop = res.get("stop") or ""
    if b.stop_on_spend_limit and summary["spend_limit"] and not stop.startswith("cap:"):
        outcome, detail = spend_outcome(summary)
        write_attempt({"n": n, "started_at": started, "ended_at": ended, "outcome": outcome, "detail": detail})
        _cleanup(work, sess)
        return None
    if stop == "interrupted":
        write_attempt({"n": n, "started_at": started, "ended_at": ended,
                                     "outcome": "interrupted", "detail": "the batch was interrupted"})
        _cleanup(work, sess)
        return None
    if res.get("stop"):
        state, stop_reason, outcome = "stopped", res["stop"], "stopped"
    elif (res.get("returncode") == 0 and result and result.get("subtype") == "success"
          and not result.get("is_error") and not summary["truncated"]):
        state, stop_reason, outcome = "completed", result.get("stop_reason") or "end_turn", "completed"
    else:
        detail = f"exit {res.get('returncode')}, result {result.get('subtype')!r}"
        write_attempt({"n": n, "started_at": started, "ended_at": ended, "outcome": "error",
                                     "detail": detail})
        _cleanup(work, sess)
        return _maybe_unfinished(b, lane, previous + [{"n": n, "started_at": started, "ended_at": ended,
                                                       "outcome": "error", "detail": detail}])
    touched, hunks, diff_sha = [], {}, hashlib.sha256(b"").hexdigest()
    if arm != "void":
        _git(work, "add", "-A")
        full = _git(work, "diff", "--cached", "--no-color", "--no-ext-diff", lane["base"])
        u0 = _git(work, "diff", "--cached", "--no-color", "--no-ext-diff", "--unified=0", lane["base"])
        (attempt_dir / "diff.patch").write_bytes(full)
        (attempt_dir / "diff-u0.patch").write_bytes(u0)
        hunks = b.parse_u0(u0.decode("utf-8", "replace"))
        touched = sorted(hunks)
        diff_sha = hashlib.sha256(full).hexdigest()
    stream = attempt_dir / "stream.jsonl"
    with open(stream, "rb") as f:
        outside = count_outside(f, work)
    attempt = {"n": n, "started_at": started, "ended_at": ended, "outcome": outcome, "detail": ""}
    write_attempt(attempt)
    rec = record.build(
        lane=lane["lane"], ticket=ticket, arm=arm, run=run, base=lane["base"], state=state,
        stop_reason=stop_reason, attempts=previous + [attempt], init=summary["init"], summary=summary,
        index_build_ms=build_ms, touched_files=touched, hunks=hunks, diff_sha256=diff_sha,
        stream_sha256=_sha(stream), outside_paths=outside,
        void_answer=void_answer(summary["final_text"]) if arm == "void" else None)
    record.write(b.records_dir, rec)
    _cleanup(work, sess)
    return rec


def _cleanup(*dirs):
    for d in dirs:
        shutil.rmtree(d, ignore_errors=True)


def _maybe_unfinished(b, lane, attempts):
    if counted_attempts(attempts) < b.prereg["attempts_max"] or b.control.abort.is_set():
        return None
    rec = record.build(
        lane=lane["lane"], ticket=lane["ticket"], arm=lane["arm"], run=lane["run"], base=lane["base"],
        state="unfinished", stop_reason="attempts-exhausted", attempts=attempts, init=None,
        summary={"turns": [], "context_total": 0, "output_total": 0, "tool_uses": {}},
        index_build_ms=None, touched_files=[], hunks={}, diff_sha256=hashlib.sha256(b"").hexdigest(),
        stream_sha256=hashlib.sha256(b"").hexdigest(), outside_paths=0,
        void_answer=[] if lane["arm"] == "void" else None)
    record.write(b.records_dir, rec)
    return rec


def _lane_until_final(b, lane):
    while not b.control.abort.is_set():
        try:
            rec = run_lane(b, lane)
        except BaseException:
            b.control.stop()
            raise
        if rec is not None:
            return rec
    return None


# ---------------------------------------------------------------- smoke

def smoke(b):
    """Two one-turn-capped sessions, one per toolset, before any sealed lane. They must show the
    registered model, exactly the registered tools, no MCP server, a parsable usage stream, and
    a cap that actually stops the session."""
    plan = lane_plan(b.prereg, b.truth)
    base = plan[0]["base"]
    caps = {"turns": 1, "context_tokens": b.prereg["caps"]["context_tokens"], "wall_seconds": 600}
    report = {"cli_version": b.prereg["cli_version"], "model": b.prereg["model"], "claude": b.claude,
              "at": now_iso(), "arms": {}}
    smoke_root = b.lanes_root / "smoke"
    if b.stop_on_spend_limit:
        smoke_root.mkdir(parents=True, exist_ok=True)
        smoke_root = Path(tempfile.mkdtemp(prefix="run-", dir=smoke_root))
    passed = True
    for arm in b.prereg["arms"]:
        d = smoke_root / arm
        if d.exists():
            shutil.rmtree(d)
        d.mkdir(parents=True)
        work = b.work_root / opaque(b.seed, f"smoke-{arm}")
        sess = b.sessions_root / opaque(b.seed, f"smoke-{arm}")
        fresh_clone(b.history, base, work)
        argv, env = _prepare_session(b, arm, sess, work)
        try:
            res, summary = _session(b, argv, env, work, SMOKE_PROMPT, d, caps)
        finally:
            _cleanup(work, sess)
        problems = []
        init = summary.get("init") or {}
        if init.get("model") != b.prereg["model"]:
            problems.append(f"model {init.get('model')!r}")
        want = sorted(arm_spec(b.prereg, arm).get("tools", []))
        if sorted(init.get("tools") or []) != want:
            problems.append(f"tools {sorted(init.get('tools') or [])} != {want}")
        if init.get("mcp_servers"):
            problems.append("MCP servers present")
        if not summary["turns"]:
            problems.append("no usage parsed")
        if res.get("stop") != "cap:turns":
            problems.append(f"the turn cap did not stop the session (stop {res.get('stop')!r})")
        report["arms"][arm] = {"init": init, "stop": res.get("stop"), "turns": len(summary["turns"]),
                               "problems": problems}
        passed = passed and not problems
        if b.control.spend_limited:
            passed = False
            break
    report["passed"] = passed
    b.lanes_root.mkdir(parents=True, exist_ok=True)
    report_text = json.dumps(report, indent=1, sort_keys=True) + "\n"
    if b.stop_on_spend_limit:
        (smoke_root / "report.json").write_text(report_text)
    (b.lanes_root / "smoke.json").write_text(report_text)
    return report


def _smoke_passed(b):
    try:
        s = json.loads((b.lanes_root / "smoke.json").read_text())
    except (OSError, ValueError):
        return False
    return bool(s.get("passed")) and s.get("cli_version") == b.prereg["cli_version"] \
        and s.get("model") == b.prereg["model"] and s.get("claude") == b.claude


# ---------------------------------------------------------------- batch

def run_batch(b):
    plan = lane_plan(b.prereg, b.truth)
    gate(b)
    with Lock(b.lanes_root / "batch.lock"):
        b.control.reset()
        if not _smoke_passed(b):
            report = smoke(b)
            if not report["passed"]:
                raise DriverError("smoke gate failed: " + json.dumps(
                    {a: v["problems"] for a, v in report["arms"].items()}))
        done = record.load_round(b.records_dir)
        todo = [l for l in plan if l["lane"] not in done]
        b.log(f"{len(plan) - len(todo)} lanes already final, {len(todo)} to run")
        results = {}
        pool = concurrent.futures.ThreadPoolExecutor(max_workers=int(b.prereg["parallel"]))
        try:
            futures = {pool.submit(_lane_until_final, b, l): l["lane"] for l in todo}
            for fut in concurrent.futures.as_completed(futures):
                rec = fut.result()
                if rec is None:
                    continue
                results[futures[fut]] = rec["state"]
                b.log(f"{futures[fut]}: {rec['state']} ({rec['stop_reason']})")
        except BaseException:
            b.control.stop()
            pool.shutdown(wait=True, cancel_futures=True)
            raise
        pool.shutdown(wait=True)
        final = record.load_round(b.records_dir)
    counts = {"completed": 0, "stopped": 0, "unfinished": 0}
    for lane in plan:
        r = final.get(lane["lane"])
        if r:
            counts[r["state"]] += 1
    counts["missing"] = len(plan) - sum(counts.values())
    if b.control.spend_limited:
        counts["paused"] = "account spend limit"
    return counts


# ---------------------------------------------------------------- judge

def complete_records(prereg, recs):
    lanes = validate_order(prereg)
    not_final = [lane for lane in lanes if (recs.get(lane) or {}).get("state") not in ("completed", "stopped")]
    if not_final:
        raise DriverError(f"{len(not_final)} lanes are not completed or stopped: {', '.join(not_final[:8])}")
    over_cap = [lane for lane in lanes if counted_attempts(recs[lane]["attempts"]) > prereg["attempts_max"]]
    if over_cap:
        raise DriverError("lanes exceeded the registered attempt cap: " + ", ".join(over_cap))
    return recs


def judge_batch(b, packet_fn, validate_fn):
    """One blind judge session per ticket, after every lane is final. `packet_fn(ticket)` returns
    the packet text; `validate_fn(ticket, output)` returns the problems with an output."""
    gate(b)
    recs = complete_records(b.prereg, record.load_round(b.records_dir))
    early = [lane for lane in b.prereg["lane_order"] if iso_epoch(recs[lane]["started_at"]) <= b.seal["epoch"]]
    if early:
        raise DriverError("lanes started before the seal commit: " + ", ".join(early))
    judge = b.prereg["judge"]
    caps = dict(b.prereg["caps"])
    out = {}
    root = b.judge_root
    with Lock(root / "judge.lock"):
        b.control.reset()
        for ticket in b.prereg["tickets"]:
            tdir = root / ticket
            prior = _read_attempts(tdir)
            maximum = judge.get("attempts_max", 3)
            if counted_attempts(prior) > maximum:
                raise DriverError(f"{ticket}: judge exceeded the registered attempt cap")
            done = next((a for a in reversed(prior) if a.get("valid")), None)
            if done:
                out[ticket] = {k: v for k, v in done.items() if k != "n"}
                continue
            n = prior[-1]["n"] if prior else 0
            counted = counted_attempts(prior)
            result = None
            while counted < maximum:
                n += 1
                d = tdir / f"attempt-{n}"
                d.mkdir(parents=True)
                work = root / "work" / opaque(b.seed, f"judge-{ticket}-{n}")
                sess = b.sessions_root / opaque(b.seed, f"judge-{ticket}#{n}")
                if work.exists():
                    shutil.rmtree(work)
                work.mkdir(parents=True)
                started = now_iso()
                _write_attempt(d, {"n": n, "started_at": started, "outcome": "started"})
                argv, env = _prepare_session(b, "void", sess, work, model=judge["model"], effort=judge["effort"])
                try:
                    res, summary = _session(b, argv, env, work, packet_fn(ticket), d, caps)
                finally:
                    _cleanup(work, sess)
                text = summary["final_text"] or ""
                (d / "output.txt").write_text(text)
                if b.stop_on_spend_limit and summary["spend_limit"]:
                    outcome, detail = spend_outcome(summary)
                    problems = [detail]
                else:
                    outcome = "completed"
                    problems = list(validate_fn(ticket, text))
                    if res.get("stop"):
                        problems.append(f"stopped: {res['stop']}")
                    if res.get("returncode") != 0 or (summary["result"] or {}).get("is_error"):
                        problems.append("judge session failed")
                result = {"ticket": ticket, "attempt": n, "started_at": started, "ended_at": now_iso(),
                          "valid": not problems, "problems": problems, "output": f"judge/{ticket}/attempt-{n}/output.txt",
                          "outcome": outcome}
                _write_attempt(d, result)
                b.log(f"judge {ticket} attempt {n}: {'valid' if not problems else '; '.join(problems)}")
                counted += outcome != "infrastructure"
                if not problems or b.control.spend_limited:
                    break
            out[ticket] = result if result is not None else {"ticket": ticket, "attempt": n, "valid": False,
                                                             "problems": ["attempts exhausted"]}
            if b.control.spend_limited:
                break
        (root / "judge-outputs.json").write_text(json.dumps(out, indent=1, sort_keys=True) + "\n")
    if b.control.spend_limited:
        raise DriverError("judge batch paused after an account spend limit rejection; rerun when access is restored")
    return out
