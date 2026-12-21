"""Shared release provenance and the bench-host provider boundary."""

import hashlib
import json
import os
import re
import subprocess
import tempfile
from contextlib import contextmanager
from pathlib import Path

import gitutil

BUILD_INPUTS = ("src", "Cargo.toml", "Cargo.lock", "build.rs")
RELEASE_VERSION = "0.11.0"
RELEASE_REF = "refs/heads/release/0.11.0"


class ReleaseError(ValueError):
    pass


def is_hex(value, size):
    return isinstance(value, str) and re.fullmatch(rf"[0-9a-f]{{{size}}}", value) is not None


def digest(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read(path):
    return json.loads(Path(path).read_bytes())


def identity(path, sha):
    candidate = Path(path)
    if not candidate.is_absolute() or candidate.resolve() != candidate or not os.access(candidate, os.X_OK):
        raise ReleaseError("expected an absolute, canonical executable")
    if not candidate.is_file() or digest(candidate) != sha:
        raise ReleaseError("executable digest differs from its registration")
    return candidate


def version(path):
    with tempfile.TemporaryDirectory() as isolated:
        result = subprocess.run([path, "--version"], check=True, capture_output=True, text=True,
                                timeout=15, env={"HOME": isolated, "TMPDIR": isolated,
                                                 "PATH": "/usr/bin:/bin"})
    return result.stdout.strip()


def validate_tree(tree):
    if (not isinstance(tree, dict) or tree.get("ref") != RELEASE_REF
            or not is_hex(tree.get("commit"), 40) or not is_hex(tree.get("binary_sha256"), 64)
            or not is_hex(tree.get("build_receipt_sha256"), 64)
            or not isinstance(tree.get("inputs"), dict)
            or set(tree["inputs"]) != set(BUILD_INPUTS)
            or not all(is_hex(value, 40) for value in tree["inputs"].values())):
        raise ReleaseError("incomplete release build registration")


def verify_build(repo, tree, receipt, binary=None):
    validate_tree(tree)
    try:
        commit = tree["commit"]
        ref = tree["ref"] + "^{commit}"
        if gitutil._git(repo, "rev-parse", "--verify", ref).strip() != commit:
            raise ReleaseError("the local release ref differs from the measured commit")
        for path, expected in tree["inputs"].items():
            if gitutil._git(repo, "rev-parse", "--verify", f"{commit}:{path}").strip() != expected:
                raise ReleaseError(f"release build input differs for {path}")
        receipt = Path(receipt)
        if digest(receipt) != tree["build_receipt_sha256"]:
            raise ReleaseError("release build receipt digest differs")
        saved = read(receipt)
        expected = {"schema": "agent-outcome-build/1", "commit": commit, "inputs": tree["inputs"],
                    "version": RELEASE_VERSION, "sha256": tree["binary_sha256"]}
        if not isinstance(saved, dict) or any(saved.get(key) != value for key, value in expected.items()):
            raise ReleaseError("release build receipt does not identify this build")
        executable = identity(saved["binary"], expected["sha256"])
        if not executable.is_relative_to(receipt.resolve().parent) or (binary is not None and Path(binary) != executable):
            raise ReleaseError("release binary path differs from the build receipt")
        if version(executable) != f"devscout {RELEASE_VERSION}":
            raise ReleaseError("release executable version differs")
        return executable
    except (OSError, KeyError, TypeError, json.JSONDecodeError, gitutil.NotCommitted,
            subprocess.SubprocessError) as error:
        raise ReleaseError("release build evidence is unreadable") from error


def committed_registration(repo, path, expected_sha=None):
    path = Path(path).absolute()
    if path.is_symlink() or not path.is_file():
        raise ReleaseError("registration evidence must be a regular file")
    info = gitutil.committed_clean(repo, path.resolve().relative_to(Path(repo).resolve()).as_posix())
    actual = digest(path)
    if expected_sha is not None and actual != expected_sha:
        raise ReleaseError("registration changed since it was loaded")
    return dict(info, sha256=actual)


def bind_capture(directory, binding):
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / "authority.json"
    try:
        write_complete(path, binding)
    except FileExistsError:
        if read(path) != binding:
            raise ReleaseError("capture already started under a different registration or build") from None


@contextmanager
def host_window(provider):
    lease = provider.acquire()
    try:
        yield provider, lease
    finally:
        provider.release(lease)


def host_fds(admission):
    if admission is None:
        raise ReleaseError("release capture requires a live benchmark host lease")
    provider, lease = admission
    provider.check(lease)
    return (lease.fd,)


def release_attempt(root, prefix):
    root.mkdir(parents=True, exist_ok=True)
    return Path(tempfile.mkdtemp(prefix=prefix, dir=root))


def write_complete(path, value):
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent, delete=False) as stream:
        json.dump(value, stream, indent=1)
        stream.write("\n")
        temp = Path(stream.name)
    try:
        os.link(temp, path)
    finally:
        temp.unlink()
