"""Clone preparation, arm start-up and cell capture.

Layout under the bench root (never inside a repository):
  grid/arms/<arm>/bench/corpora/csharp   the arm's own clone; cwd is grid/arms/<arm>
  grid/state/<arm>/                      HOME, TMPDIR, index state
  grid/out/<round>/                      verbatim streams, call logs, MCP transcripts, setup rows

Each cell runs cold once and warm five times; the first run's streams are stored before
anything parses them. `setup` and `run` refuse to start unless the round's registration is
committed and unmodified, which makes "predicted before measured" structural.
"""

import copy
import hashlib
import json
import os
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

import gitutil
import peer_release
import ts_parity
from grid import arms, gridfile, mcp, parse, peer_calls, tasks

WARM = 5


class CaptureError(RuntimeError):
    pass


def utc_now():
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def require_registration(repo, reg_rel):
    try:
        return gitutil.committed_clean(repo, reg_rel)
    except gitutil.NotCommitted as e:
        raise CaptureError(f"registration not committed and clean: {e}") from None


def prepare_clone(history, sha, dest, pass_fds=()):
    """A single-commit clone of `sha` from a local history source; no remote is ever added."""
    dest = Path(dest)
    if dest.exists():
        shutil.rmtree(dest)
    dest.mkdir(parents=True)

    def git(*args):
        subprocess.run(["git", "-C", str(dest), *args], check=True, capture_output=True, pass_fds=pass_fds)
    git("init", "-q")
    git("fetch", "-q", "--depth", "1", f"file://{history}", sha)
    git("checkout", "-q", "--detach", "FETCH_HEAD")
    remotes = subprocess.run(["git", "-C", str(dest), "remote"], capture_output=True, text=True).stdout.strip()
    head = subprocess.run(["git", "-C", str(dest), "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    if remotes or head != sha:
        raise CaptureError(f"clone at {dest}: remotes {remotes!r}, head {head}")
    return dest


def wait_for_vector_index(stderr, offset, call):
    """The peer's status can report a partial Milvus collection as fully indexed."""
    deadline = time.monotonic() + call.get("timeout_s", 7200)
    with stderr.open("rb") as stream:
        stream.seek(offset)
        while True:
            for line in stream:
                if b"[BACKGROUND-INDEX]" in line and b"Indexing completed successfully!" in line:
                    return
                if b"[BACKGROUND-INDEX]" in line and b"Error during indexing" in line:
                    raise CaptureError("vector background indexing failed; see the setup log")
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise CaptureError("vector background indexing timed out")
            time.sleep(min(call.get("interval_s", 10), remaining))


class Bench:
    release = False

    def __init__(self, repo, reg_rel, bench_root, config, admission=None):
        self.repo, self.reg_rel = Path(repo), reg_rel
        self.root = Path(bench_root).resolve()
        self.cfg = config
        data = (self.repo / reg_rel).read_bytes()
        self.reg = json.loads(data)
        self.registration_sha256 = sha256(data)
        self.release = self.reg.get("schema") == gridfile.RELEASE_REGISTRATION
        self.admission = admission
        self.workspace = None
        if self.release:
            gridfile.validate_registration(self.reg, peer_release.read(
                self.repo / "bench/results/2026-09-28-0.8.0/registration.json"))
        self.round = self.reg["round"]
        if Path(self.round).name != self.round or self.round in ("", ".", ".."):
            raise CaptureError("invalid round directory")
        self.out = self.root / "grid" / "out" / self.round
        if self.release:
            self.out = self.out / self.registration_sha256
        else:
            self.out.mkdir(parents=True, exist_ok=True)

    def _release_binding(self, arm):
        self.check_host()
        info = peer_release.committed_registration(self.repo, self.repo / self.reg_rel,
                                                   self.registration_sha256)
        directory = Path(self.reg_rel).parent
        for path, digest in ((directory / "oracle.json", self.reg["oracle_sha256"]),
                             (directory / self.reg["skeleton"], self.reg["skeleton_sha256"])):
            peer_release.committed_registration(self.repo, self.repo / path, digest)
        tree = self.reg["tree"]
        receipt = self.root / "releases" / tree["commit"] / "build.json"
        peer_release.verify_build(self.repo, tree, receipt, self.cfg["bins"]["devscout"])
        if arm == "ripwire":
            binary = peer_release.identity(self.cfg["bins"][arm], peer_calls.RIPWIRE_BINARY)
            installed = peer_release.version(binary)
            if (not installed.startswith(f"ripwire {peer_calls.RIPWIRE_VERSION} (")
                    or f"built_from={peer_calls.RIPWIRE_BUILD})" not in installed):
                raise CaptureError("Ripwire executable version or build prefix differs")
        if arm == "crg":
            problems = ts_parity.peer_binary_problems(self.cfg["bins"][arm])
            if problems:
                raise CaptureError("CRG install differs from the guarded install: " + "; ".join(problems))
        binding = {"registration_sha256": info["sha256"],
                   "build_receipt_sha256": tree["build_receipt_sha256"]}
        peer_release.bind_capture(self.out.parent, binding)
        return binding

    def check_host(self):
        return peer_release.host_fds(self.admission) if self.release else ()

    def attempts(self, phase, arm):
        completed = []
        for marker in (self.out / phase / arm).glob("*/complete.json"):
            row = peer_release.read(marker)
            if (row["arm"] != arm or row["phase"] != phase
                    or row["registration_sha256"] != self.registration_sha256
                    or row["build_receipt_sha256"] != self.reg["tree"]["build_receipt_sha256"]):
                raise CaptureError("capture attempt has stale registration or build evidence")
            completed.append((row["ended_ns"], marker.parent))
        return [path for _, path in sorted(completed)]

    def _attempt(self, phase, arm, binding):
        capture = copy.copy(self)
        capture.out = peer_release.release_attempt(self.out / phase / arm, "attempt-")
        capture.workspace = capture.out
        receipt = dict(binding, phase=phase, arm=arm, started_at=utc_now(), started_ns=time.time_ns())
        peer_release.write_complete(capture.out / "started.json", receipt)
        return capture, receipt

    def _setup_for_run(self, arm, capture, receipt):
        choices = self.attempts("setup", arm)
        if not choices:
            raise CaptureError(f"{arm}: no completed setup for this registration")
        capture.workspace = choices[-1]
        receipt["setup_attempt"] = capture.workspace.name
        clone = capture.clone_dir(arm)
        if gitutil.head(clone) != self.reg["corpus"]["sha"] or gitutil._git(clone, "remote").strip():
            raise CaptureError("setup clone differs from the registered, origin-free corpus")

    def registered_cells(self, arm):
        return ([c for c in self.reg["cells"] if c["arm"] == arm and c["state"] == "run"]
                + [c for c in self.reg.get("extra_cells", []) if c["arm"] == arm])

    def arm_dir(self, arm):
        return (self.workspace or self.root / "grid") / "arms" / arm

    def clone_dir(self, arm):
        return self.arm_dir(arm) / arms.C

    def state_dir(self, arm):
        d = (self.workspace or self.root / "grid") / "state" / arm
        d.mkdir(parents=True, exist_ok=True)
        return str(d)

    def subst(self, arm):
        b = self.cfg["bins"]
        return {"devscout": b.get("devscout", ""), "rg": b.get("rg", ""), "astgrep": b.get("astgrep", ""),
                "crg": b.get("crg", ""), "ripwire": b.get("ripwire", ""),
                "C": arms.C, "root": str(self.clone_dir(arm).resolve())}

    def env(self, arm):
        st = self.state_dir(arm)
        if arm in peer_calls.CALLS:
            extra = {"CRG_DATA_DIR": str(Path(st).resolve() / "crg")} if arm == "crg" else {}
            return arms.base_env(str(Path(st).resolve()), extra)
        extra = dict(self.cfg.get("env", {}).get(arm, {}))
        if arm == "devscout":
            extra.update({"SCOUT_REGISTRY": os.path.join(st, "repos.json"),
                          "SCOUT_CONTENT_DB": os.path.join(st, "content.db")})
        prefix = self.cfg.get("path_prefix", {}).get(arm, [])
        return arms.base_env(st, extra, prefix)

    def ensure_clone(self, arm, fresh=False):
        d = self.clone_dir(arm)
        if fresh or not (d / ".git").exists():
            prepare_clone(self.cfg["history"], self.reg["corpus"]["sha"], d, self.check_host())
        self.write_arm_files(arm)
        return d

    def write_arm_files(self, arm):
        """Registered side files an arm's argv names (rule files), written verbatim."""
        for name, body in self.reg["arms"][arm].get("files", {}).items():
            if "/" in name or name.startswith("."):
                raise CaptureError(f"{arm}: arm file name {name!r} must be a plain file name")
            (self.arm_dir(arm) / name).write_text(body, encoding="utf-8")

    # ---- arm contexts ----------------------------------------------------------

    def cli(self, arm):
        return arms.CliArm(str(self.arm_dir(arm)), self.env(arm), self.subst(arm),
                           self.check_host(), self.check_host if self.release else None)

    def start_mcp(self, arm, tag):
        server = self.reg["arms"][arm]["server"] if arm == "crg" else self.cfg["servers"][arm]["argv"]
        argv = arms.expand(server, self.subst(arm))
        stderr = self.out / f"{arm}.{tag}.stderr"
        client = mcp.Client(argv, env=self.env(arm), cwd=str(self.clone_dir(arm)), stderr_path=stderr,
                            timeout=float(self.cfg.get("mcp_timeout_s", 900)), pass_fds=self.check_host(),
                            check=self.check_host if self.release else None)
        try:
            info = client.initialize()
            tools = client.list_tools()
        except BaseException:
            client.close()
            client.write_transcript(self.out / f"{arm}.{tag}.mcp.jsonl")
            raise
        (self.out / f"{arm}.tools.json").write_text(json.dumps(tools, indent=1, ensure_ascii=False))
        return client, info, tools

    def repomap(self):
        return arms.RepomapArm(self.cfg["bins"]["aider_python"],
                               str(Path(__file__).with_name("repomap_shim.py")),
                               str(self.clone_dir("repomap")), self.env("repomap"), str(self.arm_dir("repomap")),
                               self.check_host(), self.check_host if self.release else None)

    # ---- setup -------------------------------------------------------------------

    def ready_calls(self, arm, ctx, vector_log=None):
        """Registered readiness calls (index build, workspace load); timed, never scored."""
        t0 = time.perf_counter()
        log = []
        for call in self.reg["arms"][arm].get("ready", []):
            if self.release:
                self.check_host()
            if call["kind"] == "mcp":
                r = ctx.call(log, [], call["tool"], call["arguments"])
                if r.is_error:
                    if arm == "vector" and call["tool"] == "index_codebase" and vector_log is None:
                        path = arms.expand(call["arguments"], ctx.subst)["path"]
                        if r.texts == [f"Codebase '{path}' is already indexed. Use force=true to re-index."]:
                            continue
                    raise CaptureError(f"{arm} ready call {call['tool']} failed: {' '.join(r.texts)[:300]}")
                if arm == "crg":
                    data = json.loads(r.texts[0]) if len(r.texts) == 1 else {}
                    if (not isinstance(data, dict) or data.get("status") != "ok"
                            or data.get("postprocess_level") != "minimal"
                            or data.get("signatures_updated") is not True or data.get("fts_rebuilt") is not True
                            or data.get("errors") != []):
                        raise CaptureError("CRG did not establish signatures and FTS readiness")
                if arm == "vector" and call["tool"] == "index_codebase" and vector_log is None:
                    raise CaptureError("vector started a fresh index during capture; rerun setup in a fresh bench root")
            elif call["kind"] == "poll":
                if vector_log is not None:
                    wait_for_vector_index(*vector_log, call)
                deadline = time.monotonic() + call.get("timeout_s", 7200)
                while True:
                    r = ctx.call(log, [], call["tool"], call["arguments"])
                    text = " ".join(r.texts)
                    if call["done"] in text:
                        break
                    if call.get("failed") and call["failed"] in text:
                        raise CaptureError(f"{arm} readiness failed: {text[:300]}")
                    if time.monotonic() > deadline:
                        raise CaptureError(f"{arm} readiness timed out: {text[:300]}")
                    time.sleep(call.get("interval_s", 10))
        return (time.perf_counter() - t0) * 1000, log

    def setup(self, arm):
        if arm not in self.reg["arms"]:
            raise CaptureError("arm is absent from the registration")
        if not self.release:
            return self._setup(arm)
        capture, receipt = self._attempt("setup", arm, self._release_binding(arm))
        row = capture._setup(arm)
        peer_release.write_complete(capture.out / "complete.json", dict(receipt, ended_ns=time.time_ns()))
        return row

    def _setup(self, arm):
        """Setup cost, separate from every cell: fresh clone, then the arm's own index build."""
        if not self.release:
            require_registration(self.repo, self.reg_rel)
        shape = self.reg["arms"][arm]["shape"]
        row = {"arm": arm, "started_at": utc_now()}
        self.ensure_clone(arm, fresh=True)
        if arm == "devscout":
            cli = self.cli(arm)
            scout = self.clone_dir(arm) / ".git" / "scout"
            times = []
            for _ in range(5):
                if scout.exists():
                    shutil.rmtree(scout)
                o, e, rc, ms = cli.run(arms.expand(["{devscout}", "-C", "{C}", "map", "."], self.subst(arm)))
                if rc != 0:
                    raise CaptureError(f"devscout map exit {rc}: {e.decode()[-300:]}")
                times.append(round(ms / 1000, 3))
            row.update({"build_s": times, "median_s": statistics.median(times),
                        "on_disk_bytes": dir_bytes(scout)})
        elif arm == "ripwire":
            cli = self.cli(arm)
            help_out, help_err, help_rc, _ = cli.run([self.cfg["bins"][arm], "--help"])
            (self.out / "ripwire.help.stdout").write_bytes(help_out)
            (self.out / "ripwire.help.stderr").write_bytes(help_err)
            result = cli.execute(self.reg["arms"][arm]["ready"])
            (self.out / "ripwire.setup.stdout").write_bytes(result["stdout"])
            (self.out / "ripwire.setup.stderr").write_bytes(result["stderr"])
            evidence = {"help_exit": help_rc, "ready_log": result["log"]}
            peer_release.write_complete(self.out / "ripwire.setup.json", evidence)
            if help_rc != 0 or result["log"][0]["rc"] != 0:
                raise CaptureError("Ripwire readiness failed; see retained help and map streams")
            row.update(evidence, map_ms=round(result["ms"], 1), on_disk_bytes=dir_bytes(self.state_dir(arm)))
        elif shape == "mcp":
            t0 = time.perf_counter()
            vector_log = None
            if arm == "vector":
                stderr = self.out / "vector.setup.stderr"
                vector_log = (stderr, stderr.stat().st_size if stderr.exists() else 0)
            client, info, _ = self.start_mcp(arm, "setup")
            try:
                start_ms = (time.perf_counter() - t0) * 1000
                ready_ms, log = self.ready_calls(arm, arms.McpArm(client, self.subst(arm)), vector_log)
            finally:
                client.close()
                client.write_transcript(self.out / f"{arm}.setup.mcp.jsonl")
            row.update({"server": info.get("serverInfo"), "start_ms": round(start_ms, 1),
                        "ready_ms": round(ready_ms, 1), "ready_log": log})
            if vector_log is not None:
                row["background_index_verified"] = True
        elif arm == "repomap":
            spec = self.reg["arms"][arm]["ready"][0]
            res = self.repomap().execute([spec])
            row.update({"first_map_ms": round(res["ms"], 1),
                        "on_disk_bytes": dir_bytes(self.clone_dir(arm) / ".aider.tags.cache.v4")})
        row["ended_at"] = utc_now()
        (self.out / f"setup.{arm}.json").write_text(json.dumps(row, indent=1))
        return row

    # ---- run -----------------------------------------------------------------------

    def measure(self, ctx, cell):
        tid, arm = cell["task"], cell["arm"]
        captured_at = utc_now()
        first = ctx.execute(cell["calls"])
        stream_path(self.out, tid, arm, "stdout").write_bytes(first["stdout"])
        stream_path(self.out, tid, arm, "stderr").write_bytes(first["stderr"])
        calls_path = stream_path(self.out, tid, arm, "calls.json")
        calls_path.write_text(json.dumps(
            {"log": first["log"], "answer": first["answer"]}, indent=1, ensure_ascii=False))
        warm = []
        error = self.answer_error(cell, first) if self.release else None
        if error is None:
            for i in range(WARM):
                result = ctx.execute(cell["calls"])
                if self.release:
                    stem = f"warm-{i + 1}"
                    stream_path(self.out, tid, arm, f"{stem}.stdout").write_bytes(result["stdout"])
                    stream_path(self.out, tid, arm, f"{stem}.stderr").write_bytes(result["stderr"])
                    peer_release.write_complete(stream_path(self.out, tid, arm, f"{stem}.json"), result["log"])
                    error = self.answer_error(cell, result)
                    if error:
                        break
                warm.append(result)
        if error:
            return {"task": tid, "arm": arm, "captured_at": captured_at, "error": error}
        stable = all(r["stdout"] == first["stdout"] for r in warm)
        row = {"task": tid, "arm": arm, "captured_at": captured_at,
               "stream_sha256": sha256(first["stdout"]), "payload_bytes": first["payload_bytes"],
               "cold_ms": round(first["ms"], 1),
               "warm_ms": round(statistics.median(r["ms"] for r in warm), 1),
               "warm_samples_ms": [round(r["ms"], 1) for r in warm],
               "tool_calls": first["calls"], "stable_output": stable}
        if self.release:
            row.update(calls_sha256=peer_release.digest(calls_path), stderr_sha256=sha256(first["stderr"]))
        return row

    def answer_error(self, cell, result):
        arm = cell["arm"]
        if any(row.get("is_error") for row in result["log"]):
            return "MCP tool reported an error"
        if arm not in peer_calls.CALLS:
            return None
        try:
            gridfile.parse_cell(arm, tasks.TASKS[cell["task"]]["kind"], result["stdout"].decode("utf-8"),
                                result["answer"], root=self.clone_dir(arm), calls=cell["calls"], log=result["log"])
        except (parse.PeerAnswerError, UnicodeError) as error:
            return str(error)
        return None

    def run_arm(self, arm, cells, log=print):
        if arm not in self.reg["arms"]:
            raise CaptureError("arm is absent from the registration")
        if not self.release:
            return self._run_arm(arm, cells, log)
        if cells != self.registered_cells(arm):
            raise CaptureError("capture cells differ from the committed registration")
        capture, receipt = self._attempt("run", arm, self._release_binding(arm))
        self._setup_for_run(arm, capture, receipt)
        rows = capture._run_arm(arm, cells, log)
        peer_release.write_complete(capture.out / "complete.json", dict(receipt, ended_ns=time.time_ns()))
        return rows

    def _run_arm(self, arm, cells, log):
        if not self.release:
            require_registration(self.repo, self.reg_rel)
        shape = self.reg["arms"][arm]["shape"]
        if not (self.clone_dir(arm) / ".git").exists():
            raise CaptureError(f"{arm}: no clone; run setup first")
        if arm == "crg":
            data_dir = Path(self.env(arm)["CRG_DATA_DIR"])
            if not data_dir.is_dir() or not any(data_dir.rglob("*.db")):
                raise CaptureError("CRG setup graph is missing")
        if arm == "vector":
            setup = (self.workspace or self.out) / "setup.vector.json"
            if not setup.is_file() or json.loads(setup.read_text()).get("background_index_verified") is not True:
                raise CaptureError("vector needs a verified background index from setup in this bench root")
        self.write_arm_files(arm)
        results = []
        if shape == "cli":
            ctx = self.cli(arm)
            for cell in cells:
                row = self.measure(ctx, cell)
                results.append(row)
                summary = row["error"] if "error" in row else f"{row['payload_bytes']} B warm {row['warm_ms']} ms"
                log(f"{cell['task']} {arm} {summary}")
        elif shape == "mcp":
            client, info, _ = self.start_mcp(arm, "run")
            try:
                ctx = arms.McpArm(client, self.subst(arm))
                if arm != "crg":
                    ready_ms, _ = self.ready_calls(arm, ctx)
                    log(f"{arm} ready in {ready_ms:.0f} ms")
                for cell in cells:
                    try:
                        results.append(self.measure(ctx, cell))
                    except (mcp.McpError, mcp.McpTimeout, mcp.McpClosed) as e:
                        results.append({"task": cell["task"], "arm": arm, "captured_at": utc_now(),
                                        "error": type(e).__name__ if self.release else f"{type(e).__name__}: {e}"})
                    log(f"{cell['task']} {arm} {results[-1].get('payload_bytes', results[-1].get('error'))}")
            finally:
                client.close()
                client.write_transcript(self.out / f"{arm}.run.mcp.jsonl")
        elif arm == "repomap":
            ctx = self.repomap()
            for cell in cells:
                results.append(self.measure(ctx, cell))
                log(f"{cell['task']} {arm} {results[-1]['payload_bytes']} B")
        (self.out / f"run.{arm}.json").write_text(json.dumps(results, indent=1))
        return results


def stream_path(out, tid, arm, ext):
    """<out>/<task>.<arm>.<ext>, spelled out: a suffix swap on `<task>.<arm>` would drop the arm."""
    return Path(out) / f"{tid}.{arm}.{ext}"


def dir_bytes(path):
    path = Path(path)
    if path.is_file():
        return path.stat().st_size
    return sum(p.stat().st_size for p in path.rglob("*") if p.is_file()) if path.exists() else 0


def load_config(path):
    cfg = json.loads(Path(path).read_text(encoding="utf-8"))
    for key in ("history", "bins", "servers"):
        if key not in cfg:
            raise CaptureError(f"bench config lacks {key!r}")
    return cfg


def host_load():
    try:
        return [round(x, 2) for x in os.getloadavg()]
    except OSError:
        return None


if __name__ == "__main__":
    sys.exit("use python3 -m grid")
