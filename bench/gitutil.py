"""Git facts the harnesses gate on.

A registration or seal only proves "predicted before measured" when the file is committed
and unchanged at the moment a measurement starts. `committed_clean` answers exactly that and
nothing looser: an untracked, staged or modified path is refused.
"""

import subprocess
from pathlib import Path


class NotCommitted(RuntimeError):
    pass


def _git(repo, *args):
    p = subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True)
    if p.returncode != 0:
        raise NotCommitted(f"git {' '.join(args)}: {p.stderr.strip()}")
    return p.stdout


def repo_root(start):
    return Path(_git(start, "rev-parse", "--show-toplevel").strip())


def committed_clean(repo, rel):
    """-> {"commit": sha, "epoch": committer time} of the last commit touching `rel`.

    `rel` is a literal path relative to `repo` (a file or a directory)."""
    spec = f":(literal){rel}"
    if not (Path(repo) / rel).exists():
        raise NotCommitted(f"{rel}: does not exist")
    status = _git(repo, "status", "--porcelain", "--untracked-files=all", "--", spec)
    if status.strip():
        raise NotCommitted(f"{rel}: not committed or modified:\n{status.rstrip()}")
    if not _git(repo, "ls-files", "--", spec).strip():
        raise NotCommitted(f"{rel}: not tracked")
    out = _git(repo, "log", "-1", "--format=%H %ct", "--", spec).split()
    if len(out) != 2:
        raise NotCommitted(f"{rel}: no commit names it")
    return {"commit": out[0], "epoch": int(out[1])}


def head(repo):
    return _git(repo, "rev-parse", "HEAD").strip()
