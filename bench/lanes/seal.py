"""Seal of the agent-outcome set: tickets, truth, admission verdicts, prompts, preregistration.

The manifest lists the sha256 of every file under the sealed directory. A lane may start only
when the manifest matches the files byte for byte and the directory is committed and clean, so
the commit time is the proof that every sealed file existed before any lane.
"""

import datetime as dt
import hashlib
import json
import os
import re
import subprocess
from pathlib import Path

import gitutil

SCHEMA = "agent-outcome-manifest/1"
MANIFEST = "manifest.json"
ORIGINAL_ROUND = "2026-09-28-0.8.0"
COMPROMISED_ROUND = "2026-12-16-0.8.0"
ENFORCED_ROUND = "2026-12-17-0.8.0"
SHARED_DIR = "bench/truth/agent-outcome"
SOURCE_DIR = "bench/lanes"
REGISTRATION_V1 = "agent-outcome-prereg/1"
REGISTRATION_V2 = "agent-outcome-prereg/2"
REGISTRATION_V3 = "agent-outcome-prereg/3"
SUBSCRIPTION = "subscription token"
BUILD_INPUTS = ("src", "Cargo.toml", "Cargo.lock", "build.rs")
HOST_SOURCE = "bench/benchmark_host.py"
JUDGE_TEXTS = ("judge-system.md", "judge-reply.md")
PROOF_RECEIPT = "judge-proof.json"
CLASSIFIER_RULES = ("exclude", "stop")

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


# ---------------------------------------------------------------- registration of an enforced round

def read_json(path):
    """A JSON object from `path`; a link, a repeated key or any other value is refused."""
    path = Path(path)

    def unique(pairs):
        out = dict(pairs)
        if len(out) != len(pairs):
            raise ValueError("a key is given twice")
        return out

    if path.is_symlink():
        raise SealError(f"{path.name}: linked file")
    try:
        value = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)
    except (OSError, ValueError) as error:
        raise SealError(f"{path.name}: unreadable: {error}") from None
    if not isinstance(value, dict):
        raise SealError(f"{path.name}: not a JSON object")
    return value


def enforced(round_id):
    """Every round runs under the enforced tool policy, except the two that came before it."""
    round_path(round_id)
    return round_id not in (ORIGINAL_ROUND, COMPROMISED_ROUND)


def sources(repo):
    """-> {path: sha256} of every lane module; the tests are not sealed."""
    out = {}
    for path in sorted((Path(repo) / SOURCE_DIR).glob("*.py")):
        if path.is_symlink():
            raise SealError(f"{path.name}: symbolic links are not sealed")
        out[f"{SOURCE_DIR}/{path.name}"] = hashlib.sha256(path.read_bytes()).hexdigest()
    return out


def build_sources(repo):
    path = Path(repo) / HOST_SOURCE
    if path.is_symlink():
        raise SealError("shared harness source is a symbolic link")
    return {HOST_SOURCE: hashlib.sha256(path.read_bytes()).hexdigest()}


def release_version(p):
    return p["tree"]["ref"].rsplit("/", 1)[-1]


def is_digest(value):
    return isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def _count(value):
    return type(value) is int and value >= 1


def _text(value):
    return isinstance(value, str) and bool(value.strip())


def _names(value):
    return isinstance(value, list) and bool(value) and all(_text(item) for item in value)


