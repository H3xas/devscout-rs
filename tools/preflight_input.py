"""Checked repository inputs and isolated child-process ownership."""

import hashlib
import io
import os
from pathlib import Path
import re
import signal
import subprocess
import tarfile


class Refusal(Exception):
    """Inspection could not establish a complete policy input."""


class Violation(Exception):
    """Readable evidence violates the comparison policy."""


def display(value):
    return ascii(str(value))[1:-1]


def unreadable(gate, operation, reason, repair="correct the input and retry"):
    return f"preflight: unreadable-input: {gate}: {display(operation)}: {display(reason)}; repair: {repair}"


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
            # Reap the process group before any snapshot can be removed.
            try:
                os.killpg(self.child.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                self.child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(self.child.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                self.child.wait()
            # Cargo can exit before a compiler that is still handling termination.
            try:
                os.killpg(self.child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        raise SystemExit(128 + sig)

    def run(self, command, failure, cwd=None, env=None):
        status, stdout, stderr = self.execute(command, failure, cwd, env)
        if status != 0:
            raise Refusal(f"{failure}: exit {status}: {stderr.decode(errors='replace').strip()}")
        return stdout

    def execute(self, command, failure, cwd=None, env=None):
        try:
            self.starting = True
            try:
                self.child = subprocess.Popen(command, cwd=cwd, env=env, stdout=subprocess.PIPE,
                                              stderr=subprocess.PIPE, start_new_session=True)
            finally:
                self.starting = False
                if self.pending_signal is not None:
                    self.interrupt(self.pending_signal, None)
            stdout, stderr = self.child.communicate()
            status = self.child.returncode
            self.child = None
        except OSError as error:
            raise Refusal(f"{failure}: {error}") from None
        return status, stdout, stderr


def git_env():
    return {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}


def git(runner, root, *args):
    return runner.run(["git", *args], "git " + " ".join(args), cwd=root, env=git_env())


def nul_fields(data, operation):
    if data == b"":
        return []
    if not data.endswith(b"\0"):
        raise Refusal(f"{operation}: incomplete NUL framing")
    return data[:-1].split(b"\0")


def resolve(runner, root, ref):
    result = git(runner, root, "rev-parse", "--verify", "--end-of-options", ref + "^{commit}")
    value = result.decode("ascii").strip()
    if not re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", value):
        raise Refusal(f"ref {display(ref)}: invalid resolved commit")
    return value


def comparison(runner, root, base_ref, candidate="HEAD"):
    base, head = resolve(runner, root, base_ref), resolve(runner, root, candidate)
    bases = git(runner, root, "merge-base", "--all", base, head).decode("ascii").splitlines()
    if len(bases) != 1 or not re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", bases[0]):
        raise Refusal("comparison base: expected one shared merge base")
    return base, head, bases[0]


def safe_path(value):
    path = Path(value)
    if not value or path.is_absolute() or any(p in (".", "..", ".git") for p in path.parts):
        raise Refusal(f"unsupported tracked path {display(value)}")
    return path


def tracked(runner, root):
    data = git(runner, root, "ls-files", "--stage", "-z")
    entries = {}
    for record in nul_fields(data, "tracked enumeration"):
        try:
            header, name = record.split(b"\t", 1)
            mode, oid, stage = header.split(b" ")
            path = os.fsdecode(name)
            safe_path(path)
            if stage != b"0" or path in entries or mode not in (b"100644", b"100755", b"120000"):
                raise ValueError("unmerged, duplicate or unsupported index entry")
            if not re.fullmatch(rb"[0-9a-f]{40}|[0-9a-f]{64}", oid):
                raise ValueError("invalid index object")
            entries[path] = mode.decode()
        except ValueError as error:
            raise Refusal(f"tracked enumeration: {error}") from None
    return data, entries


def contents(root, entries):
    result = {}
    for name, mode in entries.items():
        path = root / name
        try:
            if mode == "120000":
                target = path.resolve(strict=True)
                if not target.is_relative_to(root.resolve()) or not target.is_file():
                    raise Refusal(f"tracked symlink {display(name)} escapes the source tree")
                result[name] = (mode, os.fsencode(os.readlink(path)))
            else:
                if path.is_symlink() or not path.is_file():
                    raise Refusal(f"tracked input {display(name)} is missing or has changed type")
                result[name] = (mode, path.read_bytes())
        except OSError as error:
            raise Refusal(f"read {display(name)}: {error}") from None
    return result


def fingerprint(index, files):
    digest = hashlib.sha256(index)
    for path, (mode, data) in sorted(files.items()):
        digest.update(os.fsencode(path) + b"\0" + mode.encode() + b"\0")
        digest.update(hashlib.sha256(data).digest())
    return digest.hexdigest()


def materialize(root, files):
    root.mkdir()
    for name, (mode, data) in files.items():
        path = root / safe_path(name)
        path.parent.mkdir(parents=True, exist_ok=True)
        if mode == "120000":
            path.symlink_to(os.fsdecode(data))
        else:
            path.write_bytes(data)
            path.chmod(0o755 if mode == "100755" else 0o644)
    for name, (mode, _) in files.items():
        if mode == "120000" and not (root / name).resolve().is_relative_to(root.resolve()):
            raise Refusal(f"snapshot symlink {display(name)} escapes the snapshot")


class Snapshot:
    def __init__(self, runner, root, work, base_ref):
        self.runner, self.root = runner, root.resolve()
        self.base, self.head, self.merge_base = comparison(runner, root, base_ref)
        self.index, self.entries = tracked(runner, root)
        self.files = contents(root, self.entries)
        self.digest = fingerprint(self.index, self.files)
        self.candidate = work / "candidate"
        materialize(self.candidate, self.files)
        self.base_tree = work / "base"
        base_files = {}
        archive = git(runner, root, "archive", "--format=tar", self.merge_base)
        try:
            with tarfile.open(fileobj=io.BytesIO(archive)) as members:
                for member in members:
                    safe_path(member.name)
                    if member.isdir():
                        continue
                    if member.issym():
                        base_files[member.name] = ("120000", os.fsencode(member.linkname))
                    elif member.isfile():
                        base_files[member.name] = ("100755" if member.mode & 0o111 else "100644",
                                                   members.extractfile(member).read())
                    else:
                        raise Refusal(f"unsupported archive entry {display(member.name)}")
        except (tarfile.TarError, OSError) as error:
            raise Refusal(f"base archive: {error}") from None
        materialize(self.base_tree, base_files)
        self.assert_stable()

    def assert_stable(self):
        index, entries = tracked(self.runner, self.root)
        if (fingerprint(index, contents(self.root, entries)) != self.digest
                or resolve(self.runner, self.root, "HEAD") != self.head):
            raise Refusal("source inputs changed during inspection; keep inputs stable and retry")


def rename_map(data):
    fields = nul_fields(data, "rename enumeration")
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
                    if old_path in renames or new_path in renames.values():
                        raise ValueError("nonunique rename")
                    renames[old_path] = new_path
            elif status not in ("A", "D", "M", "T"):
                raise ValueError("unsupported change status")
    except (IndexError, UnicodeError, ValueError) as error:
        raise Refusal(f"rename enumeration: {error}") from None
    return renames
