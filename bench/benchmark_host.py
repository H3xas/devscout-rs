"""Exclusive access to the benchmark host under the shared operator account."""

import fcntl
import os
import stat
from dataclasses import dataclass
from pathlib import Path
from uuid import uuid4


class HostAdmissionError(RuntimeError):
    pass


@dataclass
class HostAdmission:
    fd: int
    path: Path
    pid: int
    generation: str


def _owner_only(info):
    return info.st_uid == os.geteuid() and not info.st_mode & 0o077


def acquire(*, path=None):
    path = Path(path) if path is not None else Path.home() / ".devscout-benchmark" / "host.lock"
    path = path.absolute()
    fd = None
    try:
        path.parent.mkdir(mode=0o700, exist_ok=True)
        directory = path.parent.lstat()
        if not stat.S_ISDIR(directory.st_mode) or not _owner_only(directory):
            raise HostAdmissionError("benchmark host lock directory must be owner-only")
        fd = os.open(path, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        lease = HostAdmission(fd, path, os.getpid(), uuid4().hex)
        check(lease)
        fd = None
        return lease
    except BlockingIOError:
        raise HostAdmissionError("another process holds benchmark host admission") from None
    except OSError:
        raise HostAdmissionError("benchmark host admission is unavailable") from None
    finally:
        if fd is not None:
            os.close(fd)


def check(lease):
    if not isinstance(lease, HostAdmission) or lease.pid != os.getpid() or lease.fd < 0:
        raise HostAdmissionError("benchmark host admission is required")
    try:
        current = lease.path.lstat()
        opened = os.fstat(lease.fd)
        if (not stat.S_ISREG(current.st_mode) or not _owner_only(current)
                or current.st_nlink != 1 or not os.path.samestat(opened, current)):
            raise HostAdmissionError("benchmark host lock identity changed")
    except OSError:
        raise HostAdmissionError("benchmark host admission is unavailable") from None


def release(lease):
    if lease.pid == os.getpid() and lease.fd >= 0:
        fd, lease.fd = lease.fd, -1
        # Closing preserves the lease while a measured child still holds the open description.
        os.close(fd)
