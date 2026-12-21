"""Arm contexts and the registered call chains.

Every argv and MCP call a cell makes is expanded from the registration file and logged before
it runs. Machine-specific locations (binaries, caches) come from a bench-root config file and
never from the registration, so the committed registration names no local path.

Placeholders expanded in registered calls:
  {devscout} {rg} {astgrep}   binaries from the bench config
  {C}                         the corpus prefix every arm prints, bench/corpora/csharp
  {root}                      the absolute clone root, for MCP tools that require one
"""

import json
import os
import re
import subprocess
import time

from grid import mcp

C = "bench/corpora/csharp"
SEP = b"----\n"
DECL = (r"^\s*(?:(?:public|internal|private|protected|static|sealed|abstract|partial|readonly|unsafe|new|file)\s+)*"
        r"(?:class|interface|struct|record|enum)\s+(\w+)")
# rg prints `path:line:text` for several files and `line:text` for one.
HIT_RE = re.compile(r"^(?:[^:]*\.cs:)?\d+:(.*)$")
TYPE_KINDS = {"Class", "Interface", "Struct", "Enum", "Record", "Delegate"}
DEAD_PROXY = "http://127.0.0.1:9"


def expand(value, subst):
    if isinstance(value, str):
        return re.sub(r"\{(\w+)\}", lambda m: subst.get(m.group(1), m.group(0)), value)
    if isinstance(value, list):
        return [expand(v, subst) for v in value]
    if isinstance(value, dict):
        return {k: expand(v, subst) for k, v in value.items()}
    return value


def unexpand(value, subst):
    """Replace expanded absolute values by their placeholder, for anything stored."""
    if isinstance(value, str):
        for k, v in sorted(subst.items(), key=lambda kv: -len(kv[1])):
            if v and os.path.isabs(v):
                value = value.replace(v, "{" + k + "}")
        return value
    if isinstance(value, list):
        return [unexpand(v, subst) for v in value]
    if isinstance(value, dict):
        return {k: unexpand(v, subst) for k, v in value.items()}
    return value


def base_env(state_dir, extra=None, path_prefix=()):
    """Isolated environment: HOME and TMPDIR under the arm's state directory, every proxy
    pointed at a closed local port so no measured invocation can reach the network."""
    env = {
        "PATH": os.pathsep.join([*path_prefix, "/usr/bin", "/bin", "/usr/sbin", "/sbin"]),
        "HOME": os.path.join(state_dir, "home"), "TMPDIR": os.path.join(state_dir, "tmp"),
        "LANG": "en_US.UTF-8", "LC_ALL": "en_US.UTF-8",
        "HTTP_PROXY": DEAD_PROXY, "HTTPS_PROXY": DEAD_PROXY, "ALL_PROXY": DEAD_PROXY,
        "http_proxy": DEAD_PROXY, "https_proxy": DEAD_PROXY, "all_proxy": DEAD_PROXY,
        "NO_PROXY": "localhost,127.0.0.1", "no_proxy": "localhost,127.0.0.1",
        "DOTNET_CLI_TELEMETRY_OPTOUT": "1",
    }
    for d in ("home", "tmp"):
        os.makedirs(os.path.join(state_dir, d), exist_ok=True)
    env.update(extra or {})
    return env


