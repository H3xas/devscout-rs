"""Compares two graphs of one corpus on the names written without a receiver.

    python3 bench/own_member_calls.py --refs refs.jsonl --before graph.json \
        --after graph.json [--units units.jsonl] [--wrong FILE]
        [--facts compiler-facts.json --names names.jsonl [--disagreements FILE]]

REFS is the `tools/scout-semantic` output for the corpus commit that both
graphs map. The script reads saved files only and prints one JSON object:

- `precise`, without `--facts`: rows, right rows, wrong rows and unrounded precision of the
  precise tier in each graph, by the match rule of `devscout audit`. There one
  record can confirm more than one row.
- `added`: precise rows that only the later graph has. One record proves one
  row here. A row is `right` when a record without a receiver proves it and
  `wrong` when no record names its line, member and owner. It is
  `notDecidable` when the line also writes that member, or names it with a
  receiver or as a method group: a row has no column, so it can stand for
  that name. The same holds when the compiler leaves more than one owner.
  `precision` counts these rows as not right.
- `lost`: precise rows that only the earlier graph has.
- `unqualified`: in-graph calls without a receiver that the compiler records,
  and how many of them the precise tier of each graph names.
- `unqualifiedReads`: the same for bare reads, when REFS has `name` records.

REFS holds a repeated name on one line once, so without `--facts` a second row
for it is `notDecidable` too.

With `--units`, a row counts only when its file belongs to a unit the
compiler loaded; without it, when the compiler recorded a site in its file.
`--wrong` writes each added row that is not right with the targets the
compiler names.

`--facts` judges `added` from the `--emit compiler-facts` output for the same
commit instead, which has every occurrence with its position. The `name`
records of REFS then take no part in the figures above. The compiler facts say
what a name binds, not what the program does with it, so `--names`, the
`--names` output of the same tool, gives the role of each name from the syntax
tree. A name that has no role there, or two, is never a read. The report then
has a `names` part, on the reads of fields and properties of the graph:

- `reads`: how many there are and how many the precise tier of each graph names.
- `addedOnWrites`: wrong added rows on a line that only writes the member.

When REFS has `name` records too, `methods` compares the two sources on each
line, member and owner of an added row, and `--disagreements` writes those that
only one of them records as a use without a receiver.
"""

import argparse
import json
from collections import Counter, defaultdict


def read_lines(path):
    with open(path, encoding="utf-8") as fh:
        return [json.loads(line) for line in fh if line.strip()]


def precise_rows(graph):
    """Multiset of the precise `uses-member` rows of a graph."""
    return Counter(
        (e["from_file"], e["from_line"], e.get("member"), e["to"], e["to_file"])
        for e in graph["edges"]
        if e["kind"] == "uses-member" and not e.get("tier") and not e.get("heuristic"))


def loaded_files(refs, units):
    if units is None:
        return {r["file"] for r in refs}
    return {f for u in units if u["status"] == "ok" for f in u["files"]}


def sites_of(refs):
    sites = defaultdict(list)
    for r in refs:
        sites[(r["file"], r["startLine"])].append(r)
    return sites


def names_target(record, to):
    target = record.get("target")
    if record.get("external") or not target:
        return False
    if target == to:
        return True
    return record.get("targetKind") == "enum-member" and target.rpartition(".")[0] == to


def is_right(row, sites):
    file, line, member, to, _ = row
    return any(names_target(r, to) and member in (None, r["member"])
               for r in sites.get((file, line), ()))


def tally(rows, sites):
    right = sum(n for row, n in rows.items() if is_right(row, sites))
    total = sum(rows.values())
    return {"rows": total, "right": right, "wrong": total - right,
            "precision": right / total if total else None}


def found_uses(refs, rows, files, shape):
    """In-graph records of one shape, and those a precise row names."""
    wanted = Counter((r["file"], r["startLine"], r["member"], r["target"]) for r in refs
                     if r["shape"] == shape and not r.get("external") and r["file"] in files)
    named = Counter()
    for (file, line, member, to, _), n in rows.items():
        named[(file, line, member, to)] += n
    return sum(wanted.values()), sum(min(n, named[key]) for key, n in wanted.items())


