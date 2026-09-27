"""Seal of the agent-outcome set: tickets, truth, admission verdicts, prompts, preregistration.

The manifest lists the sha256 of every file under the sealed directory. A lane may start only
when the manifest matches the files byte for byte and the directory is committed and clean, so
the commit time is the proof that every sealed file existed before any lane.
"""

import datetime as dt
import hashlib
import json
from pathlib import Path

import gitutil

SCHEMA = "agent-outcome-manifest/1"
MANIFEST = "manifest.json"


class SealError(RuntimeError):
    pass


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


def build(seal_dir, sealed_date, corpus=None):
    return {
        "schema": SCHEMA,
        "sealed": sealed_date,
        "protocol": "docs/benchmarks/agentic.md",
        "corpus": corpus or {"id": "csharp", "repo": "MassTransit/MassTransit"},
        "hash": "sha256 hex digest of each file's bytes, as printed by `shasum -a 256`",
        "files": _files(seal_dir),
    }


def dumps(manifest):
    return json.dumps(manifest, indent=2, sort_keys=True, ensure_ascii=False) + "\n"


def write_manifest(seal_dir, manifest):
    (Path(seal_dir) / MANIFEST).write_text(dumps(manifest), encoding="utf-8")


def check(seal_dir):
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
    return problems


def require_sealed(repo, seal_dir_rel):
    problems = check(Path(repo) / seal_dir_rel)
    if problems:
        raise SealError("seal check failed:\n" + "\n".join(problems))
    try:
        return gitutil.committed_clean(repo, seal_dir_rel)
    except gitutil.NotCommitted as e:
        raise SealError(str(e)) from None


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
