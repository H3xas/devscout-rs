#!/usr/bin/env python3
"""Compare complete Cargo diagnostic streams by lint code and primary file."""

from collections import Counter, defaultdict
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys


class Refusal(Exception):
    pass


class Runner:
    def __init__(self, stop_record=None):
        self.child = None
        self.starting = False
        self.pending_signal = None
        for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
            signal.signal(sig, self.interrupt)
        if stop_record is not None and stop_record.exists():
            self.interrupt(signal.SIGTERM, None)

    def interrupt(self, sig, _frame):
        if self.starting:
            self.pending_signal = sig
            return
        for item in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
            signal.signal(item, signal.SIG_IGN)
        if self.child is not None:
            # Cargo's compilers must stop before the archive folder is removed.
            try:
                os.killpg(self.child.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                self.child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(self.child.pid, signal.SIGKILL)
                self.child.wait()
        raise SystemExit(128 + sig)

    def run(self, command, failure, cwd=None, env=None):
        try:
            # A signal can arrive after spawn but before Popen returns its child.
            self.starting = True
            try:
                self.child = subprocess.Popen(command, cwd=cwd, env=env, stdout=subprocess.PIPE,
                                              stderr=subprocess.PIPE, start_new_session=True)
            finally:
                self.starting = False
                if self.pending_signal is not None:
                    self.interrupt(self.pending_signal, None)
            stdout, _stderr = self.child.communicate()
            status = self.child.returncode
            self.child = None
        except OSError:
            raise Refusal(failure) from None
        if status != 0:
            raise Refusal(failure)
        return stdout


def display(value):
    return value.encode("unicode_escape").decode("ascii") if any(ord(c) < 32 for c in value) else value


def read_run(data, side):
    def refuse(reason):
        raise Refusal(f"unreadable run at {side}: {reason}")

    diagnostics = defaultdict(list)
    finished = False
    try:
        lines = data.decode("utf-8").split("\n")
        if lines[-1] == "":
            lines.pop()
        for line in lines:
            record = json.loads(line, parse_constant=lambda value: refuse("invalid JSON"))
            if not isinstance(record, dict) or finished:
                refuse("unexpected record")
            reason = record.get("reason")
            if reason in ("compiler-artifact", "build-script-executed"):
                continue
            if reason == "build-finished":
                if record.get("success") is not True:
                    refuse("build did not succeed")
                finished = True
                continue
            if reason != "compiler-message":
                refuse("unknown record reason")
            message = record["message"]
            code = message["code"]["code"]
            span = next(span for span in message["spans"] if span.get("is_primary") is True)
            path = span["file_name"]
            line_number, column = span["line_start"], span["column_start"]
            text = message["message"]
            if (message["level"] != "warning" or not isinstance(code, str)
                    or not isinstance(path, str) or not isinstance(text, str)
                    or type(line_number) is not int or line_number < 1
                    or type(column) is not int or column < 1):
                refuse("invalid diagnostic")
            diagnostics[(code, path)].append((line_number, column, text))
    except (ValueError, UnicodeError, KeyError, TypeError, AttributeError, StopIteration):
        refuse("invalid record")
    if not finished:
        refuse("missing build-finished")
    return diagnostics


def rename_map(data):
    fields = data.split(b"\0")
    if fields.pop() != b"":
        raise Refusal("cannot read renamed paths")
    renames = {}
    index = 0
    try:
        while index < len(fields):
            status = fields[index].decode("ascii")
            old_path = os.fsdecode(fields[index + 1])
            index += 2
            if re.fullmatch(r"[RC][0-9]+", status):
                new_path = os.fsdecode(fields[index])
                index += 1
                if status.startswith("R"):
                    renames[old_path] = new_path
            elif status not in ("A", "D", "M", "T", "U", "X", "B"):
                raise ValueError
    except (IndexError, UnicodeError, ValueError):
        raise Refusal("cannot read renamed paths") from None
    return renames


def compare(base, head, renames):
    base_counts = Counter()
    for (code, path), locations in base.items():
        base_counts[(code, renames.get(path, path))] += len(locations)
    regressions = []
    for key, locations in sorted(head.items()):
        if len(locations) > base_counts[key]:
            regressions.append((key, locations))
    for (code, path), locations in regressions:
        print(f"{code} {display(path)}: base={base_counts[(code, path)]} head={len(locations)}")
        for line_number, column, message in sorted(locations):
            print(f"  {display(path)}:{line_number}:{column}: {display(message)}")
    base_total = sum(map(len, base.values()))
    head_total = sum(map(len, head.values()))
    print(f"check-clippy-baseline: base={base_total} head={head_total} "
          f"increased pairs={len(regressions)}")
    return 1 if regressions else 0


def check(base_ref, work):
    runner = Runner(Path(work) / "stop")
    label = display(base_ref)
    base = runner.run(["git", "rev-parse", "--verify", "--end-of-options", base_ref + "^{commit}"],
                      f"base {label} names no commit").decode().strip()
    merge_base = runner.run(["git", "merge-base", base, "HEAD"],
                            f"base {label} has no merge base with HEAD").decode().strip()
    renames = rename_map(runner.run(["git", "diff", "-M", "--name-status", "-z", merge_base, "--"],
                                   "cannot read renamed paths"))
    work = Path(work).resolve()
    archive = work / "base.tar"
    runner.run(["git", "archive", "--output", str(archive), merge_base], "cannot archive merge base")
    base_tree = work / "base"
    base_tree.mkdir()
    runner.run(["tar", "-xf", str(archive), "-C", str(base_tree)], "cannot extract merge base")
    command = ["cargo", "clippy", "--all-targets", "--locked", "--keep-going",
               "--message-format=json", "--", "--cap-lints", "warn"]
    base_env = dict(os.environ, CARGO_TARGET_DIR=str(work / "target"))
    base_run = read_run(runner.run(command, "unreadable run at base: cargo did not succeed",
                                   cwd=base_tree, env=base_env), "base")
    head_run = read_run(runner.run(command, "unreadable run at head: cargo did not succeed"), "head")
    return compare(base_run, head_run, renames)


def main():
    try:
        return check(sys.argv[1], sys.argv[2])
    except Refusal as error:
        print(f"check-clippy-baseline: {error}")
        return 2
    except OSError:
        print("check-clippy-baseline: cannot prepare comparison")
        return 2


if __name__ == "__main__":
    sys.exit(main())