def without_type_arguments(name):
    out, depth = [], 0
    for ch in name:
        depth += (ch == "<") - (ch == ">")
        if depth == 0 and ch != ">":
            out.append(ch)
    return "".join(out)


def owner_in_refs(record):
    target = record.get("target")
    if record.get("external") or not target:
        return None
    return target.rpartition(".")[0] if record.get("targetKind") == "enum-member" else target


def uses_in_refs(refs):
    """What the compiler records per line, member and owner: `use` for a name
    without a receiver, `receiver` for one that has it, `candidate` when the
    compiler leaves more than one owner, `other` for the rest."""
    candidates = defaultdict(set)
    for r in refs:
        if r.get("ambiguous"):
            candidates[(r["file"], r["startLine"], r["member"], r["shape"])].add(r.get("target"))
    uses = defaultdict(Counter)
    for r in refs:
        owner = owner_in_refs(r)
        if owner is None:
            continue
        kind = "use" if r["shape"] in ("bare", "name") else "receiver"
        if len(candidates.get((r["file"], r["startLine"], r["member"], r["shape"]), ())) > 1:
            kind = "candidate"
        uses[(r["file"], r["startLine"], r["member"], owner)][kind] += 1
    return uses


def uses_in_facts(facts, names, graph):
    """The same from the compiler facts, one count per occurrence. A call that
    fits no overload still has a known owner when every candidate has the same."""
    ids = {d["id"].replace("+", "."): d["id"] for d in graph["defs"]}
    roles = defaultdict(set)
    for n in names:
        roles[(n["file"], n["line"], n["char"])].add(n["role"])
    uses, seen = defaultdict(Counter), set()
    for site in facts["occurrences"]["sites"]:
        # A file that two projects compile has each of its names twice.
        at = (site["file"], site["name"]["line"], site["name"]["char"])
        bound = [site["target"]] if site.get("target") else site.get("candidates") or []
        bound = [b for b in bound if b.get("member")]
        if not bound or at in seen:
            continue
        seen.add(at)
        kind = {"invocation": "use", "identifier": "other"}.get(site["shape"], "receiver")
        if kind == "other" and not bound[0].get("overloadSignature") and len(roles[at]) == 1:
            role, = roles[at]
            kind = role if role in ("read", "written") else "other"
        owners = {(without_type_arguments(b["type"]), b["member"]) for b in bound}
        for owner, member in owners:
            if owner in ids:
                key = (site["file"], site["span"]["startLine"], member, ids[owner])
                uses[key][kind if len(owners) == 1 else "candidate"] += 1
    return uses


def by_key(rows):
    keyed = Counter()
    for (file, line, member, to, _), n in rows.items():
        keyed[(file, line, member, to)] += n
    return keyed


def verdicts(added, uses, every_occurrence):
    """Right, not decidable and wrong rows of each line, member and owner."""
    out = {}
    for key, n in by_key(added).items():
        found = uses.get(key, Counter())
        own = found["use"] + found["read"]
        if not own and not found["receiver"] and not found["candidate"]:
            out[key] = (0, 0, n)
        elif sum(found.values()) > own:
            out[key] = (0, n, 0)
        else:
            right = min(n, own)
            out[key] = (right, 0, n - right) if every_occurrence else (right, n - right, 0)
    return out


def tally_added(judged):
    right, undecided, wrong = (sum(v[i] for v in judged.values()) for i in range(3))
    total = right + undecided + wrong
    return {"rows": total, "right": right, "notDecidable": undecided, "wrong": wrong,
            "precision": right / total if total else None}


def rows_not_right(added, judged, uses, sites):
    out = []
    files = {row[:4]: row[4] for row in added}
    for key, (_, undecided, wrong) in sorted(judged.items(), key=lambda item: str(item[0])):
        if not undecided and not wrong:
            continue
        file, line, member, to = key
        expected = sorted({r["target"] if not r.get("external") else "external"
                           for r in sites.get((file, line), ()) if r["member"] == member})
        out.append({"file": file, "line": line, "member": member, "bound": to,
                    "boundFile": files[key], "expected": expected,
                    "recorded": dict(uses.get(key, {})),
                    "notDecidable": undecided, "wrong": wrong})
    return out


