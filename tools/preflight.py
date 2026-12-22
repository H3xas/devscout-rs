#!/usr/bin/env python3
"""Authoritative local and CI policy inventory against an explicit target."""

from dataclasses import dataclass
import importlib.util
import json
import os
from pathlib import Path
import re
import sys

from preflight_diagnostics import Normalizer, compare, read_run
from preflight_input import (Refusal, Violation, Runner, Snapshot, comparison, display, git,
                             git_env, rename_map, resolve, unreadable)
from preflight_policy import check_classifier, check_policy, sizes
from preflight_producer import Producer


@dataclass(frozen=True)
class Gate:
    name: str
    argv: tuple
    when: str = "always"


GATES = (
    Gate("scanner-selfcheck", ("python3", ".claude/hooks/comment-hygiene.py", "--selfcheck")),
    Gate("source-comments", ("python3", "tools/check-comment-hygiene.py")),
    Gate("submitted-comments", ("python3", "tools/check-comment-hygiene.py", "--commits", "{submitted-range}"), "submitted-head"),
    Gate("submitted-dco", ("sh", "tools/check-dco.sh", "{submitted-base}", "{submitted-head}"), "submitted-head"),
    Gate("docs-hygiene", ("sh", "tools/check-docs-hygiene.sh")),
    Gate("benchmark-contact", ("python3", "-B", "tools/check-benchmark-contact.py")),
    Gate("benchmark-contact-selftest", ("python3", "-B", "-m", "unittest", "discover", "-s", "tools",
                                        "-p", "test_benchmark_contact.py")),
    Gate("architecture", ("sh", "tools/check-architecture.sh")),
    Gate("base-policy-and-size", ("sh", "tools/check-size-and-complexity.sh", "--base", "{base}")),
    Gate("shipped-complexity", ("cargo", "+1.97.1", "clippy", "--lib", "--bins", "--locked")),
    Gate("identified-clippy", ("sh", "tools/check-clippy-baseline.sh", "{base}")),
    Gate("formatter", ("cargo", "+1.97.1", "fmt", "--all", "--", "--check"), "rustfmt-config"),
    Gate("rustdoc", ("cargo", "+1.97.1", "doc", "--no-deps", "--lib", "--locked")),
    Gate("architecture-selftest", ("sh", "tools/check-architecture-selftest.sh")),
    Gate("docs-selftest", ("sh", "tools/check-docs-hygiene-selftest.sh")),
    Gate("links-selftest", ("python3", "-m", "unittest", "discover", "-s", "tools", "-p", "test_markdown_links.py")),
    Gate("dco-selftest", ("sh", "tools/check-dco-selftest.sh")),
    Gate("clippy-selftest", ("sh", "tools/check-clippy-baseline-selftest.sh")),
    Gate("size-selftest", ("sh", "tools/check-size-and-complexity-selftest.sh")),
    Gate("support-dates", ("sh", "tools/check-support-matrix-since.sh")),
    Gate("support-dates-selftest", ("sh", "tools/check-support-matrix-since-selftest.sh")),
    Gate("preflight-selftest", ("sh", "tools/check-preflight-selftest.sh")),
)


def arguments(args):
    values = {}
    i = 0
    while i < len(args):
        flag = args[i]
        if flag not in ("--base", "--submitted-head", "--submitted-base", "--list") or flag in values:
            raise Refusal(f"command declaration: unknown or duplicate option {display(flag)}")
        if flag == "--list":
            values[flag] = True
            i += 1
        else:
            if i + 1 == len(args) or not args[i + 1] or args[i + 1].startswith("--"):
                raise Refusal(f"command declaration: {flag} requires a value")
            values[flag] = args[i + 1]
            i += 2
    if values.get("--list"):
        if len(values) != 1:
            raise Refusal("command declaration: --list cannot be combined with execution options")
    elif "--base" not in values:
        raise Refusal("command declaration: --base <target-ref> is required")
    if "--submitted-head" in values and not re.fullmatch(r"[a-fA-F0-9]{40}|[a-fA-F0-9]{64}", values["--submitted-head"]):
        raise Refusal("submitted head: expected a full commit object id")
    if "--submitted-base" in values and (
        "--submitted-head" not in values
        or not re.fullmatch(r"[a-fA-F0-9]{40}|[a-fA-F0-9]{64}", values["--submitted-base"])
    ):
        raise Refusal("submitted base: expected a full commit object id and --submitted-head")
    return values


