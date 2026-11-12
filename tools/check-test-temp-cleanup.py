#!/usr/bin/env python3
"""Run a command with isolated test ownership and inspect it before cleanup."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from test_temp import inputs


def run(command):
    parent, _ = inputs()
    root = Path(tempfile.mkdtemp(prefix="dc-", dir=parent))
    owned, external = root / "owned", root / "external"
    try:
        owned.mkdir()
        external.mkdir()
        env = dict(os.environ, DEVSCOUT_TEST_TMP_ROOT=str(owned), DEVSCOUT_TEST_KEEP_FAILED="0")
        env.update({key: str(external) for key in ("TMPDIR", "TMP", "TEMP")})
        print("test-temp-run: " + json.dumps(str(root)), flush=True)
        print("test-temp-command: " + json.dumps(command), flush=True)
        try:
            status = subprocess.run(command, env=env).returncode
        except OSError as error:
            print(f"test-temp-command-failed: {error}", file=sys.stderr)
            status = 1
        try:
            if not owned.is_dir() or owned.is_symlink():
                raise OSError("owned subtree is absent or replaced")
            entries = list(owned.iterdir())
            for path in entries:
                print("test-temp-leftover: " + json.dumps(str(path)), file=sys.stderr)
            if entries and status == 0:
                status = 1
        except OSError as error:
            print(f"test-temp-inspection-failed: {error}", file=sys.stderr)
            status = status or 1
        if status:
            print("test-temp-run-retained: " + json.dumps(str(root)), file=sys.stderr)
            return status if status > 0 else 128 - status
        shutil.rmtree(root)
        print("test-temp-clean: owned subtree empty", flush=True)
        return 0
    except OSError as error:
        print(f"test-temp-operation-failed: {root!s}: {error}", file=sys.stderr)
        return 1


def main(argv):
    try:
        if argv == ["--selftest"]:
            inputs()
            from test_test_temp_cleanup import selftest
            return selftest()
        if len(argv) < 2 or argv[0] != "--" or not argv[1] or any("\0" in a for a in argv):
            raise ValueError("test-temp-input-invalid: expected --selftest or -- command [args...]")
        inputs()
    except ValueError as error:
        print(str(error), file=sys.stderr)
        return 2
    return run(argv[1:])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
