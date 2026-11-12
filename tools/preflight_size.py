"""Standalone base exception policy and advisory size entry point."""

from pathlib import Path
import sys
import tempfile

from preflight_input import Refusal, Violation, Runner, Snapshot, git, rename_map, unreadable
from preflight_policy import check_policy, sizes
from preflight_producer import Producer


def main():
    try:
        if len(sys.argv) != 3 or sys.argv[1] != "--base" or not sys.argv[2]:
            raise Refusal("expected --base <target-ref>")
        root = Path(__file__).resolve().parent.parent
        runner = Runner()
        with tempfile.TemporaryDirectory(prefix="preflight-size-") as temp:
            work = Path(temp)
            snapshot = Snapshot(runner, root, work, sys.argv[2])
            producer = Producer(runner, snapshot.base_tree, snapshot.candidate)
            renames = rename_map(git(runner, root, "diff", "-M", "--name-status", "-z", snapshot.merge_base, "--"))
            check_policy(snapshot.base_tree, snapshot.candidate, producer.lint_vocabulary(), renames)
            sizes(snapshot.candidate)
            snapshot.assert_stable()
            print("check-size-and-complexity: base exception policy complete; file length is advisory")
        return 0
    except Violation as error:
        print(f"preflight: policy-violation: size-and-complexity: {error}")
        return 1
    except Exception as error:
        print(unreadable("size-and-complexity", "base policy", error))
        return 2


if __name__ == "__main__":
    sys.exit(main())
