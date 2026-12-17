"""Seal of the agent-outcome set: tickets, truth, admission verdicts, prompts, preregistration.

The manifest lists the sha256 of every file under the sealed directory. A lane may start only
when the manifest matches the files byte for byte and the directory is committed and clean, so
the commit time is the proof that every sealed file existed before any lane.
"""

import datetime as dt
import hashlib
import json
import re
from pathlib import Path

import gitutil

SCHEMA = "agent-outcome-manifest/1"
MANIFEST = "manifest.json"
ORIGINAL_ROUND = "2026-09-28-0.8.0"
ENFORCED_ROUND = "2026-12-17-0.8.0"
SHARED_DIR = "bench/truth/agent-outcome"

POLICY_SOURCES = tuple(f"bench/lanes/{name}.py" for name in (
    "__init__", "__main__", "driver", "integrity", "policy", "runtime", "seal", "shell"))


class SealError(RuntimeError):
    pass


def round_path(round_id):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]*", round_id):
        raise SealError("invalid round id")
    if round_id == ORIGINAL_ROUND:
        return SHARED_DIR
    return f"bench/truth/agent-outcome-rounds/{round_id}"


def round_root(bench_root, round_id):
    round_path(round_id)
    if round_id == ORIGINAL_ROUND:
        return Path(bench_root)
    return Path(bench_root) / "rounds" / round_id


def _files(seal_dir):
    root = Path(seal_dir)
    out = {}
    for p in sorted(root.rglob("*")):
        rel = p.relative_to(root).as_posix()
        if p.is_symlink():
            raise SealError(f"{rel}: symbolic links are not sealed")
        if p.is_file() and rel != MANIFEST:
            out[rel] = hashlib.sha256(p.read_bytes()).hexdigest()
    return out


def build(seal_dir, sealed_date, corpus=None, *, shared_dir=None):
    manifest = {
        "schema": SCHEMA,
        "sealed": sealed_date,
        "protocol": "docs/benchmarks/agentic.md",
        "corpus": corpus or {"id": "csharp", "repo": "MassTransit/MassTransit"},
        "hash": "sha256 hex digest of each file's bytes, as printed by `shasum -a 256`",
        "files": _files(seal_dir),
    }
    if shared_dir is not None:
        if problems := check(shared_dir):
            raise SealError("shared seal check failed:\n" + "\n".join(problems))
        manifest["shared_manifest_sha256"] = hashlib.sha256((Path(shared_dir) / MANIFEST).read_bytes()).hexdigest()
    return manifest


def dumps(manifest):
    return json.dumps(manifest, indent=2, sort_keys=True, ensure_ascii=False) + "\n"


def write_manifest(seal_dir, manifest):
    (Path(seal_dir) / MANIFEST).write_text(dumps(manifest), encoding="utf-8")


def check(seal_dir, *, shared_dir=None):
    """-> one problem line per missing, extra or changed file; empty when the seal holds."""
    path = Path(seal_dir) / MANIFEST
    try:
        manifest = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as e:
        return [f"manifest unreadable: {e}"]
    if manifest.get("schema") != SCHEMA or not isinstance(manifest.get("files"), dict):
        return [f"manifest schema is not {SCHEMA}"]
    try:
        actual = _files(seal_dir)
    except SealError as e:
        return [str(e)]
    sealed = manifest["files"]
    problems = [f"missing: {f}" for f in sorted(set(sealed) - set(actual))]
    problems += [f"extra: {f}" for f in sorted(set(actual) - set(sealed))]
    problems += [f"changed: {f}" for f in sorted(set(sealed) & set(actual)) if sealed[f] != actual[f]]
    if shared_dir is not None:
        shared_problems = check(shared_dir)
        if shared_problems:
            problems.extend(f"shared: {problem}" for problem in shared_problems)
        elif hashlib.sha256((Path(shared_dir) / MANIFEST).read_bytes()).hexdigest() != manifest.get("shared_manifest_sha256"):
            problems.append("shared manifest digest differs")
    return problems


def require_sealed(repo, seal_dir_rel, *, shared_dir_rel=None):
    shared = Path(repo) / shared_dir_rel if shared_dir_rel else None
    problems = check(Path(repo) / seal_dir_rel, shared_dir=shared)
    if problems:
        raise SealError("seal check failed:\n" + "\n".join(problems))
    try:
        if shared_dir_rel:
            gitutil.committed_clean(repo, shared_dir_rel)
        return gitutil.committed_clean(repo, seal_dir_rel)
    except gitutil.NotCommitted as e:
        raise SealError(str(e)) from None



def enforcement(repo, *, committed=False):
    from lanes import continuation, policy

    root = Path(repo)
    path = root / round_path(ENFORCED_ROUND) / "preregistration.json"
    try:
        prereg = json.loads(path.read_text(encoding="utf-8"))
        sources = {name: hashlib.sha256((root / name).read_bytes()).hexdigest() for name in POLICY_SOURCES}
    except (OSError, ValueError) as error:
        raise SealError(f"cannot read sealed enforcement: {error}") from error
    expected = {"version": policy.VERSION, "null_output": "/dev/null"}
    registered = prereg.get("tool_policy") if isinstance(prereg, dict) else None
    if (not isinstance(prereg, dict) or prereg.get("round") != ENFORCED_ROUND
            or not isinstance(registered, dict) or set(registered) != set(expected) | {"sources"}
            or any(registered[k] != expected[k] for k in expected)
            or not isinstance(registered["sources"], dict) or set(registered["sources"]) != set(sources)
            or prereg.get("arm_tools") != policy.expected_tools()
            or prereg.get("setting_sources") != ""):
        raise SealError("sealed enforcement or arm roster differs from the implementation")
    continuation.check_sources(root, registered["sources"], sources, continuation.load())
    if committed:
        try:
            for name in POLICY_SOURCES:
                gitutil.committed_clean(root, name)
        except gitutil.NotCommitted as error:
            raise SealError(str(error)) from error
    return prereg

def _epoch(stamp):
    try:
        t = dt.datetime.fromisoformat(stamp)
    except (TypeError, ValueError):
        return None
    if t.tzinfo is None:
        return None
    return t.timestamp()


def lane_starts_after(seal_epoch, records):
    """-> lane ids with any start not strictly later than the seal commit (or no readable start)."""
    bad = []
    for r in records:
        stamps = [r.get("started_at")] + [a.get("started_at") for a in r.get("attempts") or []]
        epochs = [_epoch(s) for s in stamps]
        if not epochs or any(e is None or e <= seal_epoch for e in epochs):
            bad.append(r.get("lane"))
    return bad