def load_tool(root, filename, name):
    spec = importlib.util.spec_from_file_location(name, root / filename)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


def child(runner, command, gate, root, env=None, compiler=False):
    status, out, err = runner.execute(command, gate, cwd=root, env=env or git_env())
    if out:
        print(out.decode("utf-8", errors="replace"), end="", flush=True)
    if err:
        print(err.decode("utf-8", errors="replace"), end="", file=sys.stderr, flush=True)
    if status != 0:
        message = f"{gate}: child exit {status}; repair: correct the named source/input failure and rerun this gate"
        if status == 1 or compiler and status == 101:
            raise Violation(message)
        raise Refusal(message)


def collect(runner, producer, snapshot, work, renames):
    command = [producer.cargo, "clippy", "--all-targets", "--locked", "--keep-going",
               "--message-format=json", "--", "--cap-lints", "warn"]
    normalized = []
    for side, tree in (("base", snapshot.base_tree), ("candidate", snapshot.candidate)):
        output = runner.run(command, f"{side} compiler collection", cwd=tree,
                            env=producer.environment(work / (side + "-target")))
        normalizer = Normalizer(tree, renames if side == "base" else None)
        normalized.append([normalizer.occurrence(r) for r in read_run(output, side)])
        snapshot.assert_stable()
    return compare(*normalized)


