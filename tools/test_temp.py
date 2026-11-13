"""Temporary resources owned by developer tool tests."""

import contextvars
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest


def native_temp_dir(env):
    if os.name == "nt":
        import ctypes
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        buffer = ctypes.create_unicode_buffer(32768)
        size = kernel.GetTempPathW(len(buffer), buffer)
        if not size or size >= len(buffer):
            raise OSError("native temporary directory is unavailable")
        return buffer.value
    if "TMPDIR" in env:
        return env["TMPDIR"]
    if "CS_DARWIN_USER_TEMP_DIR" in os.confstr_names:
        return os.confstr("CS_DARWIN_USER_TEMP_DIR")
    return "/tmp"


def inputs(env=None):
    env = os.environ if env is None else env
    try:
        keep = env.get("DEVSCOUT_TEST_KEEP_FAILED", "0")
        if keep not in ("0", "1"):
            raise ValueError("invalid retention value")
        root = env["DEVSCOUT_TEST_TMP_ROOT"] if "DEVSCOUT_TEST_TMP_ROOT" in env else native_temp_dir(env)
        if not root or not os.path.isabs(root) or not os.path.isdir(root):
            raise ValueError("not an existing absolute temporary root")
        if not os.access(root, os.R_OK | os.W_OK | os.X_OK):
            raise ValueError("unusable temporary root")
        with os.scandir(root) as entries:
            next(entries, None)
        return Path(root), keep == "1"
    except (OSError, ValueError, TypeError) as error:
        raise ValueError(f"test-temp-input-invalid: {error}") from error


_current = contextvars.ContextVar("test_temp_scope", default=None)


class Scope:
    def __init__(self):
        self.root, self.keep = inputs()
        self.paths = []

    def finish(self, failed):
        errors = []
        for path in reversed(self.paths):
            if failed and self.keep:
                print(f"test-temp-retained: {str(path)!r}", file=sys.stderr)
            else:
                try:
                    shutil.rmtree(path)
                except FileNotFoundError:
                    pass
                except OSError as error:
                    errors.append(f"test-temp-cleanup-failed: {path!s}: {error}")
        self.paths.clear()
        if errors:
            raise OSError("\n".join(errors))


def run_main(body):
    scope = Scope()
    token = _current.set(scope)
    failed = True
    try:
        result = body()
        failed = result != 0
        return result
    finally:
        _current.reset(token)
        try:
            scope.finish(failed)
        except OSError as error:
            if failed:
                print(error, file=sys.stderr)
            else:
                raise


class TemporaryDirectory:
    def __init__(self, prefix="ds-", **kwargs):
        scope = _current.get()
        root, self.keep = inputs()
        self.name = tempfile.mkdtemp(prefix=prefix, dir=root, **kwargs)
        self.scope = scope
        if scope is not None:
            scope.paths.append(Path(self.name))

    def cleanup(self):
        if self.scope is None:
            shutil.rmtree(self.name)

    def __enter__(self):
        return self.name

    def __exit__(self, kind, value, traceback):
        if self.scope is None:
            if kind is not None and self.keep:
                print(f"test-temp-retained: {self.name!r}", file=sys.stderr)
            else:
                self.cleanup()


class TestCase(unittest.TestCase):
    def run(self, result=None):
        result = self.defaultTestResult() if result is None else result
        scope = Scope()

        class Forward:
            failed = False

            def __getattr__(self, name):
                return getattr(result, name)

            def addFailure(self, test, error):
                self.failed = True
                result.addFailure(test, error)

            def addError(self, test, error):
                self.failed = True
                result.addError(test, error)

            def addUnexpectedSuccess(self, test):
                self.failed = True
                result.addUnexpectedSuccess(test)

            def addSubTest(self, test, subtest, error):
                self.failed |= error is not None
                result.addSubTest(test, subtest, error)

        forward = Forward()
        token = _current.set(scope)
        try:
            super().run(forward)
        finally:
            _current.reset(token)
            try:
                scope.finish(forward.failed)
            except OSError:
                if forward.failed:
                    print(sys.exc_info()[1], file=sys.stderr)
                else:
                    result.addError(self, sys.exc_info())
        return result
