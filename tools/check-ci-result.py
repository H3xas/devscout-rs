#!/usr/bin/env python3
"""Pass only when CI passed for one exact commit.

Usage: check-ci-result.py <commit> < runs.json

Standard input is GitHub's answer for the runs of the CI workflow. The newest
`push` run of the commit decides. A `pull_request` run tests a merge result and
not the commit, so it never counts. Every other result is refused at once.

RELEASE_CI_WAIVER holds `<full commit id> <reason>`. It accepts a missing or
unsuccessful result for that commit only.
"""

import json
import os
import re
import sys


WORKFLOW = ".github/workflows/ci.yml"
COMMIT = re.compile(r"[0-9a-f]{40}")
WAIVER = re.compile(r"([0-9a-f]{40})[ \t]+(\S.*)")


class Refused(Exception):
    """The release must not start."""


def field(record, name, *kinds):
    """One field, whose exact type has to be one of `kinds`."""
    value = record[name]
    if type(value) not in kinds:
        raise TypeError(f"{name} is of type {type(value).__name__}")
    return value


def read_runs(text):
    try:
        answer = json.loads(text)
        runs = field(answer, "workflow_runs", list)
        total = field(answer, "total_count", int)
        rows = [
            {
                "commit": field(run, "head_sha", str),
                "event": field(run, "event", str),
                "workflow": field(run, "path", str).split("@", 1)[0],
                "number": field(run, "run_number", int),
                "status": field(run, "status", str),
                "conclusion": field(run, "conclusion", str, type(None)),
                "url": field(run, "html_url", str),
            }
            for run in runs
        ]
        numbers = [row["number"] for row in rows]
        if min(numbers, default=1) < 1 or len(set(numbers)) != len(numbers):
            raise ValueError("the run numbers are not positive and unique")
    except (ValueError, KeyError, TypeError, AttributeError) as error:
        raise Refused(f"the list of CI runs is unreadable: {error!r}") from error
    if total != len(rows):
        raise Refused(f"the list of CI runs is incomplete: {len(rows)} of {total}")
    return rows


def ci_result(rows, commit):
    """Whether CI passed, and the result in words."""
    own = [
        row
        for row in rows
        if (row["commit"], row["event"], row["workflow"]) == (commit, "push", WORKFLOW)
    ]
    if not own:
        return False, "no push run"
    newest = max(own, key=lambda row: row["number"])
    state = newest["status"]
    if state == "completed":
        state = f"completed with {newest['conclusion']}"
    passed = (newest["status"], newest["conclusion"]) == ("completed", "success")
    return passed, f"{state}, {newest['url']}"


def waiver_reason(value, commit):
    """The reason of a waiver for this commit, or None without a waiver."""
    value = value.strip()
    if not value:
        return None
    match = WAIVER.fullmatch(value)
    if not match or not value.isprintable():
        raise Refused("RELEASE_CI_WAIVER must be a full commit id, a space and a reason")
    if match[1] != commit:
        raise Refused(f"RELEASE_CI_WAIVER names another commit: {match[1]}")
    return match[2]


def check(commit, text, waiver):
    if not COMMIT.fullmatch(commit):
        raise Refused(f"not a full commit id: {commit!r}")
    passed, result = ci_result(read_runs(text), commit)
    if passed:
        return f"CI passed for {commit}: {result}"
    try:
        reason = waiver_reason(waiver, commit)
    except Refused as error:
        raise Refused(f"CI did not pass for {commit}: {result}. {error}") from error
    if reason is None:
        raise Refused(f"CI did not pass for {commit}: {result}")
    return f"CI did not pass for {commit}: {result}. Waived: {reason}"


def report(message):
    print(message)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write(message + "\n")


def main(arguments):
    if len(arguments) != 1:
        print("usage: check-ci-result.py <commit> < runs.json", file=sys.stderr)
        return 2
    try:
        text = sys.stdin.buffer.read().decode("utf-8")
        report(check(arguments[0], text, os.environ.get("RELEASE_CI_WAIVER", "")))
    except (Refused, UnicodeDecodeError) as error:
        print(f"release refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