class CliArm:
    """Runs argv from the arm directory; the chain's calls are concatenated with `----\\n`."""

    def __init__(self, cwd, env, subst, pass_fds=(), check=None):
        self.cwd, self.env, self.subst = cwd, env, subst
        self.pass_fds, self.check = pass_fds, check

    def run(self, argv):
        if self.check:
            self.check()
        t0 = time.perf_counter()
        p = subprocess.run(argv, cwd=self.cwd, env=self.env, capture_output=True, pass_fds=self.pass_fds)
        return p.stdout, p.stderr, p.returncode, (time.perf_counter() - t0) * 1000

    def execute(self, calls):
        out, err, ms, log = [], b"", 0.0, []
        for spec in calls:
            if spec["kind"] == "argv":
                argv = expand(spec["argv"], self.subst)
                log.append({"argv": spec["argv"]})
                o, e, rc, t = self.run(argv)
                out.append(o)
                err += e
                ms += t
                log[-1]["rc"] = rc
            elif spec["kind"] == "rg-impact-chain":
                o, e, t, chain_log = self.rg_chain(spec["seed"])
                out.append(o)
                err += e
                ms += t
                log.extend(chain_log)
            else:
                raise ValueError(f"cli arm cannot run call kind {spec['kind']!r}")
        stdout = SEP.join(out)
        return {"stdout": stdout, "stderr": err, "ms": ms, "calls": len(log), "log": log,
                "payload_bytes": len(stdout), "answer": None}

    def rg_chain(self, seed):
        """The four-call rg impact chain of the earlier rounds, argv for argv."""
        rg = self.subst["rg"]
        log, parts, err, total = [], [], b"", 0.0

        def call(argv):
            nonlocal err, total
            log.append({"argv": unexpand(argv, self.subst)})
            o, e, rc, t = self.run(argv)
            log[-1]["rc"] = rc
            err += e
            total += t
            parts.append(o)
            return o

        o1 = call([rg, "-n", "-e", DECL, f"{C}/{seed}"])
        types1 = sorted({re.search(DECL, line.split(":", 1)[1]).group(1)
                         for line in o1.decode().splitlines() if line})
        o2 = call([rg, "-l", "-w", "-g", "*.cs"] + sum((["-e", t] for t in types1), []) + [C])
        hop1 = [line for line in o2.decode().splitlines() if line and line != f"{C}/{seed}"]
        o3 = call([rg, "-n", "-e", DECL] + hop1)
        types3 = sorted({re.search(DECL, HIT_RE.match(line).group(1)).group(1)
                         for line in o3.decode().splitlines() if line})
        call([rg, "-l", "-w", "-g", "*.cs"] + sum((["-e", t] for t in types3), []) + [C])
        return SEP.join(parts), err, total, log


def _json(text):
    try:
        return json.loads(text)
    except ValueError:
        return None


def overview_types(text):
    """Name paths of the types in a serena get_symbols_overview (depth 1) answer. A type is named
    by its namespace-qualified path (`Namespace/Type`): the bare name is ambiguous with the
    type's own constructors, and the server refuses an ambiguous name path."""
    d = _json(text)
    names = []

    def walk(node, prefix):
        if isinstance(node, dict):
            for kind, items in node.items():
                if kind in TYPE_KINDS and isinstance(items, list):
                    names.extend(prefix + i for i in items if isinstance(i, str))
                elif kind == "Namespace" and not prefix and isinstance(items, list):
                    for ns in items:
                        if isinstance(ns, dict):
                            for ns_name, body in ns.items():
                                walk(body, ns_name + "/")
    walk(d, "")
    return sorted(set(names))


def referencing_files(text):
    d = _json(text)
    return set(d) if isinstance(d, dict) else set()