def score_names(uses, old, new, judged, files):
    reads = {key: found["read"] for key, found in uses.items()
             if found["read"] and key[0] in files}
    named = [sum(min(n, rows[key]) for key, n in reads.items())
             for rows in (by_key(old), by_key(new))]
    return {"reads": {"sites": sum(reads.values()), "before": named[0], "after": named[1]},
            "addedOnWrites": sum(wrong for key, (_, _, wrong) in judged.items()
                                 if wrong and uses.get(key, {}).get("written"))}


def compare_methods(keys, by_refs, by_facts):
    """Whether two sources record a use without a receiver at the same places."""
    counts, differ = Counter(), []
    for key in sorted(keys, key=str):
        found = by_facts.get(key, Counter())
        verdict = (by_refs.get(key, Counter())["use"] > 0, found["use"] + found["read"] > 0)
        counts[verdict] += 1
        if verdict[0] != verdict[1]:
            differ.append({"file": key[0], "line": key[1], "member": key[2], "bound": key[3],
                           "recordedBy": "refs" if verdict[0] else "facts"})
    return {"both": counts[True, True], "neither": counts[False, False],
            "onlyRefs": counts[True, False], "onlyFacts": counts[False, True]}, differ


def compare(refs, before, after, units=None, facts=None, names=()):
    files = loaded_files(refs, units)
    has_names = any(r["shape"] == "name" for r in refs)
    recorded = uses_in_refs(refs)
    uses = recorded
    if facts:
        refs = [r for r in refs if r["shape"] != "name"]
        uses = uses_in_facts(facts, names, after)
    sites = sites_of(refs)
    old, new = (Counter({row: n for row, n in precise_rows(g).items() if row[0] in files})
                for g in (before, after))
    added, lost = new - old, old - new
    judged = verdicts(added, uses, every_occurrence=bool(facts))

    def found(shape):
        total, found_before = found_uses(refs, old, files, shape)
        _, found_after = found_uses(refs, new, files, shape)
        return {"sites": total, "before": found_before, "after": found_after,
                "missed": total - found_after}

    report = {
        "added": tally_added(judged),
        "lost": tally(lost, sites),
        "unqualified": found("bare"),
    }
    differ = []
    if facts:
        report["names"] = score_names(uses, old, new, judged, files)
        if has_names:
            report["methods"], differ = compare_methods(judged, recorded, uses)
    else:
        report = {"precise": {"before": tally(old, sites), "after": tally(new, sites)}, **report}
        if has_names:
            report["unqualifiedReads"] = found("name")
    return report, rows_not_right(added, judged, uses, sites), differ


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--refs", required=True)
    parser.add_argument("--before", required=True)
    parser.add_argument("--after", required=True)
    parser.add_argument("--units")
    parser.add_argument("--wrong")
    parser.add_argument("--facts")
    parser.add_argument("--names")
    parser.add_argument("--disagreements")
    args = parser.parse_args(argv)
    if bool(args.facts) != bool(args.names):
        parser.error("--facts and --names go together")
    graphs = []
    for path in (args.before, args.after):
        with open(path, encoding="utf-8") as fh:
            graphs.append(json.load(fh))
    units = read_lines(args.units) if args.units else None
    facts, names = None, []
    if args.facts:
        with open(args.facts, encoding="utf-8") as fh:
            facts = json.load(fh)
        names = read_lines(args.names)
    report, wrong, differ = compare(read_lines(args.refs), *graphs, units, facts, names)
    for path, rows in ((args.wrong, wrong), (args.disagreements, differ)):
        if path:
            with open(path, "w", encoding="utf-8") as fh:
                fh.writelines(json.dumps(row, sort_keys=True) + "\n" for row in rows)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
