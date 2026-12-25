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
import stat
import subprocess
import tempfile
import threading
import time
from datetime import datetime, timezone
from pathlib import Path

from lanes import integrity, judge, policy, record, runtime, seal, spend, usage

SEAL_DIR = seal.SHARED_DIR
CREDENTIAL_VARS = ("ANTHROPIC_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN")
SUBSCRIPTION_ENV = "CLAUDE_CODE_OAUTH_TOKEN"
AUTH_OVERRIDES = frozenset((*CREDENTIAL_VARS, "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_BASE_URL",
                            "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX",
                            "CLAUDE_CODE_USE_FOUNDRY", "CLAUDE_CODE_SKIP_BEDROCK_AUTH",
                            "CLAUDE_CODE_SKIP_VERTEX_AUTH", "CLAUDE_CODE_SKIP_FOUNDRY_AUTH",
                            "ANTHROPIC_FOUNDRY_BASE_URL", "ANTHROPIC_BEDROCK_BASE_URL",
                            "ANTHROPIC_VERTEX_BASE_URL"))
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
    """A refusal. The exit codes tell the operator what to do next: 2 is a refusal, 1 an outcome that
    needs a decision, 3 a pause that the same command resumes."""
    exit_code = 2


class Unresolved(DriverError):
    exit_code = 1


class Paused(DriverError):
    exit_code = 3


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


def settings_json(prereg, arm, *, hook=None):
    spec = arm_spec(prereg, arm)
    settings = {"disableAllHooks": hook is None,
                "permissions": {"allow": list(spec.get("allowed", [])),
                                "deny": ALWAYS_DENY + [d for d in spec.get("deny", []) if d not in ALWAYS_DENY]}}
    if hook is not None:
        settings["hooks"] = hook
    return settings


