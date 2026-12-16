"""Clone preparation, arm start-up and cell capture.

Layout under the bench root (never inside a repository):
  grid/arms/<arm>/bench/corpora/csharp   the arm's own clone; cwd is grid/arms/<arm>
  grid/state/<arm>/                      HOME, TMPDIR, index state
  grid/out/<round>/                      verbatim streams, call logs, MCP transcripts, setup rows

Each cell runs cold once and warm five times; the first run's streams are stored before
anything parses them. `setup` and `run` refuse to start unless the round's registration is
committed and unmodified, which makes "predicted before measured" structural.
"""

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
from grid import arms, mcp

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


def prepare_clone(history, sha, dest):
    """A single-commit clone of `sha` from a local history source; no remote is ever added."""
    dest = Path(dest)
    if dest.exists():
        shutil.rmtree(dest)
    dest.mkdir(parents=True)

    def git(*args):
        subprocess.run(["git", "-C", str(dest), *args], check=True, capture_output=True)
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
    def __init__(self, repo, reg_rel, bench_root, config):
        self.repo, self.reg_rel = Path(repo), reg_rel
        self.root = Path(bench_root)
        self.cfg = config
        self.reg = json.loads((self.repo / reg_rel).read_text(encoding="utf-8"))
        self.round = self.reg["round"]
        self.out = self.root / "grid" / "out" / self.round
        self.out.mkdir(parents=True, exist_ok=True)

    def arm_dir(self, arm):
        return self.root / "grid" / "arms" / arm

    def clone_dir(self, arm):
        return self.arm_dir(arm) / arms.C

    def state_dir(self, arm):
        d = self.root / "grid" / "state" / arm
        d.mkdir(parents=True, exist_ok=True)
        return str(d)

    def subst(self, arm):
        b = self.cfg["bins"]
        return {"devscout": b.get("devscout", ""), "rg": b.get("rg", ""), "astgrep": b.get("astgrep", ""),
                "C": arms.C, "root": str(self.clone_dir(arm))}

    def env(self, arm):
        st = self.state_dir(arm)
        extra = dict(self.cfg.get("env", {}).get(arm, {}))
        if arm == "devscout":
            extra.update({"SCOUT_REGISTRY": os.path.join(st, "repos.json"),
                          "SCOUT_CONTENT_DB": os.path.join(st, "content.db")})
        prefix = self.cfg.get("path_prefix", {}).get(arm, [])
        return arms.base_env(st, extra, prefix)

    def ensure_clone(self, arm, fresh=False):
        d = self.clone_dir(arm)
        if fresh or not (d / ".git").exists():
            prepare_clone(self.cfg["history"], self.reg["corpus"]["sha"], d)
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
        return arms.CliArm(str(self.arm_dir(arm)), self.env(arm), self.subst(arm))

    def start_mcp(self, arm, tag):
        spec = self.cfg["servers"][arm]
        argv = arms.expand(spec["argv"], self.subst(arm))
        stderr = self.out / f"{arm}.{tag}.stderr"
        client = mcp.Client(argv, env=self.env(arm), cwd=str(self.clone_dir(arm)), stderr_path=stderr,
                            timeout=float(self.cfg.get("mcp_timeout_s", 900)))
        info = client.initialize()
        tools = client.list_tools()
        (self.out / f"{arm}.tools.json").write_text(json.dumps(tools, indent=1, ensure_ascii=False))
        return client, info, tools

    def repomap(self):
        return arms.RepomapArm(self.cfg["bins"]["aider_python"],
                               str(Path(__file__).with_name("repomap_shim.py")),
                               str(self.clone_dir("repomap")), self.env("repomap"), str(self.arm_dir("repomap")))

    # ---- setup -------------------------------------------------------------------

    def ready_calls(self, arm, ctx, vector_log=None):
        """Registered readiness calls (index build, workspace load); timed, never scored."""
        t0 = time.perf_counter()
        log = []
        for call in self.reg["arms"][arm].get("ready", []):
            if call["kind"] == "mcp":
                r = ctx.call(log, [], call["tool"], call["arguments"])
                if r.is_error:
                    if arm == "vector" and call["tool"] == "index_codebase" and vector_log is None:
                        path = arms.expand(call["arguments"], ctx.subst)["path"]
                        if r.texts == [f"Codebase '{path}' is already indexed. Use force=true to re-index."]:
                            continue
                    raise CaptureError(f"{arm} ready call {call['tool']} failed: {' '.join(r.texts)[:300]}")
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
        """Setup cost, separate from every cell: fresh clone, then the arm's own index build."""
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
        runs = [ctx.execute(cell["calls"]) for _ in range(1 + WARM)]
        first = runs[0]
        stream_path(self.out, tid, arm, "stdout").write_bytes(first["stdout"])
        stream_path(self.out, tid, arm, "stderr").write_bytes(first["stderr"])
        stream_path(self.out, tid, arm, "calls.json").write_text(json.dumps(
            {"log": first["log"], "answer": first["answer"]}, indent=1, ensure_ascii=False))
        stable = all(r["stdout"] == first["stdout"] for r in runs[1:])
        return {"task": tid, "arm": arm, "captured_at": captured_at,
                "stream_sha256": sha256(first["stdout"]), "payload_bytes": first["payload_bytes"],
                "cold_ms": round(first["ms"], 1),
                "warm_ms": round(statistics.median(r["ms"] for r in runs[1:]), 1),
                "warm_samples_ms": [round(r["ms"], 1) for r in runs[1:]],
                "tool_calls": first["calls"], "stable_output": stable}

    def run_arm(self, arm, cells, log=print):
        require_registration(self.repo, self.reg_rel)
        shape = self.reg["arms"][arm]["shape"]
        if not (self.clone_dir(arm) / ".git").exists():
            raise CaptureError(f"{arm}: no clone; run setup first")
        if arm == "vector":
            setup = self.out / "setup.vector.json"
            if not setup.is_file() or json.loads(setup.read_text()).get("background_index_verified") is not True:
                raise CaptureError("vector needs a verified background index from setup in this bench root")
        self.write_arm_files(arm)
        results = []
        if shape == "cli":
            ctx = self.cli(arm)
            for cell in cells:
                results.append(self.measure(ctx, cell))
                log(f"{cell['task']} {arm} {results[-1]['payload_bytes']} B warm {results[-1]['warm_ms']} ms")
        elif shape == "mcp":
            client, info, _ = self.start_mcp(arm, "run")
            try:
                ctx = arms.McpArm(client, self.subst(arm))
                ready_ms, _ = self.ready_calls(arm, ctx)
                log(f"{arm} ready in {ready_ms:.0f} ms")
                for cell in cells:
                    try:
                        results.append(self.measure(ctx, cell))
                    except (mcp.McpError, mcp.McpTimeout, mcp.McpClosed) as e:
                        results.append({"task": cell["task"], "arm": arm, "captured_at": utc_now(),
                                        "error": f"{type(e).__name__}: {e}"})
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
