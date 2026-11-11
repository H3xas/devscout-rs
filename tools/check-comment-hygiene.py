#!/usr/bin/env python3
"""Strict local I/O adapter for the unchanged shared comment classifier."""

import importlib.util
from pathlib import Path
import re
import sys

from preflight_input import Refusal, Runner, display, git, tracked, unreadable


def classifier(root):
    path = root / ".claude/hooks/comment-hygiene.py"
    spec = importlib.util.spec_from_file_location("comment_hygiene", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    if module.compute_self_hash(path) != module.HYGIENE_SHA256:
        raise Refusal("comment classifier: selfcheck mismatch; restore the vendored classifier")
    return module


def scan(root, paths):
    module = classifier(root)
    allowlist = set(module.STANDARDS_ALLOWLIST)
    prefix = root / ".claude/hooks/comment-hygiene.allow"
    if prefix.exists():
        allowlist |= {line.split("#", 1)[0].strip().upper() for line in prefix.read_text(encoding="utf-8").splitlines()}
    failures = []
    for path in paths:
        full = root / path
        if module.should_ignore_for_scan(full, root / ".claude/hooks/comment-hygiene.py"):
            continue
        ext = module.file_extension(path)
        if ext not in module.SCANNABLE_EXTENSIONS:
            continue
        try:
            text = full.read_text(encoding="utf-8")
        except (OSError, UnicodeError) as error:
            raise Refusal(f"comment scan {display(path)}: {error}") from None
        for number, line in enumerate(text.splitlines(), 1):
            if module.is_comment_line(line, ext):
                hit = module.classify_comment_line(line, module.is_under_fixtures(path), allowlist)
                if hit:
                    failures.append(f"comment-hygiene: {display(path)}:{number}: {hit}; "
                                    "repair: put narrative context in documentation and keep comments about invariants")
    for failure in failures:
        print(failure)
    if not failures:
        print("comment-hygiene: tracked source scan complete")
    return 1 if failures else 0


def scan_commits(root, commit_range, runner=None):
    if not re.fullmatch(r"[a-f0-9]{40}(?:[a-f0-9]{24})?\.\.[a-f0-9]{40}(?:[a-f0-9]{24})?", commit_range):
        raise Refusal("commit scan: expected a resolved commit range")
    module = classifier(root)
    allowlist = set(module.STANDARDS_ALLOWLIST)
    prefix = root / ".claude/hooks/comment-hygiene.allow"
    if prefix.exists():
        allowlist |= {s.split("#", 1)[0].strip().upper() for s in prefix.read_text(encoding="utf-8").splitlines()}
    bodies = git(runner or Runner(), root, "log", "--format=%B%x00", commit_range, "--").decode("utf-8")
    failures = []
    for line in bodies.splitlines():
        hit = module.classify_commit_line(line, allowlist)
        if hit:
            failures.append(f"submitted-comments: {hit}: {display(line)}; repair: rewrite the submitted commit message")
    for failure in failures:
        print(failure)
    return 1 if failures else 0


def main():
    try:
        root = Path(__file__).resolve().parent.parent
        if len(sys.argv) == 3 and sys.argv[1] == "--commits":
            return scan_commits(root, sys.argv[2])
        if len(sys.argv) != 1:
            raise Refusal("expected no arguments, or --commits <resolved-range>")
        _, paths = tracked(Runner(), root)
        return scan(root, paths)
    except (Refusal, OSError, UnicodeError) as error:
        print(unreadable("comment-hygiene", "tracked scan", error), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