def session_argv(prereg, arm, settings_path, claude="claude", model=None, effort=None, system=None):
    """The session command. The prompt goes on stdin: several options take a variable number of
    values, so a trailing prompt argument could be read as one more tool name."""
    spec = arm_spec(prereg, arm)
    argv = [claude, "-p", *(["--system-prompt", system] if system else []),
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


def check_auth_environment(env):
    if AUTH_OVERRIDES.intersection(env):
        raise DriverError("inherited credential or provider override refused")


def _fresh_profile(path):
    state = path.lstat()
    if (not stat.S_ISDIR(state.st_mode) or state.st_uid != os.geteuid()
            or stat.S_IMODE(state.st_mode) != 0o700 or any(path.iterdir())):
        raise DriverError("session profile must be an empty owner-only directory")


def _make_profile(root):
    for sub in ("home", "tmp", "config"):
        (root / sub).mkdir(mode=0o700)


@dataclasses.dataclass(frozen=True)
class Subscription:
    executable: str
    value: str = dataclasses.field(repr=False)


def subscription_status(executable, value, *, run=subprocess.run):
    """Verify the subscription credential using a disposable status-only invocation."""
    if not value:
        raise DriverError("subscription admission requires an in-memory credential")
    try:
        with tempfile.TemporaryDirectory() as isolated:
            root = Path(isolated)
            _make_profile(root)
            _fresh_profile(root / "home")
            _fresh_profile(root / "config")
            env = _profile_env(root, BASE_PATH)
            env[SUBSCRIPTION_ENV] = value
            result = run([str(executable), "auth", "status"], env=env, cwd=root,
                         stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
            status = json.loads(result.stdout) if result.returncode == 0 else None
    except (OSError, ValueError, subprocess.SubprocessError):
        status = None
    if (not isinstance(status, dict) or status.get("loggedIn") is not True
            or status.get("authMethod") != "oauth_token" or status.get("apiProvider") != "firstParty"):
        raise DriverError("subscription status refused")
    return Subscription(str(executable), value)


def _profile_env(sess_dir, path):
    return {
        "PATH": path, "HOME": str(sess_dir / "home"), "TMPDIR": str(sess_dir / "tmp"),
        "CLAUDE_CONFIG_DIR": str(sess_dir / "config"), "DISABLE_AUTOUPDATER": "1",
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "LANG": "en_US.UTF-8",
    }


def session_env(prereg, arm, sess_dir, bin_dir, work_dir, base_env, *, subscription=None):
    sess_dir = Path(sess_dir)
    env = _profile_env(sess_dir, f"{bin_dir}:{BASE_PATH}")
    if arm == "index":
        env["SCOUT_REGISTRY"] = str(sess_dir / "state" / "repos.json")
        env["SCOUT_CONTENT_DB"] = str(sess_dir / "state" / "content.db")
    if prereg.get("schema") == seal.REGISTRATION_V3:
        check_auth_environment(base_env)
        if not subscription:
            raise DriverError("subscription admission requires an in-memory credential")
        env[SUBSCRIPTION_ENV] = subscription.value
        env["BASH_ENV"] = str(sess_dir / "tool-environment.sh")
        env["SHELL"] = "/bin/bash"
    else:
        name = credential_name(base_env)
        env[name] = base_env[name]
    return env


ENV_NAMES = ["PATH", "HOME", "TMPDIR", "CLAUDE_CONFIG_DIR", "DISABLE_AUTOUPDATER",
             "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "LANG"]


def plan_text(prereg, truth_by_ticket, round_id, tree_ref, tree_sha):
    lanes = lane_plan(prereg, truth_by_ticket, tree_ref)
    caps = prereg["caps"]
    release = prereg.get("schema") == seal.REGISTRATION_V3
    lines = [f"Measured tree: {tree_ref} ({tree_sha})"]
    if release:
        lines.append(f"Use the registered archive-built binary (SHA-256 {prereg['tree']['binary_sha256']}).")
    else:
        lines += [
            "Build (outside every repository, in the bench root):",
            f'  mkdir -p "$DEVSCOUT_BENCH_ROOT/tree-{tree_sha[:12]}" && git archive {tree_sha} | '
            f'tar -x -C "$DEVSCOUT_BENCH_ROOT/tree-{tree_sha[:12]}"',
            f'  cd "$DEVSCOUT_BENCH_ROOT/tree-{tree_sha[:12]}" && '
            'CARGO_TARGET_DIR="$DEVSCOUT_BENCH_ROOT/target" cargo build --release --locked --offline',
            '  DEVSCOUT_BIN="$DEVSCOUT_BENCH_ROOT/target/release/devscout"',
        ]
    lines += [
        f"Model {prereg['model']}, effort {prereg['effort']}, CLI {prereg['cli_version']}; "
        f"caps: {caps['turns']} turns, {caps['context_tokens']} context tokens, "
        f"{caps['wall_seconds']} s wall; at most {prereg['parallel']} lanes in flight; "
        f"attempts at most {prereg['attempts_max']}.",
        f"Lanes ({len(lanes)}, registered order):",
    ]
    if "tool_policy" in prereg:
        lines.insert(-1, f"Tool policy: {prereg['tool_policy']['version']}; smoke follows the committed seal.")
    if "classifier_rule" in prereg:
        lines.insert(-1, f"Classifier rule: {prereg['classifier_rule']}; judge texts: "
                         f"{prereg['judge']['system_text']}, {prereg['judge']['reply_text']}.")
    for i, l in enumerate(lanes, 1):
        argv = session_argv(prereg, l["arm"], "<session>/settings.json")
        names = ENV_NAMES + (["SCOUT_REGISTRY", "SCOUT_CONTENT_DB"] if l["arm"] == "index" else [])
        lines.append(f"{i:02d} {l['lane']:<12} ticket {l['ticket']} arm {l['arm']:<5} base {l['base'][:12]} "
                     f"prompt {l['prompt']}")
        if l["arm"] == "index":
            lines.append("  before: devscout map .   (index build time recorded apart)")
        lines.append("  argv: " + " ".join(shlex.quote(a) for a in argv) + f" < {l['prompt']}")
        credentials = (SUBSCRIPTION_ENV,) if release else CREDENTIAL_VARS
        lines.append("  env:  " + " ".join(names) + " + " + " or ".join(credentials) + " (by name)")
    if release:
        lines.extend(["Authentication: subscription token and operator admission; one session at a time.",
                      "Run the proof against the reviewed registration, commit its receipt, then seal.",
                      "The operator round resumes smoke, then the lanes, then the blind judges."])
        return "\n".join(lines) + "\n"
    cd = 'cd "$(git rev-parse --show-toplevel)/bench"'
    lines += [
        "Operator commands, in order (environment: DEVSCOUT_BENCH_ROOT, MASSTRANSIT_HISTORY, DEVSCOUT_BIN,",
        "and " + " or ".join(CREDENTIAL_VARS) + "):",
        f'  {cd} && python3 -m lanes batch --round {round_id} --bench-root "$DEVSCOUT_BENCH_ROOT" '
        '--history "$MASSTRANSIT_HISTORY" --devscout "$DEVSCOUT_BIN"',
        "  (re-running the same command resumes: completed and stopped lanes are skipped)",
        f'  {cd} && python3 -m lanes judge-batch --round {round_id} --bench-root "$DEVSCOUT_BENCH_ROOT" '
        '--history "$MASSTRANSIT_HISTORY" --devscout "$DEVSCOUT_BIN"',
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


def count_outside(lines, cwd, *, home=None, policy_arm=None, release_policy=False, replay=None):
    """Count each tool call that names a path outside the lane once."""
    try:
        allowed = None
        if policy_arm is not None:
            allowed = functools.partial(policy.allows_null_output, arm=policy_arm, clone=Path(cwd).resolve())
        return sum(hit.outside or (hit.null_output and not hit.null_exempt)
                   for hit in integrity.hits(lines, cwd, home, null_output_allowed=allowed,
                                             release_policy=release_policy, replay=replay))
    except (ValueError, UnicodeError) as error:
        raise DriverError(f"outside-path evidence: {error}") from error


def lane_integrity(stream, cwd, home, arm, *, conservative=False, release_policy=False, replay=None):
    with stream.open("rb") as source:
        try:
            return {"outside_paths": count_outside(source, cwd, home=home, policy_arm=arm,
                                                   release_policy=release_policy, replay=replay)}
        except Exception:
            if not conservative:
                raise
            return {"outside_paths": 1, "classifier_error": True}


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

def popen_runner(argv, env, cwd, stdin_text, stream_path, stderr_path, on_line, wall_seconds, *, control=None,
                 pass_fds=()):
    """Run one session in its own process group, streaming stdout to `stream_path` line by line.
    `on_line` returns a stop reason to end the session early; the wall cap ends it as `cap:wall`."""
    stop = {"reason": None}
    control = control or BatchControl()
    secret = env[SUBSCRIPTION_ENV].encode() if "BASH_ENV" in env else None
    with open(stream_path, "wb") as out, open(stderr_path, "wb") as err:
        with control.starts:
            if control.abort.is_set():
                return {"returncode": None, "stop": "interrupted"}
            proc = subprocess.Popen(argv, env=env, cwd=cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                    stderr=subprocess.DEVNULL if secret else err,
                                    start_new_session=True, pass_fds=pass_fds)

        terminate_lock = threading.Lock()
        done = threading.Event()

        def signal_group(sig):
            try:
                os.killpg(proc.pid, sig)
            except ProcessLookupError:
                pass
            except PermissionError as error:
                # macOS answers EPERM for a group whose only process is exiting or is not reaped yet.
                try:
                    proc.wait(timeout=1)
                except subprocess.TimeoutExpired:
                    raise error from None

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
                if secret:
                    raw = raw.replace(secret, b"[redacted]")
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
    release_authority: spend.Authority = None
    subscription: Subscription = dataclasses.field(default=None, repr=False)
    control: BatchControl = dataclasses.field(default_factory=BatchControl)
    binding: dict = dataclasses.field(default=None, init=False)
    bound: bool = dataclasses.field(default=False, init=False)
    lanes_admitted: bool = dataclasses.field(default=False, init=False)
    release_binding: dict = dataclasses.field(default=None, init=False)
    spend_ledger: spend.Ledger = dataclasses.field(default=None, init=False)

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
    def enforced(self):
        return seal.enforced(self.round_id)

    @property
    def release_round(self):
        return self.prereg.get("schema") == seal.REGISTRATION_V3

    @functools.cached_property
    def correction(self):
        if self.round_id == seal.CORRECTED_ROUND:
            return seal.classifier_amendment(self.repo, seal.registration(self.repo, self.round_id), working=True)
        return None

    @functools.cached_property
    def judge_texts(self):
        return judge.load_texts(self.repo / seal.round_path(self.round_id), self.prereg.get("judge", {}))

    def lock_for(self, path):
        return runtime.lock(self.round_root) if self.enforced else Lock(path)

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
    registration = seal.require_sealed(repo, seal.round_path(round_id), shared_dir_rel=shared)
    if seal.enforced(round_id):
        seal.live(repo, round_id)
    return registration


def gate(b):
    try:
        if b.enforced:
            if b.seal_gate is not None:
                raise DriverError("the enforced round needs its committed seal")
            b.seal = default_seal_gate(b.repo, b.round_id)
            if b.prereg != seal.live(b.repo, b.round_id) or b.truth != load_truth(b.repo, b.prereg["tickets"]):
                raise DriverError("driver inputs differ from the sealed registration or truth")
            if resolve_tree(b.repo, b.prereg["tree"]["ref"]) != b.prereg["tree"]["commit"]:
                raise DriverError("measured tree differs from the sealed commit")
        else:
            if "tool_policy" in b.prereg or b.prereg.get("round", b.round_id) != b.round_id:
                raise DriverError("driver inputs name a different round")
            b.seal = (b.seal_gate or (lambda: default_seal_gate(b.repo, b.round_id)))()
    except Exception as e:
        raise DriverError(f"sealed set not committed and unchanged: {e}") from None
    if b.release_round:
        release_gate(b)
        from lanes import judge_proof
        judge_proof.check_receipt(b.repo, b.prereg)
        receipt = b.repo / seal.round_path(b.round_id) / seal.PROOF_RECEIPT
        proof = {"digest": runtime.digest(receipt), "sessions": runtime.read(receipt)["sessions"]}
        b.spend_ledger.open(round_seal=b.seal["commit"], proof=proof)
    else:
        b.claude = resolve_claude(b)
        version = b.version_fn()
        if version != b.prereg["cli_version"]:
            raise DriverError(f"CLI version {version} differs from the registered {b.prereg['cli_version']}")
    if not b.release_round:
        credential_name(b.base_env)
    b.guard(b.work_root)
    programs = {}
    for arm in b.prereg["arms"] + ["void"]:
        programs.update(tool_paths(b, arm))
    if b.enforced:
        b.binding = runtime.identity(b, programs)
        if b.release_round:
            b.binding["release"] = b.release_binding


def release_gate(b, *, require_auth=True):
    if b.release_authority is None:
        raise DriverError("release model launch requires operator host and spend admission")
    b.release_authority.check_host()
    check_auth_environment(b.base_env)
    b.release_binding = runtime.release_identity(b)
    if require_auth and b.subscription is None:
        raise DriverError("release model launch requires subscription status")
    if b.subscription is not None and b.subscription.executable != b.release_binding["cli"]["path"]:
        raise DriverError("subscription status belongs to another executable")
    b.spend_ledger = spend.Ledger(b.bench_root, b.round_id, b.release_binding, b.release_authority)
    b.spend_ledger.check_host()
    b.claude = b.release_binding["cli"]["path"]
    b.devscout = Path(b.release_binding["devscout"]["path"])


def tool_paths(b, arm):
    out = {}
    for name in arm_spec(b.prereg, arm).get("bin", []):
        if b.enforced and name == "ls":
            out[name] = "/bin/ls"
        elif name == "devscout":
            if not b.devscout or not Path(b.devscout).is_file():
                raise DriverError("the index arm needs --devscout pointing at the measured build")
            out[name] = str(Path(b.devscout).absolute())
        else:
            found = shutil.which(name, path=b.base_env.get("PATH", ""))
            if not found:
                raise DriverError(f"{name} not found on PATH")
            out[name] = found
    return out


def _session_command(b, arm, settings, *, model=None, effort=None, system=None, smoke=False):
    argv = session_argv(b.prereg, arm, settings, claude=b.claude, model=model, effort=effort, system=system)
    if b.release_round:
        argv += ["--max-budget-usd", b.release_authority.limits.launch]
        if smoke:
            argv += ["--max-turns", "1"]
    return argv


def _prepare_session(b, arm, sess_dir, work_dir, model=None, effort=None, system=None, *, smoke=False):
    if not Path(b.claude).is_absolute():
        raise DriverError(f"the CLI path {b.claude!r} is not resolved: run the gate first")
    if sess_dir.exists():
        shutil.rmtree(sess_dir)
    sess_dir.mkdir(mode=0o700, parents=True)
    _make_profile(sess_dir)
    for sub in ("state", "bin"):
        (sess_dir / sub).mkdir(mode=0o700)
    if b.release_round:
        (sess_dir / "tool-environment.sh").write_text(f"unset {SUBSCRIPTION_ENV}\n")
    for name, target in tool_paths(b, arm).items():
        os.symlink(target, sess_dir / "bin" / name)
    settings = sess_dir / "settings.json"
    if b.enforced:
        if b.prereg.get("arm_tools") != policy.expected_tools() or b.prereg.get("setting_sources") != "":
            raise DriverError("invalid enforced tool roster or ambient settings")
        policy.install(sess_dir)
        settings.write_text(_policy_settings(b, arm, sess_dir, work_dir))
    else:
        settings.write_text(json.dumps(settings_json(b.prereg, arm), indent=1) + "\n")
    argv = _session_command(b, arm, settings, model=model, effort=effort, system=system, smoke=smoke)
    env = session_env(b.prereg, arm, sess_dir, sess_dir / "bin", work_dir, b.base_env,
                      subscription=b.subscription)
    return argv, env


def _policy_settings(b, arm, session, work):
    hook = policy.hook(session, arm, work, match_refusals=b.release_round)
    return json.dumps(settings_json(b.prereg, arm, hook=hook), indent=1) + "\n"


def _approved_commands(b, arm, settings, prompt, as_judge):
    """Every command this session may run. A round with judge texts gives a judge both of them and a lane
    neither; a round without them starts a judge like a void lane, with the judge's model and effort."""
    command = functools.partial(_session_command, b, arm, settings, smoke=not as_judge and prompt == SMOKE_PROMPT)
    texts = b.judge_texts
    registered = {k: b.prereg["judge"][k] for k in ("model", "effort")} if arm == "void" else {}
    if texts is None:
        return [command()] + ([command(**registered)] if arm == "void" else [])
    if prompt.endswith(texts.block) != as_judge:
        raise policy.PolicyError("the reply block belongs to judge packets, and to every one of them")
    if not as_judge:
        return [command()]
    return [command(**registered, system=texts.system)] if arm == "void" else []


def _validate_session_policy(b, argv, env, cwd, prompt, as_judge):
    try:
        settings = Path(argv[argv.index("--settings") + 1])
        arm = next(name for name, (tools, _) in policy.ARM_TOOLS.items()
                   if ",".join(tools) == argv[argv.index("--tools") + 1])
        session = settings.parent
        expected_env = session_env(b.prereg, arm, session, session / "bin", cwd, b.base_env,
                                   subscription=b.subscription)
        if argv not in _approved_commands(b, arm, settings, prompt, as_judge) or env != expected_env:
            raise policy.PolicyError("session command or environment differs")
        if settings.is_symlink() or settings.read_text() != _policy_settings(b, arm, session, Path(cwd)):
            raise policy.PolicyError("session settings differ")
        policy.validate_install(session)
        for name, target in tool_paths(b, arm).items():
            executable = session / "bin" / name
            if not executable.is_symlink() or executable.resolve(strict=True) != Path(target).resolve(strict=True):
                raise policy.PolicyError("session executable differs")
    except (ValueError, KeyError, OSError, StopIteration, IndexError) as error:
        raise DriverError(f"enforced session refused before launch: {error}") from error


def _session(b, argv, env, cwd, prompt, attempt_dir, caps, *, judge=False, admission=None):
    if b.enforced:
        _validate_session_policy(b, argv, env, cwd, prompt, judge)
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
    launch, runner_args = None, {}
    if b.release_round:
        if admission is None or runtime.release_identity(b, versions=False) != b.release_binding:
            raise seal.SealError("release authority changed before session launch")
        if b.seal is not None and default_seal_gate(b.repo, b.round_id) != b.seal:
            raise seal.SealError("release seal changed before session launch")
        profile = Path(env["HOME"]).parent
        _fresh_profile(profile / "home")
        _fresh_profile(profile / "config")
        shell_env = Path(env["BASH_ENV"])
        if shell_env.is_symlink() or shell_env.read_text() != f"unset {SUBSCRIPTION_ENV}\n":
            raise DriverError("shell tool environment differs from the subscription policy")
        launch = b.spend_ledger.reserve(*admission, attempt_dir)
        runner_args["pass_fds"] = (b.release_authority.lease.fd,)
    try:
        res = b.runner(argv, env, str(cwd), prompt, str(stream), str(attempt_dir / "stderr.txt"), on_line,
                       caps["wall_seconds"], **runner_args)
    finally:
        if b.release_round:
            _cleanup(Path(env["HOME"]), Path(env["CLAUDE_CONFIG_DIR"]), Path(env["TMPDIR"]))
    summary = usage.parse_file(stream) if stream.exists() else parser.summary()
    if launch is not None:
        settled = b.spend_ledger.settle(launch)
        if settled and settled["account_limit"]:
            summary["spend_limit"] = True
            summary["infrastructure"] = True
            b.control.stop(spend_limit=True)
        elif settled is None or settled["price"] is None:
            raise spend.Exhausted("model launch has no verified terminal list price")
    if launch is None and b.stop_on_spend_limit and summary["spend_limit"]:
        if res.get("stop") == "interrupted" and not limit_seen:
            summary.update(spend_limit=False, infrastructure=False)
        else:
            b.control.stop(spend_limit=True)
    return res, summary


def _round_admission(b, slot, cap):
    admission = ("round", slot, cap)
    if b.release_round:
        b.spend_ledger.room(*admission)
    return admission



def _check_init(b, arm, init, model=None):
    info = init or {}
    tools = arm_spec(b.prereg, arm)["tools"]
    if (info.get("model") != (model or b.prereg["model"]) or sorted(info.get("tools") or []) != sorted(tools)
            or info.get("mcp_servers") or info.get("permission_mode") != "dontAsk"
            or info.get("cli_version") != b.prereg["cli_version"]):
        raise DriverError("session initialization differs from the sealed arm")

def _write_attempt(attempt_dir, data):
    tmp = attempt_dir / ".attempt.json.tmp"
    tmp.write_text(json.dumps(data, indent=1, sort_keys=True) + "\n")
    os.replace(tmp, attempt_dir / "attempt.json")



def _begin_attempt(destination, receipt):
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.exists() or destination.is_symlink():
        raise DriverError("attempt destination already exists")
    temporary = Path(tempfile.mkdtemp(prefix=".starting-", dir=destination.parent))
    _write_attempt(temporary, receipt)
    temporary.rename(destination)

def _read_attempts(root, binding=None):
    out = []
    for d in sorted(root.glob("attempt-*"), key=lambda p: int(p.name.split("-")[1])):
        if binding:
            a = runtime.read(d / "attempt.json")
            if (d.is_symlink() or d.name != f"attempt-{len(out) + 1}" or a.get("n") != len(out) + 1
                    or a.get("authority") != runtime.token(binding) or not a.get("started_at")
                    or seal._epoch(a["started_at"]) is None):
                raise DriverError("attempt receipt differs from the round or attempt inventory")
            if "release" in binding and a.get("outcome") in ("infrastructure", "started"):
                evidence = spend.terminal(d / "stream.jsonl")
                if evidence and evidence["account_limit"]:
                    a.update(outcome="infrastructure", detail="provider account limit paused this attempt")
                elif a["outcome"] == "infrastructure":
                    raise DriverError("account-limit attempt has no matching rejection")
            elif a.get("outcome") == "infrastructure" and not usage.parse_file(d / "stream.jsonl")["infrastructure"]:
                raise DriverError("infrastructure attempt is missing its zero-usage rejection")
        else:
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


def spend_outcome(summary, *, release=False):
    if release:
        return "infrastructure", "provider account limit paused this attempt"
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
    if b.enforced and not b.lanes_admitted:
        raise DriverError("the enforced round needs a verified smoke and the batch lock")
    ticket, arm, run = lane["ticket"], lane["arm"], lane["run"]
    root = b.lanes_root / lane["lane"]
    previous = [{k: a.get(k) for k in ("n", "started_at", "ended_at", "outcome", "detail")}
                for a in _read_attempts(root, b.binding)]
    n = previous[-1]["n"] + 1 if previous else 1
    attempt_dir = root / f"attempt-{n}"
    work = b.work_root / opaque(b.seed, lane["lane"])
    sess = b.sessions_root / opaque(b.seed, f"{lane['lane']}#{n}")

    def write_attempt(data):
        # The CLI path stays in the bench root: committed lane records hold no absolute path.
        if b.binding:
            data = dict(data, authority=runtime.token(b.binding))
        _write_attempt(attempt_dir, dict(data, claude=b.claude))

    with b.control.starts:
        if b.control.abort.is_set():
            return None
        if counted_attempts(previous) >= b.prereg["attempts_max"]:
            return _maybe_unfinished(b, lane, previous)
        admission = _round_admission(b, lane["lane"], b.prereg["attempts_max"])
        started = now_iso()
        receipt = {"n": n, "started_at": started, "ended_at": None, "outcome": "started", "detail": ""}
        if b.binding:
            _begin_attempt(attempt_dir, dict(receipt, claude=b.claude, authority=runtime.token(b.binding)))
        else:
            attempt_dir.mkdir(parents=True)
            write_attempt(receipt)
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
            map_env = {name: value for name, value in env.items() if name not in CREDENTIAL_VARS}
            fds = (b.release_authority.lease.fd,) if b.release_round else ()
            p = subprocess.run([str(Path(b.devscout).absolute()), "map", "."], cwd=work, env=map_env,
                               capture_output=True, pass_fds=fds)
            build_ms = round((time.perf_counter() - t) * 1000, 1)
            (attempt_dir / "map.log").write_bytes(p.stdout + p.stderr)
            if p.returncode != 0:
                raise DriverError(f"devscout map exited {p.returncode}")
        prompt = (b.repo / lane["prompt"]).read_text(encoding="utf-8")
        res, summary = _session(b, argv, env, work, prompt, attempt_dir, caps, admission=admission)
    except DriverError as e:
        write_attempt({"n": n, "started_at": started, "ended_at": now_iso(), "outcome": "error",
                                     "detail": str(e)})
        return _maybe_unfinished(b, lane, previous + [{"n": n, "started_at": started, "ended_at": now_iso(),
                                                       "outcome": "error", "detail": str(e)}])
    ended = now_iso()
    result = summary.get("result") or {}
    stop = res.get("stop") or ""
    if b.stop_on_spend_limit and summary["spend_limit"] and not stop.startswith("cap:"):
        outcome, detail = spend_outcome(summary, release=b.release_round)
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
    if b.enforced:
        try:
            _check_init(b, arm, summary["init"])
        except DriverError:
            write_attempt({"n": n, "started_at": started, "ended_at": ended, "outcome": "error",
                           "detail": "session initialization differs from the sealed arm"})
            _cleanup(work, sess)
            raise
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
    try:
        integrity_result = lane_integrity(stream, work, env["HOME"], arm if b.enforced else None,
                                          conservative=b.enforced, release_policy=b.release_round)
    except DriverError:
        write_attempt({"n": n, "started_at": started, "ended_at": ended, "outcome": "error",
                       "detail": "unresolved outside-path evidence"})
        _cleanup(work, sess)
        raise
    attempt = {"n": n, "started_at": started, "ended_at": ended, "outcome": outcome, "detail": ""}
    write_attempt(attempt)
    rec = record.build(
        lane=lane["lane"], ticket=ticket, arm=arm, run=run, base=lane["base"], state=state,
        stop_reason=stop_reason, attempts=previous + [attempt], init=summary["init"], summary=summary,
        index_build_ms=build_ms, touched_files=touched, hunks=hunks, diff_sha256=diff_sha,
        stream_sha256=_sha(stream), outside_paths=integrity_result["outside_paths"],
        void_answer=void_answer(summary["final_text"]) if arm == "void" else None)
    rec["integrity"] = integrity_result
    if b.binding:
        rec["authority"] = runtime.token(b.binding)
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
    if b.binding:
        rec["authority"] = runtime.token(b.binding)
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
    if b.enforced and not b.bound:
        raise DriverError("the enforced smoke needs the committed seal and runtime lock")
    plan = lane_plan(b.prereg, b.truth)
    base = plan[0]["base"]
    caps = {"turns": 1, "context_tokens": b.prereg["caps"]["context_tokens"], "wall_seconds": 600}
    report = {"cli_version": b.prereg["cli_version"], "model": b.prereg["model"], "claude": b.claude,
              "at": now_iso(), "arms": {}}
    if b.release_round and (b.lanes_root / "smoke.json").is_file():
        _smoke_passed(b)
        prior = runtime.read(b.lanes_root / "smoke.json")
        for arm, item in prior["arms"].items():
            if not item["problems"]:
                _check_smoke_arm(b, arm, item, item.get("capture"))
                report["arms"][arm] = item
    smoke_root = b.lanes_root / "smoke"
    if b.stop_on_spend_limit:
        smoke_root.mkdir(parents=True, exist_ok=True)
        smoke_root = Path(tempfile.mkdtemp(prefix="run-", dir=smoke_root))
    passed = True
    for arm in b.prereg["arms"]:
        if arm in report["arms"]:
            continue
        admission = _round_admission(b, f"smoke/{arm}", b.prereg["attempts_max"])
        d = smoke_root / arm
        if d.exists():
            shutil.rmtree(d)
        d.mkdir(parents=True)
        work = b.work_root / opaque(b.seed, f"smoke-{arm}")
        sess = b.sessions_root / opaque(b.seed, f"smoke-{arm}")
        fresh_clone(b.history, base, work)
        argv, env = _prepare_session(b, arm, sess, work, smoke=True)
        try:
            res, summary = _session(b, argv, env, work, SMOKE_PROMPT, d, caps, admission=admission)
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
        if b.enforced:
            try:
                _check_init(b, arm, init)
            except DriverError as error:
                problems.append(str(error))
        if not summary["turns"]:
            problems.append("no usage parsed")
        stop = res.get("stop")
        if b.release_round and (summary.get("result") or {}).get("subtype") == "error_max_turns":
            stop = "cap:turns"
        if stop != "cap:turns":
            problems.append(f"the turn cap did not stop the session (stop {res.get('stop')!r})")
        report["arms"][arm] = {"init": init, "stop": stop, "turns": len(summary["turns"]),
                               "problems": problems}
        if b.binding and (d / "stream.jsonl").is_file():
            report["arms"][arm]["stream_sha256"] = runtime.digest(d / "stream.jsonl")
        passed = passed and not problems
        if b.release_round:
            settlement = runtime.read(d / "settlement.json")
            report["arms"][arm].update(capture=smoke_root.name, **settlement)
            report.update(passed=False, authority=runtime.token(b.binding),
                          capture=smoke_root.name, ended_at=now_iso())
            _save_smoke(b, report, smoke_root)
        if b.control.spend_limited:
            passed = False
            break
    report["passed"] = passed
    if b.binding:
        report.update(authority=runtime.token(b.binding), capture=smoke_root.name, ended_at=now_iso())
    _save_smoke(b, report, smoke_root)
    return report


def _save_smoke(b, report, smoke_root):
    b.lanes_root.mkdir(parents=True, exist_ok=True)
    report_text = json.dumps(report, indent=1, sort_keys=True) + "\n"
    if b.stop_on_spend_limit:
        (smoke_root / "report.json").write_text(report_text)
    if b.binding:
        runtime.write(b.lanes_root / "smoke.json", report)
    else:
        (b.lanes_root / "smoke.json").write_text(report_text)


def _check_smoke_arm(b, arm, item, folder):
    if not isinstance(folder, str) or not re.fullmatch(r"run-[a-zA-Z0-9_]+", folder):
        raise DriverError("invalid smoke capture path")
    stream = b.lanes_root / "smoke" / folder / arm / "stream.jsonl"
    summary = usage.parse_file(stream)
    if (summary["init"] != item["init"] or len(summary["turns"]) != item["turns"]
            or runtime.digest(stream) != item.get("stream_sha256")):
        raise DriverError("smoke stream differs from the receipt")


def _smoke_passed(b):
    if b.binding:
        path = b.lanes_root / "smoke.json"
        if not path.exists() and not path.is_symlink():
            return False
        saved = runtime.read(path)
        folder = saved.get("capture", "")
        if (saved.get("authority") != runtime.token(b.binding) or not isinstance(folder, str)
                or saved.get("cli_version") != b.prereg["cli_version"] or saved.get("model") != b.prereg["model"]
                or not re.fullmatch(r"run-[a-zA-Z0-9_]+", folder)
                or runtime.read(b.lanes_root / "smoke" / folder / "report.json") != saved
                or not (b.seal["epoch"] < (seal._epoch(saved.get("at")) or 0) <= (seal._epoch(saved.get("ended_at")) or 0))):
            raise DriverError("smoke receipt differs from the sealed runtime capture")
        if saved.get("passed") is True:
            if set(saved.get("arms", {})) != set(b.prereg["arms"]) or any(
                    item.get("problems") or item.get("stop") != "cap:turns" for item in saved["arms"].values()):
                raise DriverError("passing smoke receipt is incomplete")
            for arm, item in saved["arms"].items():
                _check_smoke_arm(b, arm, item, item.get("capture") if b.release_round else folder)
            return True
        if saved.get("passed") is False:
            return False
        raise DriverError("invalid smoke outcome")
    try:
        s = json.loads((b.lanes_root / "smoke.json").read_text())
    except (OSError, ValueError):
        return False
    return bool(s.get("passed")) and s.get("cli_version") == b.prereg["cli_version"] \
        and s.get("model") == b.prereg["model"] and s.get("claude") == b.claude


def run_smoke(b):
    if b.correction:
        raise DriverError("the classifier correction permits only judging")
    gate(b)
    if not b.enforced:
        return smoke(b)
    with b.lock_for(b.lanes_root / "batch.lock"):
        b.control.reset()
        runtime.bind(b, create=True)
        if _smoke_passed(b):
            return runtime.read(b.lanes_root / "smoke.json")
        if b.records_dir.exists() or any(b.lanes_root.glob("*/attempt-*")):
            raise DriverError("cannot replace the smoke receipt after measured attempts start")
        b.bound = True
        try:
            return smoke(b)
        finally:
            b.bound = False


# ---------------------------------------------------------------- batch

def flagged_lanes(records):
    return sorted(lane for lane, row in records.items() if row["integrity"].get("classifier_error"))


def check_classifier_rule(prereg, records):
    """Under `exclude` a lane with a classifier error leaves the packets and the aggregates. Any other
    registration leaves it as unresolved evidence, and nothing is judged or scored."""
    flagged = flagged_lanes(records)
    if flagged and prereg.get("classifier_rule") != "exclude":
        raise Unresolved("lanes with a classifier error, and the seal registers no exclusion: " + ", ".join(flagged))


def run_batch(b):
    if b.correction:
        raise DriverError("the classifier correction permits only judging")
    gate(b)
    plan = lane_plan(b.prereg, b.truth)
    with b.lock_for(b.lanes_root / "batch.lock"):
        b.control.reset()
        if b.enforced:
            runtime.bind(b, create=True)
        if not _smoke_passed(b):
            if b.enforced and (b.records_dir.exists() or any(b.lanes_root.glob("*/attempt-*"))):
                raise DriverError("measured attempts exist without verified smoke")
            b.bound = True
            try:
                report = smoke(b)
            finally:
                b.bound = False
            if not report["passed"]:
                if b.control.spend_limited:
                    raise Paused("smoke paused after an account spend limit rejection; rerun when access is restored")
                raise Unresolved("smoke gate failed: " + json.dumps(
                    {a: v["problems"] for a, v in report["arms"].items()}))
        done = runtime.records(b, plan) if b.enforced else record.load_round(b.records_dir)
        todo = [l for l in plan if l["lane"] not in done]
        b.log(f"{len(plan) - len(todo)} lanes already final, {len(todo)} to run")
        results = {}
        pool = concurrent.futures.ThreadPoolExecutor(max_workers=int(b.prereg["parallel"]))
        b.lanes_admitted = True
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
        finally:
            b.lanes_admitted = False
            b.bound = False
        pool.shutdown(wait=True)
        final = runtime.records(b, plan) if b.enforced else record.load_round(b.records_dir)
    counts = {"completed": 0, "stopped": 0, "unfinished": 0}
    for lane in plan:
        r = final.get(lane["lane"])
        if r:
            counts[r["state"]] += 1
    counts["missing"] = len(plan) - sum(counts.values())
    if b.enforced:
        counts["classifier_flags_by_arm"] = record.classifier_flags(final.values())
        if flagged_lanes(final) and b.prereg.get("classifier_rule") != "exclude":
            counts["judging"] = "withheld: the seal registers no exclusion for a classifier error"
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


def judge_batch(b, packet_fn, validate_fn, *, prepare=None):
    """One blind judge session per ticket, after every lane is final. `packet_fn(ticket)` returns
    the packet text; `validate_fn(ticket, output)` returns the problems with an output."""
    gate(b)
    settings = b.prereg["judge"]
    system = b.judge_texts.system if b.judge_texts else None
    caps = dict(b.prereg["caps"])
    out = {}
    root = b.judge_root
    with b.lock_for(root / "judge.lock"):
        if b.enforced:
            runtime.bind(b)
            if not _smoke_passed(b):
                raise DriverError("judge batch needs verified smoke")
            rows = runtime.records(b, lane_plan(b.prereg, b.truth))
            runtime.checked_correction(b, rows)
            if prepare is None:
                raise DriverError("the enforced round needs verified blind packet preparation")
        else:
            rows = record.load_round(b.records_dir)
        recs = complete_records(b.prereg, rows)
        early = [lane for lane in b.prereg["lane_order"] if iso_epoch(recs[lane]["started_at"]) <= b.seal["epoch"]]
        if early:
            raise DriverError("lanes started before the seal commit: " + ", ".join(early))
        if b.enforced:
            check_classifier_rule(b.prereg, recs)
        if prepare is not None:
            packet_fn, validate_fn = prepare()
        b.control.reset()
        for ticket in b.prereg["tickets"]:
            tdir = root / ticket
            prior = _read_attempts(tdir, b.binding)
            maximum = settings.get("attempts_max", 3)
            if counted_attempts(prior) > maximum:
                raise DriverError(f"{ticket}: judge exceeded the registered attempt cap")
            done = next((a for a in reversed(prior) if a.get("valid")), None)
            packet = packet_fn(ticket)
            packet_sha256 = hashlib.sha256(packet.encode()).hexdigest()
            if done:
                if b.enforced:
                    directory = tdir / f"attempt-{done['n']}"
                    output = directory / "output.txt"
                    if (done.get("packet_sha256") != packet_sha256 or runtime.digest(output) != done.get("output_sha256")
                            or runtime.digest(directory / "stream.jsonl") != done.get("stream_sha256")
                            or validate_fn(ticket, output.read_text())):
                        raise DriverError("saved judge verdict differs from its capture or packet")
                out[ticket] = {k: v for k, v in done.items() if k != "n"}
                continue
            n = prior[-1]["n"] if prior else 0
            counted = counted_attempts(prior)
            result = None
            while counted < maximum:
                admission = _round_admission(b, f"judge/{ticket}", maximum)
                n += 1
                d = tdir / f"attempt-{n}"
                if not b.binding:
                    d.mkdir(parents=True)
                work = root / "work" / opaque(b.seed, f"judge-{ticket}-{n}")
                sess = b.sessions_root / opaque(b.seed, f"judge-{ticket}#{n}")
                if work.exists():
                    shutil.rmtree(work)
                work.mkdir(parents=True)
                started = now_iso()
                receipt = {"n": n, "started_at": started, "outcome": "started"}
                if b.binding:
                    _begin_attempt(d, dict(receipt, authority=runtime.token(b.binding), packet_sha256=packet_sha256))
                else:
                    _write_attempt(d, receipt)
                argv, env = _prepare_session(b, "void", sess, work, model=settings["model"], effort=settings["effort"],
                                             system=system)
                try:
                    res, summary = _session(b, argv, env, work, packet, d, caps, judge=True, admission=admission)
                finally:
                    _cleanup(work, sess)
                text = summary["final_text"] or ""
                (d / "output.txt").write_text(text)
                if b.stop_on_spend_limit and summary["spend_limit"]:
                    outcome, detail = spend_outcome(summary, release=b.release_round)
                    problems = [detail]
                else:
                    outcome = "completed"
                    problems = list(validate_fn(ticket, text))
                    if res.get("stop"):
                        problems.append(f"stopped: {res['stop']}")
                    if res.get("returncode") != 0 or (summary["result"] or {}).get("is_error"):
                        problems.append("judge session failed")
                    if b.enforced and not problems:
                        _check_init(b, "void", summary["init"], model=settings["model"])
                        if summary["tool_uses"]:
                            problems.append("judge attempted to use a tool")
                result = {"ticket": ticket, "attempt": n, "started_at": started, "ended_at": now_iso(),
                          "valid": not problems, "problems": problems, "output": f"judge/{ticket}/attempt-{n}/output.txt",
                          "outcome": outcome}
                if b.binding:
                    result.update(authority=runtime.token(b.binding), packet_sha256=packet_sha256, output_sha256=runtime.digest(d / "output.txt"))
                    if (d / "stream.jsonl").is_file():
                        result["stream_sha256"] = runtime.digest(d / "stream.jsonl")
                    _write_attempt(d, dict(result, n=n))
                else:
                    _write_attempt(d, result)
                b.log(f"judge {ticket} attempt {n}: {'valid' if not problems else '; '.join(problems)}")
                counted += outcome != "infrastructure"
                if not problems or b.control.spend_limited:
                    break
            out[ticket] = result if result is not None else {"ticket": ticket, "attempt": n, "valid": False,
                                                             "problems": ["attempts exhausted"]}
            if b.control.spend_limited:
                break
        if b.enforced:
            runtime.write(root / "judge-outputs.json", out)
        else:
            (root / "judge-outputs.json").write_text(json.dumps(out, indent=1, sort_keys=True) + "\n")
    if b.control.spend_limited:
        raise Paused("judge batch paused after an account spend limit rejection; rerun when access is restored")
    return out