def _registration_problems(p, round_id):
    """The first-order shape of a registration: what later code reads without asking again."""
    def part(key):
        value = p.get(key)
        return value if isinstance(value, dict) else {}

    tree, judge, caps, policy_, replaces = (part(k) for k in ("tree", "judge", "caps", "tool_policy", "replaces"))
    digests = policy_.get("sources")
    checks = {
        "round": p.get("round") == round_id,
        "schema": p.get("schema") in ((REGISTRATION_V1,) if round_id == ENFORCED_ROUND
                                      else (REGISTRATION_V2, REGISTRATION_V3)),
        "model, effort or CLI version": all(_text(p.get(k)) for k in ("model", "effort", "cli_version")),
        "measured tree": _text(tree.get("ref")) and re.fullmatch(r"[0-9a-f]{40}", str(tree.get("commit"))),
        "tickets, arms or lane order": all(_names(p.get(k)) for k in ("tickets", "arms", "lane_order")),
        "run or attempt counts": all(_count(p.get(k)) for k in ("runs_per_arm", "void_runs", "attempts_max", "parallel")),
        "void threshold": type(p.get("void_threshold")) in (int, float),
        "caps": all(_count(caps.get(k)) for k in ("turns", "context_tokens", "wall_seconds")),
        "judge": all(_text(judge.get(k)) for k in ("model", "effort")) and _count(judge.get("attempts_max")),
        "shuffle seed": _text(p.get("shuffle_seed")),
        "account limit rule": _text(part("rules").get("spend_limit")),
        "predictions": isinstance(p.get("predictions"), list) and all(isinstance(x, dict) for x in p["predictions"]),
        "arm toolsets": part("arm_tools") and all(isinstance(v, dict) for v in part("arm_tools").values()),
        "ambient settings": p.get("setting_sources") == "",
        "tool policy": (set(policy_) == {"version", "null_output", "sources"} and policy_["null_output"] == "/dev/null"
                        and isinstance(digests, dict) and set(digests) >= set(POLICY_SOURCES)
                        and all(name.startswith(SOURCE_DIR + "/") and is_digest(d) for name, d in digests.items())),
    }
    if p.get("schema") in (REGISTRATION_V2, REGISTRATION_V3):
        checks.update({
            "judge texts": (judge.get("system_text"), judge.get("reply_text")) == JUDGE_TEXTS,
            "judge proof": p.get("judge_proof") == PROOF_RECEIPT,
            "classifier rule": p.get("classifier_rule") in CLASSIFIER_RULES,
            "replaced round and reason": (_text(replaces.get("round")) and replaces["round"] != round_id
                                          and _text(replaces.get("reason"))),
        })
    if p.get("schema") == REGISTRATION_V3:
        inputs = tree.get("inputs")
        helpers = part("build_sources")
        checks.update({
            "authentication": p.get("auth") == SUBSCRIPTION,
            "release ref": re.fullmatch(r"refs/heads/release/[0-9]+\.[0-9]+\.[0-9]+", str(tree.get("ref"))),
            "build inputs": (isinstance(inputs, dict) and set(inputs) == set(BUILD_INPUTS)
                             and all(re.fullmatch(r"[0-9a-f]{40}", str(oid)) for oid in inputs.values())),
            "binary identities": (is_digest(tree.get("binary_sha256")) and is_digest(p.get("cli_sha256"))
                                  and re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", str(p.get("cli_version")))),
            "serial caps": (p.get("parallel") == 1 and p.get("attempts_max") == judge.get("attempts_max") == 2),
            "classifier stop": p.get("classifier_rule") == "stop",
            "shared harness sources": set(helpers) == {HOST_SOURCE} and is_digest(helpers[HOST_SOURCE]),
        })
    return [name for name, ok in checks.items() if not ok]


def registration(repo, round_id):
    p = read_json(Path(repo) / round_path(round_id) / "preregistration.json")
    if problems := _registration_problems(p, round_id):
        raise SealError("invalid round registration: " + ", ".join(problems))
    return p


def _differing(registered, actual):
    return sorted(name for name in registered.keys() | actual.keys() if registered.get(name) != actual.get(name))


def _covered(p, digests):
    """Version 1 of the registration sealed the launch modules only; version 2 seals every lane module."""
    return digests if p["schema"] != REGISTRATION_V1 else {k: v for k, v in digests.items() if k in POLICY_SOURCES}


def _matches_working_tree(repo, p):
    from lanes import policy

    if p["tool_policy"]["version"] != policy.VERSION or p["arm_tools"] != policy.expected_tools():
        raise SealError("registered tool policy or arm roster differs from the implementation")
    if changed := _differing(p["tool_policy"]["sources"], _covered(p, sources(repo))):
        raise SealError("sealed sources differ in the working tree: " + ", ".join(changed))
    if p["schema"] == REGISTRATION_V3 and build_sources(repo) != p["build_sources"]:
        raise SealError("registered shared harness differs from the working tree")
    others = [Path(repo) / SHARED_DIR / "preregistration-0.8.0.json"]
    others += [folder / "preregistration.json" for folder in (Path(repo) / round_path(p["round"])).parent.iterdir()
               if folder.name != p["round"]]
    for other in others:
        if other.is_file() and read_json(other).get("shuffle_seed") == p["shuffle_seed"]:
            raise SealError("the shuffle seed repeats another round's seed")


def live(repo, round_id):
    """The registration, when the working tree is the one it sealed. Needed before a session starts and
    before a score is written."""
    if stale := sorted(name for name in os.environ if name.startswith("BENCH_CONTINUATION")):
        raise SealError("a round takes no continuation authorization: unset " + ", ".join(stale))
    p = registration(repo, round_id)
    _matches_working_tree(repo, p)
    names = p["tool_policy"]["sources"].keys() | p.get("build_sources", {}).keys()
    specs = [f":(literal){name}" for name in sorted(names)]
    try:
        changed = gitutil._git(repo, "status", "--porcelain", "--untracked-files=all", "--", *specs)
        tracked = gitutil._git(repo, "ls-files", "--", *specs).splitlines()
    except gitutil.NotCommitted as error:
        raise SealError(str(error)) from None
    if changed.strip() or len(tracked) != len(specs):
        raise SealError("sealed sources are not committed:\n" + changed.rstrip())
    return p


def recorded(repo, round_id):
    """The registration, when it names the sources of the round's own seal commit. Later source edits do
    not change the answer. Before the seal is committed, the working tree takes the place of that commit."""
    p = registration(repo, round_id)
    folder = round_path(round_id)
    if not _blob(repo, "HEAD", f"{folder}/{MANIFEST}"):
        _matches_working_tree(repo, p)
        return p
    try:
        commit = gitutil.committed_clean(repo, folder)["commit"]
        listed = gitutil._git(repo, "ls-tree", "--name-only", commit, f"{SOURCE_DIR}/").splitlines()
    except gitutil.NotCommitted as error:
        raise SealError(str(error)) from None
    actual = {name: hashlib.sha256(_blob(repo, commit, name) or b"").hexdigest()
              for name in listed if name.endswith(".py")}
    if changed := _differing(p["tool_policy"]["sources"], _covered(p, actual)):
        raise SealError(f"registered sources differ from seal commit {commit[:12]}: " + ", ".join(changed))
    if p["schema"] == REGISTRATION_V3:
        host = _blob(repo, commit, HOST_SOURCE)
        if host is None or hashlib.sha256(host).hexdigest() != p["build_sources"][HOST_SOURCE]:
            raise SealError("registered shared harness differs from the seal commit")
    return p


def _blob(repo, commit, name):
    p = subprocess.run(["git", "-C", str(repo), "cat-file", "blob", f"{commit}:{name}"], capture_output=True)
    return p.stdout if p.returncode == 0 else None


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
