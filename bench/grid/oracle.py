"""Oracle truth sets for the references and impact tasks, built from a compiler oracle's
`refs.jsonl` (the output of `tools/scout-semantic`).

Rule (fixed before any grid cell is graded):
- A record counts only when `ambiguous` is false, `external` is false and `shape` is not `name`.
- references core: the files, other than the task type's declaring file(s), holding a counted
  record whose `target` equals the task type id. Declaring files are the registered ones plus
  every `targetFile` those records name.
- impact hop 1: the files other than the seed holding a counted record whose `targetFile` is
  the seed; hop 2: the same relation applied to the hop-1 files, minus the seed and hop 1.
  The graded set is hop 1 plus hop 2, because the task asks `--hops 2`.

The truth sets hold member accesses and calls. `name` records, the bare reads of fields and
properties, came later and stay out, so a set does not depend on the age of the file. A type named only as a type (a field type, a base
list, a generic argument) has no record. The oracle set is therefore a member-use set, graded
beside the text set rather than replacing it. Any empty set, or a type id no record carries,
is a refusal: a vacuous truth set would grade every arm correct.
"""

import hashlib
import json


class OracleError(ValueError):
    pass


def counted(records):
    for r in records:
        if (r.get("ambiguous") is False and r.get("external") is False
                and r.get("shape") != "name"):
            yield r


def read_records(path):
    with open(path, encoding="utf-8") as f:
        for n, line in enumerate(f, 1):
            line = line.strip()
            if not line:
                continue
            try:
                yield json.loads(line)
            except ValueError as e:
                raise OracleError(f"{path}:{n}: not JSON: {e}") from None


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def references_core(records, type_id, declaring):
    hits = [r for r in counted(records) if r.get("target") == type_id]
    if not hits:
        raise OracleError(f"type id {type_id!r}: no counted record targets it")
    decl = set(declaring) | {r["targetFile"] for r in hits if r.get("targetFile")}
    core = sorted({r["file"] for r in hits} - decl)
    return core, sorted(decl)


def dependents(records, files):
    files = set(files)
    return {r["file"] for r in counted(records) if r.get("targetFile") in files}


def impact_hops(records, seed):
    records = list(records)
    hop1 = dependents(records, {seed}) - {seed}
    hop2 = dependents(records, hop1) - {seed} - hop1
    return sorted(hop1), sorted(hop2)


def build(refs_path, tasks, pin, source_tree):
    """tasks: {id: {"kind": "references", "type_id", "declaring": [...]} |
                   {"kind": "impact", "seed"}} -> the committed oracle.json object."""
    records = list(read_records(refs_path))
    sets = {}
    for tid in sorted(tasks):
        t = tasks[tid]
        if t["kind"] == "references":
            core, decl = references_core(records, t["type_id"], t.get("declaring", []))
            if not core:
                raise OracleError(f"{tid}: references core is empty")
            sets[tid] = {"kind": "references", "type_id": t["type_id"], "declaring": decl, "core": core}
        elif t["kind"] == "impact":
            hop1, hop2 = impact_hops(records, t["seed"])
            if not hop1 and not hop2:
                raise OracleError(f"{tid}: impact beyond-seed set is empty")
            sets[tid] = {"kind": "impact", "seed": t["seed"], "hop1": hop1, "hop2": hop2,
                         "graded": sorted(set(hop1) | set(hop2))}
        else:
            raise OracleError(f"{tid}: kind {t['kind']!r} has no oracle rule")
    return {"schema": "oracle-sets/1", "rule": "see bench/grid/oracle.py",
            "input": {"file": "refs.jsonl", "sha256": sha256_file(refs_path), "records": len(records)},
            "pin": pin, "source_tree": source_tree, "sets": sets}
