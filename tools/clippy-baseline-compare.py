#!/usr/bin/env python3
"""Compare pinned compiler diagnostics by ordinary source identity."""

from pathlib import Path
import sys

from preflight import collect
from preflight_input import Refusal, Violation, Runner, Snapshot, git, rename_map, unreadable
from preflight_diagnostics import read_run
from preflight_policy import check_policy
from preflight_producer import Producer


def check(base_ref, work):
    root = Path(__file__).resolve().parent.parent
    work = Path(work).resolve()
    runner = Runner(work / "stop")
    snapshot = Snapshot(runner, root, work, base_ref)
    renames = rename_map(git(runner, root, "diff", "-M", "--name-status", "-z", snapshot.merge_base, "--"))
    producer = Producer(runner, snapshot.base_tree, snapshot.candidate)
    check_policy(snapshot.base_tree, snapshot.candidate, producer.lint_vocabulary(), renames)
    result = collect(runner, producer, snapshot, work, renames)
    snapshot.assert_stable()
    return result


def main():
    try:
        if len(sys.argv) != 3:
            raise Refusal("expected a target base and private scratch directory")
        return check(sys.argv[1], sys.argv[2])
    except Violation as error:
        print(f"preflight: policy-violation: identified-clippy: {error}")
        return 1
    except Exception as error:
        print(unreadable("identified-clippy", "comparison", error,
                         "correct the named input or install the qualified producer and retry"))
        return 2


if __name__ == "__main__":
    sys.exit(main())