class McpArm:
    """One server process per arm, started and made ready before any cell is timed."""

    def __init__(self, client, subst):
        self.client, self.subst = client, subst

    def call(self, log, results, tool, arguments):
        args = expand(arguments, self.subst)
        log.append({"tool": tool, "arguments": unexpand(args, self.subst)})
        try:
            r = self.client.call(tool, args)
            log[-1].update({"ms": round(r.ms, 1), "is_error": r.is_error})
            results.append(r)
            return r
        except (mcp.McpError, mcp.McpTimeout, mcp.McpClosed) as e:
            log[-1].update({"error": f"{type(e).__name__}: {e}"})
            raise

    def execute(self, calls):
        log, results, answer = [], [], []
        for spec in calls:
            if spec["kind"] == "mcp":
                answer.append(self.call(log, results, spec["tool"], spec["arguments"]))
            elif spec["kind"] == "serena-refs-chain":
                answer.extend(self.serena_refs(log, results, spec["symbol"]))
            elif spec["kind"] == "serena-impact-chain":
                answer.extend(self.serena_impact(log, results, spec["seed"]))
            else:
                raise ValueError(f"mcp arm cannot run call kind {spec['kind']!r}")
        texts = [t for r in results for t in r.texts]
        stdout = SEP.join(t.encode("utf-8") for t in texts)
        return {"stdout": unexpand(stdout.decode("utf-8"), self.subst).encode("utf-8"), "stderr": b"",
                "ms": sum(r.ms for r in results), "calls": len(log), "log": log,
                "payload_bytes": sum(r.payload_bytes for r in results),
                "answer": [(r.name, unexpand(t, self.subst)) for r in answer for t in r.texts]}

    def serena_refs(self, log, results, symbol):
        """find_symbol, then find_referencing_symbols at each type declaration it returns, named by
        the name path find_symbol gave it."""
        found = self.call(log, results, "find_symbol", {"name_path_pattern": symbol})
        decls = set()
        for text in found.texts:
            for s in _json(text) or []:
                if isinstance(s, dict) and s.get("kind") in TYPE_KINDS and \
                        s.get("name_path", "").split("/")[-1] == symbol and s.get("relative_path"):
                    decls.add((s["name_path"], s["relative_path"]))
        answer = []
        for name_path, rel in sorted(decls):
            answer.append(self.call(log, results, "find_referencing_symbols",
                                    {"name_path": name_path, "relative_path": rel}))
        return answer

    def serena_impact(self, log, results, seed):
        """Two hops by chaining: the seed's types, their referencing files, then the same for
        each hop-1 file."""
        answer, hop1 = [], set()
        ov = self.call(log, results, "get_symbols_overview", {"relative_path": seed, "depth": 1})
        for t in overview_types(ov.texts[0] if ov.texts else ""):
            r = self.call(log, results, "find_referencing_symbols", {"name_path": t, "relative_path": seed})
            answer.append(r)
            for text in r.texts:
                hop1 |= referencing_files(text)
        hop1.discard(seed)
        for f in sorted(hop1):
            ov = self.call(log, results, "get_symbols_overview", {"relative_path": f, "depth": 1})
            for t in overview_types(ov.texts[0] if ov.texts else ""):
                answer.append(self.call(log, results, "find_referencing_symbols",
                                        {"name_path": t, "relative_path": f}))
        return answer


class RepomapArm:
    def __init__(self, python, shim, root, env, cwd, pass_fds=(), check=None):
        self.python, self.shim, self.root, self.env, self.cwd = python, shim, root, env, cwd
        self.pass_fds, self.check = pass_fds, check

    def argv(self, spec):
        a = [self.python, self.shim, "--root", self.root, "--model", spec["model"]]
        if spec.get("map_tokens") is not None:
            a += ["--map-tokens", str(spec["map_tokens"])]
        for f in spec.get("chat_files", []):
            a += ["--chat-file", f]
        for f in spec.get("mentioned_files", []):
            a += ["--mentioned-file", f]
        for i in spec.get("mentioned_idents", []):
            a += ["--mentioned-ident", i]
        return a

    def execute(self, calls):
        if len(calls) != 1 or calls[0]["kind"] != "repomap":
            raise ValueError("repomap arm takes exactly one repomap call")
        spec = calls[0]
        if self.check:
            self.check()
        p = subprocess.run(self.argv(spec), cwd=self.cwd, env=self.env, capture_output=True,
                           pass_fds=self.pass_fds)
        lines = [line for line in p.stdout.decode("utf-8", "replace").splitlines() if line.strip()]
        if p.returncode != 0 or not lines:
            raise RuntimeError(f"repomap shim exit {p.returncode}: {p.stderr.decode('utf-8', 'replace')[-400:]}")
        d = json.loads(lines[-1])
        text = d["map"].encode("utf-8")
        return {"stdout": text, "stderr": p.stderr, "ms": d["ms"], "calls": 1,
                "log": [{"repomap": {k: v for k, v in spec.items() if k != "kind"}}],
                "payload_bytes": len(text), "answer": None}
