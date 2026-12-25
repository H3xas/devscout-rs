"""A scratch repository that holds a small replacement round, its corpus history and a stand-in CLI.

Every command runs as `python3 -m lanes` inside the scratch repository, so the tests see the same
gates, receipts and exit codes as the operator. The stand-in CLI never opens a connection.
"""

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from lanes import headline, judge, judge_proof, policy, record, seal

BENCH = Path(__file__).resolve().parents[2]
ROUND = "2030-01-02-9.9.9"
REPLACED = "2030-01-01-9.9.9"
SOURCE = "2029-12-31-9.9.9"
CANDIDATES = 10
TICKETS = ("G1", "G2", "G3", "G4")
CLI = "9.9.9"
MODEL = "model-under-test"
GIT_ENV = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.invalid",
               GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.invalid",
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")

STUB = r'''#!{python}
import json, os, re, sys, time
from pathlib import Path

here = Path(__file__).resolve().parent
if sys.argv[1:] == ["--version"]:
    print("{cli} (stand-in)")
    sys.exit(0)
if sys.argv[1:] == ["auth", "status"]:
    assert "ANTHROPIC_API_KEY" not in os.environ and os.environ.get("CLAUDE_CODE_OAUTH_TOKEN")
    assert all(not tuple(Path(os.environ[key]).iterdir()) for key in ("HOME", "CLAUDE_CONFIG_DIR"))
    print(json.dumps({{"loggedIn": True, "authMethod": "oauth_token", "apiProvider": "firstParty"}}))
    sys.exit(0)
argv, prompt = sys.argv[1:], sys.stdin.read()
if "--max-budget-usd" in argv:
    assert "ANTHROPIC_API_KEY" not in os.environ and os.environ.get("CLAUDE_CODE_OAUTH_TOKEN")
    for key in ("HOME", "CLAUDE_CONFIG_DIR"):
        profile = Path(os.environ[key])
        assert profile.stat().st_mode & 0o777 == 0o700 and not tuple(profile.iterdir())
        (profile / "generated").write_text("temporary")
value = lambda flag: argv[argv.index(flag) + 1]
tools = [t for t in value("--tools").split(",") if t]
repaired = "--system-prompt" in argv
labels = re.findall(r"^## Candidate (L\d\d)$", prompt, re.M)
if labels:
    ticket = re.search(r"Symptom of (G\d)\.", prompt)[1]
    recorded = "recorded attempt" in prompt
    key = ("repaired-" if repaired else "control-") + ticket if recorded else "judge-" + ticket
    default = "verdicts" if repaired else "markup"
elif prompt.startswith("List the files"):
    key, default = "smoke-" + ("none" if "Grep" in tools else "index"), "turns"
else:
    key, default = "-".join(prompt.split()[1:3]), "edit"
calls = here / "calls"
calls.mkdir(exist_ok=True)
n = 1
while True:
    try:
        with open(calls / f"{{key}}.{{n}}", "x") as log:
            json.dump({{"system": value("--system-prompt") if repaired else None, "prompt": prompt, "tools": tools}}, log)
        break
    except FileExistsError:
        n += 1
plan = json.loads((here / "actions.json").read_text()).get(key, [])
action, _, price = (plan[n - 1] if n <= len(plan) and plan[n - 1] else default).partition("@")


def emit(**event):
    print(json.dumps(event), flush=True)


def say(text, mid="m1", **block):
    content = [dict(block, type="tool_use")] if block else [{{"type": "text", "text": text}}]
    emit(type="assistant", message={{"id": mid, "content": content, "usage": {{
        "input_tokens": 100, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0, "output_tokens": 3}}}})


def result(text, **over):
    paid = {{"total_cost_usd": float(price)}} if price else {{}}
    if not price and "--max-budget-usd" in argv:
        paid = {{"total_cost_usd": 0.02}}
    event = dict(type="result", subtype="success", is_error=False, result=text, stop_reason="end_turn")
    emit(**{{**event, **paid, **over}})


ZERO = dict.fromkeys(("input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"), 0)
MARKUP = 'cd /work && ls\n<invoke name="Bash">\n<parameter name="command">ls</parameter>\n</invoke>'
VERDICTS = "\n".join(f"{{label}}: partial - stand-in reason" for label in labels)
emit(type="system", subtype="init", model=value("--model"), tools=tools, mcp_servers=[],
     claude_code_version="{cli}", permissionMode="dontAsk")
if action == "late-limit":
    time.sleep(1)
    action = "limit"
if action in ("limit", "transport"):
    text = "You've hit your session limit · resets 3pm" if action == "limit" else "API Error: 529 Overloaded"
    emit(type="assistant", message={{"id": "s", "model": "<synthetic>", "usage": ZERO,
                                    "content": [{{"type": "text", "text": text}}]}})
    result(text, is_error=True, terminal_reason="api_error", usage=ZERO, total_cost_usd=float(price) if price else 0)
    sys.exit(1)
if action == "turns" and "--max-turns" in argv:
    say("fixture")
    result("one turn", subtype="error_max_turns", is_error=True)
elif action == "turns":
    for i in range(4):
        say("", mid=f"m{{i}}", id=f"t{{i}}", name="Read", input={{"file_path": "src/One.cs"}})
        time.sleep(0.05)
    result("done")
elif action in ("cut", "cut-markup"):
    say(MARKUP if action == "cut-markup" else "L01: partial - half an answer")
    sys.exit(1)
elif action == "hang":
    say("thinking")
    time.sleep(120)
elif action in ("markup", "mixed", "verdicts", "malformed", "slow"):
    if action == "slow":
        time.sleep(1)
    text = {{"markup": MARKUP, "mixed": VERDICTS + "\n" + MARKUP, "verdicts": VERDICTS, "malformed": "L01: good",
            "slow": VERDICTS}}[action]
    say(text)
    result(text)
elif key.endswith("-void"):
    text = "```\nsrc/Nothing.cs\n```"
    say(text)
    result(text)
else:
    command = "git log -n 3 --stat" if action == "unclassifiable" else "ls src"
    say("", id="t1", name="Bash", input={{"command": command}})
    source = Path("src/One.cs")
    source.write_text(source.read_text().replace("line 10 ", f"line 10 of attempt {{n}} "))
    say("changed one file", mid="m2")
    result("changed one file")
'''


