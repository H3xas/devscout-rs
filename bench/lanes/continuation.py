"""Verify a committed, single recovery authorization without replacing round authority."""

import json
import os
from pathlib import Path
import re
import subprocess

import gitutil
from lanes import policy, runtime, seal


_REVISED = tuple(f"bench/lanes/{name}.py" for name in (
    "__main__", "continuation", "driver", "headline", "record", "seal"))
_REVISION = re.compile(r"[0-9a-f]{40}")
_SHA256 = re.compile(r"[0-9a-f]{64}")
_LANE = r"G[0-9]+-(?:(?:index|none)-[0-9]+|void)"
_ATTEMPT = re.compile(rf"{_LANE}/attempt-[1-9][0-9]*")
_CAPTURES = ("stream.jsonl", "diff.patch", "diff-u0.patch")


def _git(repo, *args):
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True).stdout


def _digests(values, keys):
    return (isinstance(values, dict) and set(values) == set(keys)
            and all(isinstance(value, str) and _SHA256.fullmatch(value) for value in values.values()))


def _validate(data):
    if not isinstance(data, dict) or set(data) != {
            "round", "seal", "source_commit", "authority", "smoke", "records", "attempts", "capture"}:
        raise seal.SealError("invalid round continuation authorization")
    if (data["round"] != seal.ENFORCED_ROUND
            or any(not isinstance(data[name], str) or not _REVISION.fullmatch(data[name])
                   for name in ("seal", "source_commit"))
            or not _digests({name: data[name] for name in ("authority", "smoke")}, ("authority", "smoke"))):
        raise seal.SealError("invalid continuation identity")
    records, attempts, capture = data["records"], data["attempts"], data["capture"]
    if (not isinstance(records, dict) or not _digests(records, records)
            or not all(re.fullmatch(_LANE, lane) for lane in records)
            or not isinstance(attempts, dict) or not _digests(attempts, attempts)
            or not all(_ATTEMPT.fullmatch(attempt) for attempt in attempts)
            or not isinstance(capture, dict) or set(capture) != {"attempt", "digests"}
            or not isinstance(capture["attempt"], str) or capture["attempt"] not in attempts
            or capture["attempt"].split("/")[0] in records or not _digests(capture["digests"], _CAPTURES)):
        raise seal.SealError("invalid continuation evidence inventory")


def load():
    filename = os.environ.get("BENCH_CONTINUATION_FILE")
    revision = os.environ.get("BENCH_CONTINUATION_COMMIT")
    if filename is None and revision is None:
        return None
    try:
        path = Path(filename or "")
        if not path.is_absolute() or path.is_symlink() or not _REVISION.fullmatch(revision or ""):
            raise seal.SealError("continuation needs a committed authorization and exact revision")
        repo = gitutil.repo_root(path.parent)
        relative = path.relative_to(repo).as_posix()
        committed = gitutil.committed_clean(repo, relative)
        proof = _git(repo, "show", "-s", "--format=%B", revision)
        if committed["commit"] != revision or b"\nSigned-off-by: " not in proof:
            raise seal.SealError("continuation authorization commit or sign-off differs")
        data = json.loads(_git(repo, "show", f"{revision}:{relative}"))
        _validate(data)
        return dict(data, epoch=committed["epoch"], commit=revision)
    except (OSError, ValueError, UnicodeError, subprocess.CalledProcessError, gitutil.NotCommitted) as error:
        raise seal.SealError("cannot verify the committed continuation authorization") from error


def check_sources(repo, original, sources, amendment):
    if amendment is None:
        if original != sources:
            raise seal.SealError("sealed enforcement or arm roster differs from the implementation")
        return
    try:
        source = amendment["source_commit"]
        paths = sorted(set(seal.POLICY_SOURCES) | set(_REVISED))
        signed = _git(repo, "show", "-s", "--format=%B", source)
        revision_time = int(_git(repo, "show", "-s", "--format=%ct", source))
        if (b"\nSigned-off-by: " not in signed or revision_time > amendment["epoch"]
                or any(original[name] != sources[name] for name in sources if name not in _REVISED)
                or any(original[f"bench/lanes/{name}"] != sources[f"bench/lanes/{name}"]
                       for name in policy.FILES)):
            raise seal.SealError("continuation changed the sealed execution policy")
        _git(repo, "merge-base", "--is-ancestor", amendment["seal"], source)
        _git(repo, "merge-base", "--is-ancestor", source, "HEAD")
        if (_git(repo, "log", "-1", "--format=%H", f"{source}..HEAD", "--", *paths)
                or any((Path(repo) / name).read_bytes() != _git(repo, "show", f"{source}:{name}")
                       for name in paths)):
            raise seal.SealError("continuation source revision differs; the round must be replaced")
        _git(repo, "diff", "--quiet", source, "--", *paths)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise seal.SealError("continuation source revision differs; the round must be replaced") from error


def state(batch):
    return batch.seal.get("continuation") if batch.enforced and batch.seal else None


def capture(batch, amendment):
    relative = amendment["capture"]["attempt"]
    directory = batch.lanes_root / relative
    for name, digest in amendment["capture"]["digests"].items():
        if runtime.digest(directory / name) != digest:
            raise seal.SealError("continuation capture digest differs")
    return relative.split("/")[0], directory


def check_evidence(batch, rows):
    amendment = state(batch)
    if amendment is None:
        return
    if (runtime.digest(batch.round_root / "authority.json") != amendment["authority"]
            or runtime.digest(batch.lanes_root / "smoke.json") != amendment["smoke"]):
        raise seal.SealError("continuation authority or smoke differs")
    for lane, digest in amendment["records"].items():
        if lane not in rows or runtime.digest(batch.records_dir / f"{lane}.json") != digest:
            raise seal.SealError("a final record predating the continuation differs")
    for key, digest in amendment["attempts"].items():
        receipt = batch.lanes_root / key / "attempt.json"
        started = seal._epoch(runtime.read(receipt).get("started_at"))
        if (runtime.digest(receipt) != digest or started is None
                or not batch.seal["epoch"] < started <= amendment["epoch"]):
            raise seal.SealError("a retained attempt predating the continuation differs")
    for receipt in batch.lanes_root.glob("*/attempt-*/attempt.json"):
        key = receipt.parent.relative_to(batch.lanes_root).as_posix()
        if key not in amendment["attempts"]:
            check_start(batch, runtime.read(receipt).get("started_at"))
    for receipt in batch.judge_root.glob("*/attempt-*/attempt.json"):
        check_start(batch, runtime.read(receipt).get("started_at"))
    capture(batch, amendment)


def check_start(batch, stamp):
    amendment = state(batch)
    if amendment is not None and (seal._epoch(stamp) or 0) <= amendment["epoch"]:
        raise seal.SealError("an attempt does not follow the continuation commit")