class Preflight:
    def __init__(self, root, work, values, runner=None):
        self.root, self.work, self.values = root, work, values
        self.runner = runner or Runner(work / "stop")
        self.snapshot = Snapshot(self.runner, root, work, values["--base"])
        s = self.snapshot
        check_classifier(s.base_tree, s.candidate)
        self.renames = rename_map(git(self.runner, root, "diff", "-M", "--name-status", "-z", s.merge_base, "--"))
        self.submitted, self.submitted_range, self.submitted_base = None, None, None
        if "--submitted-head" in values:
            target, submitted, floor = comparison(
                self.runner, root, values.get("--submitted-base", s.base), values["--submitted-head"]
            )
            self.submitted_base = target
            self.submitted = submitted
            self.submitted_range = floor + ".." + submitted
            count = git(self.runner, root, "rev-list", "--count", self.submitted_range).decode().strip()
            if not count.isdecimal() or int(count) == 0:
                raise Refusal("submitted commit range: no submitted commits")
        print(f"comparison: target={s.base} candidate={s.head} merge-base={s.merge_base} submitted={self.submitted or 'not applicable'}", flush=True)
        if "--submitted-base" in values:
            print(f"submitted comparison: target={self.submitted_base} range={self.submitted_range}", flush=True)
        print("scope: tracked working-tree inputs and staged additions; untracked and ignored source is outside the scan", flush=True)
        self.producer = Producer(self.runner, s.base_tree, s.candidate)

    def applicable(self, gate):
        if gate.when == "submitted-head":
            return self.submitted is not None
        if gate.when == "rustfmt-config":
            return any((self.snapshot.candidate / p).exists() for p in ("rustfmt.toml", ".rustfmt.toml"))
        return True

    def run_gate(self, gate):
        s, runner, root = self.snapshot, self.runner, self.root
        tree = s.candidate
        if gate.name == "source-comments":
            module = load_tool(tree, "tools/check-comment-hygiene.py", "strict_comments")
            if module.scan(tree, s.entries):
                raise Violation("source-comments: remove the named prohibited comment content")
        elif gate.name == "submitted-comments":
            module = load_tool(tree, "tools/check-comment-hygiene.py", "strict_comments")
            if module.scan_commits(root, self.submitted_range, runner):
                raise Violation("submitted-comments: repair the submitted commit messages")
        elif gate.name == "submitted-dco":
            child(runner, ["sh", "tools/check-dco.sh", self.submitted_base, self.submitted], gate.name, root)
        elif gate.name == "docs-hygiene":
            paths = [p for p in s.entries if p.endswith(".md") or p == "llms.txt"]
            for start in range(0, len(paths), 100):
                child(runner, ["sh", "tools/check-docs-hygiene.sh", "--scan-tracked", *paths[start:start + 100]], gate.name, tree)
            module = load_tool(tree, "tools/check-markdown-links.py", "markdown_links")
            module.inventory = lambda _root: dict(s.entries)
            status = module.main([], root=tree)
            if status == 2:
                raise Refusal("docs-hygiene: relative link inspection failed")
            if status:
                raise Violation("docs-hygiene: repair the named relative links")
        elif gate.name == "benchmark-contact":
            module = load_tool(tree, "tools/check-benchmark-contact.py", "benchmark_contact")
            paths = [Path(p) for p in s.entries if p.lower().endswith(".md") or p == "llms.txt"]
            if module.main(root=tree, inventory=paths):
                raise Violation("benchmark-contact: repair the named publication inputs")
        elif gate.name == "benchmark-contact-selftest":
            child(runner, list(gate.argv), gate.name, tree)
        elif gate.name == "architecture":
            module = load_tool(tree, "tools/check-architecture.py", "architecture")
            if module.architecture(tree, s.entries):
                raise Violation("architecture: repair the named canonical rows")
        elif gate.name == "base-policy-and-size":
            check_policy(s.base_tree, tree, self.producer.lint_vocabulary(), self.renames)
            sizes(tree)
        elif gate.name == "identified-clippy":
            if collect(runner, self.producer, s, self.work, self.renames):
                raise Violation("identified-clippy: fix the new source-owned diagnostics")
        elif gate.name in ("shipped-complexity", "formatter", "rustdoc"):
            argv = [self.producer.cargo, *gate.argv[2:]]
            env = self.producer.environment(self.work / (gate.name + "-target"))
            if gate.name == "rustdoc":
                env["RUSTDOCFLAGS"] = "-D warnings"
            child(runner, argv, gate.name, tree, env, compiler=True)
        else:
            child(runner, list(gate.argv), gate.name, root)

    def run(self):
        gate = None
        try:
            for gate in GATES:
                if not self.applicable(gate):
                    print(f"not applicable: {gate.name}: {gate.when}", flush=True)
                    continue
                print(f"running: {gate.name}", flush=True)
                self.run_gate(gate)
                self.snapshot.assert_stable()
                print(f"PASS {gate.name}", flush=True)
            print("preflight: applicable policy inventory complete", flush=True)
            return 0
        except Refusal as error:
            raise Refusal(f"{gate.name if gate else 'setup'}: {error}") from None


def main(args=None):
    try:
        args = sys.argv[1:] if args is None else args
        if not args:
            raise Refusal("launcher: missing private scratch directory")
        work = Path(args[0]).resolve()
        values = arguments(args[1:])
        if values.get("--list"):
            print(json.dumps({"version": 1, "gates": [dict(name=g.name, argv=list(g.argv), when=g.when) for g in GATES]}, indent=2))
            return 0
        return Preflight(Path(__file__).resolve().parent.parent, work, values).run()
    except Violation as error:
        print(f"preflight: policy-violation: {error}", file=sys.stderr)
        return 1
    except Exception as error:
        print(unreadable("policy", "inspection", error, "correct the named input or install the declared prerequisites, then retry"), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