def git(repo, *args):
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True, text=True,
                          env=GIT_ENV).stdout


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def _source(name):
    return "".join(f"    // {name} line {i} {'text ' * 14}\n" for i in range(1, 121))


class RoundRepo:
    def __init__(self, runs=5, rule="exclude"):
        self.tmp = tempfile.TemporaryDirectory()
        base = Path(self.tmp.name).resolve()
        self.base, self.repo, self.history = base, base / "repo", base / "history"
        self.bench_root, self.bin, self.home = base / "bench-root", base / "bin", base / "home"
        for directory in (self.bench_root, self.bin, self.home, self.history / "src"):
            directory.mkdir(parents=True, mode=0o700)
        self.runs, self.rule = runs, rule
        self._history()
        self._programs()
        self._repository()

    def close(self):
        self.tmp.cleanup()

    # ------------------------------------------------------------ inputs

    def _history(self):
        git(self.base, "init", "-q", str(self.history))
        names = ("One", "Two", "Three")

        def commit(message):
            git(self.history, "add", "-A")
            git(self.history, "commit", "-q", "-m", message)
            return git(self.history, "rev-parse", "HEAD").strip()

        for name in names:
            (self.history / "src" / f"{name}.cs").write_text(_source(name))
        self.bases = {}
        for ticket in TICKETS:
            (self.history / "README").write_text(f"{ticket}\n")
            self.bases[ticket] = commit(ticket)

    def _programs(self):
        for name, text in (("devscout", "#!/bin/sh\nexit 0\n"), ("rg", "#!/bin/sh\nexit 0\n"),
                           ("claude", STUB.format(python=sys.executable, cli=CLI))):
            (self.bin / name).write_text(text)
            (self.bin / name).chmod(0o755)
        self.act({})

    def act(self, actions):
        """Give the stand-in CLI its answer per session kind, in call order, and forget earlier calls."""
        shutil.rmtree(self.bin / "calls", ignore_errors=True)
        (self.bin / "actions.json").write_text(json.dumps(actions))

    def calls(self, prefix=""):
        folder = self.bin / "calls"
        return sorted(p.name for p in folder.glob(f"{prefix}*")) if folder.is_dir() else []

    def call(self, name):
        return json.loads((self.bin / "calls" / name).read_text())

    @property
    def folder(self):
        return self.repo / seal.round_path(ROUND)

    @property
    def results(self):
        return self.repo / "bench" / "results" / ROUND

    @property
    def doc(self):
        return self.repo / "docs" / "result.md"

    def _repository(self):
        git(self.base, "init", "-q", str(self.repo))
        lanes = self.repo / seal.SOURCE_DIR
        (lanes / "tests").mkdir(parents=True)
        for path in (BENCH / "lanes").glob("*.py"):
            shutil.copy(path, lanes / path.name)
        (lanes / "tests" / "__init__.py").write_text("")
        for name in ("benchmark_host.py", "benchmark_publication.py", "gitutil.py", "markers.py"):
            shutil.copy(BENCH / name, self.repo / "bench" / name)
        shared = self.repo / seal.SHARED_DIR
        (shared / "prompts").mkdir(parents=True)
        (shared / "prompts" / "judge.md").write_text("Grade each candidate as correct, partial or wrong.\n")
        for ticket in TICKETS:
            (shared / f"{ticket}-ticket.md").write_text(f"# {ticket}\n\n## Ticket\n\nSymptom of {ticket}.\n")
            (shared / f"{ticket}-fix.diff").write_text("--- a/src/One.cs\n+++ b/src/One.cs\n@@ -1 +1 @@\n-a\n+b\n")
            (shared / f"{ticket}-truth.json").write_text(json.dumps({
                "schema": "agent-outcome-truth/1", "id": ticket, "repo": "example/corpus", "issue": 1, "fix": "f" * 40,
                "base": self.bases[ticket], "files": ["src/One.cs", "src/Two.cs"], "hunks": {"src/One.cs": [[10, 1]]},
                "graph_only": ["src/Two.cs"], "best_term": "one", "best_term_recall": 0.5, "excluded_test_files": []}))
            for arm in ("index", "none", "void"):
                (shared / "prompts" / f"{ticket}-{arm}.md").write_text(f"prompt {ticket} {arm}\n")
        seal.write_manifest(shared, seal.build(shared, "2030-01-01"))
        self.doc.parent.mkdir()
        self.doc.write_text("# Results\n\n" + "\n".join(
            f"<!-- generated:{name} -->\n<!-- /generated -->\n" for name in headline.SECTIONS))
        self.commit("shared inputs")
        git(self.repo, "tag", "v9.9.9")
        self.folder.mkdir(parents=True)
        (self.folder / "judge-system.md").write_text("You are a grader with no tools.\n")
        (self.folder / "judge-reply.md").write_text("## Reply\n\nReply with one line per label.\n")
        self.packets = {
            "schema": judge_proof.PACKETS_SCHEMA, "round": ROUND, "source_round": SOURCE, "control_packet": "G4",
            "earlier_proofs": [{"commit": "e" * 40, "packets": "stand-in packets", "control_sessions": 16,
                                "control_failures": 0}],
            "packets": {name: {"sha256": hashlib.sha256(text.encode()).hexdigest(), "bytes": len(text.encode()),
                               "candidates": CANDIDATES} for name, text in self._source_round().items()}}
        self.write(self.folder / judge_proof.PACKETS, self.packets)
        self.register()
        self.commit("register the round")

    def _source_round(self):
        """An earlier round with published verdicts and retained diffs. -> its judge packets"""
        results = self.repo / "bench" / "results" / SOURCE
        lanes = seal.round_root(self.bench_root, SOURCE) / "lanes"
        p = {"round": SOURCE, "tickets": list(TICKETS), "shuffle_seed": "seed-of-" + SOURCE}
        records = {}
        for ticket in TICKETS:
            for run in range(1, CANDIDATES // 2 + 1):
                for arm in ("index", "none"):
                    lane = f"{ticket}-{arm}-{run}"
                    records[lane] = record.build(
                        lane=lane, ticket=ticket, arm=arm, run=run, base=self.bases[ticket], state="completed",
                        stop_reason="end_turn", attempts=[{"n": 1, "outcome": "completed"}], init={}, summary={},
                        index_build_ms=None, touched_files=[], hunks={}, diff_sha256="0" * 64, stream_sha256="0" * 64,
                        outside_paths=0)
                    record.write(results / "lanes", records[lane])
                    (lanes / lane / "attempt-1").mkdir(parents=True)
                    (lanes / lane / "attempt-1" / "diff.patch").write_text(
                        f"--- a/src/One.cs\n+++ b/src/One.cs\n@@ -1 +1 @@\n-a\n+recorded attempt {run} of {arm}\n")
        self.write(results / "judge.json", {"schema": "judge/1", "verdicts": {}})
        folder = self.repo / seal.round_path(SOURCE)
        folder.mkdir(parents=True)
        self.write(folder / "preregistration.json", p)
        return judge.round_packets(p, records, lanes, self.repo / seal.SHARED_DIR)[0]

    def registration(self, **over):
        order = [f"{t}-{arm}-{r}" for r in range(1, self.runs + 1) for t in TICKETS for arm in ("index", "none")]
        out = {
            "schema": seal.REGISTRATION_V2, "round": ROUND, "corpus": {"repo": "example/corpus"},
            "replaces": {"round": REPLACED, "reason": "one blind judge used its attempts without a usable verdict"},
            "tree": {"ref": "v9.9.9", "commit": git(self.repo, "rev-parse", "v9.9.9^{commit}").strip()},
            "model": MODEL, "effort": "xhigh", "cli_version": CLI, "setting_sources": "",
            "judge": {"model": MODEL, "effort": "xhigh", "attempts_max": 3,
                      "system_text": "judge-system.md", "reply_text": "judge-reply.md"},
            "judge_proof": judge_proof.RECEIPT, "classifier_rule": self.rule,
            "tickets": list(TICKETS), "arms": ["index", "none"], "runs_per_arm": self.runs, "void_runs": 1,
            "arm_tools": policy.expected_tools(), "void_threshold": 0.5, "shuffle_seed": "seed-of-" + ROUND,
            "attempts_max": 3, "parallel": 5, "lane_order": order + [f"{t}-void" for t in TICKETS],
            "caps": {"turns": 200, "context_tokens": 30000000, "wall_seconds": 600},
            "rules": {"spend_limit": "registered"}, "falsification": {"refuted_when": ["H1"], "text": "stand-in"},
            "predictions": [{"id": "H1", "text": "coverage", "predicate": {
                "metric": "file_coverage", "stat": "median", "scope": "each_ticket",
                "compare": {"arm_a": "index", "arm_b": "none", "op": ">=", "margin": 0.1, "mode": "abs"}}}],
            "tool_policy": {"version": policy.VERSION, "null_output": "/dev/null", "sources": seal.sources(self.repo)},
        }
        out.update(over)
        return out

    def register(self, **over):
        self.write(self.folder / "preregistration.json", self.registration(**over))

    @staticmethod
    def write(path, value):
        Path(path).write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")

    def commit(self, message):
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", message)
        return git(self.repo, "rev-parse", "HEAD").strip()

    # ------------------------------------------------------------ commands

    def environment(self, credential=True, **extra):
        env = {"PATH": f"{self.bin}:/usr/bin:/bin", "HOME": str(self.home), "PYTHONDONTWRITEBYTECODE": "1",
               "LANG": "en_US.UTF-8", **extra}
        if credential:
            env["ANTHROPIC_API_KEY"] = "stand-in-credential"
        return env

    def retained(self):
        """Every path under the bench root except those of the source round."""
        kept = seal.round_root(self.bench_root, SOURCE)
        return sorted(str(p.relative_to(self.bench_root)) for p in self.bench_root.rglob("*")
                      if p != kept.parent and p != kept and kept not in p.parents)

    def arguments(self, command, *more):
        out = [sys.executable, "-m", "lanes", command]
        if command != "seal" or more:
            out += ["--round", ROUND]
        if command in ("batch", "judge-batch", "judge-proof", "smoke", "status", "unblind"):
            out += ["--bench-root", str(self.bench_root)]
        if command in ("batch", "judge-batch", "judge-proof", "smoke"):
            out += ["--history", str(self.history)]
        if command in ("batch", "judge-batch", "smoke"):
            out += ["--devscout", str(self.bin / "devscout")]
        if command == "judge-proof":
            for flag, value in (("--max-sessions", "40"), ("--max-price", "200")):
                out += [] if flag in more else [flag, value]
        return out + list(more)

    def lanes(self, command, *more, credential=True, **extra):
        return self.run(self.arguments(command, *more), credential, **extra)

    def run(self, argv, credential=True, **extra):
        return subprocess.run(argv, cwd=self.repo / "bench", capture_output=True, text=True,
                              env=self.environment(credential, **extra))

    def start(self, command, *more):
        return subprocess.Popen(self.arguments(command, *more), cwd=self.repo / "bench", stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True, env=self.environment())

    def prove_and_seal(self):
        """Pass the judge proof with the stand-in CLI and commit the sealed round."""
        proof = self.lanes("judge-proof")
        if proof.returncode:
            raise AssertionError(proof.stdout + proof.stderr)
        written = self.lanes("seal", "--date", "2030-01-02")
        if written.returncode:
            raise AssertionError(written.stdout + written.stderr)
        self.act({})
        commit = self.commit("seal the round")
        while time.time() < int(git(self.repo, "show", "-s", "--format=%ct", commit)) + 1:
            time.sleep(0.05)
        return commit
