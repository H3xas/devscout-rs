"""Compares two graphs of one corpus on the calls written without a receiver.

    python3 bench/own_member_calls.py --refs refs.jsonl --before graph.json \
        --after graph.json [--units units.jsonl] [--wrong FILE]

REFS is the `tools/scout-semantic` output for the corpus commit that both
graphs map. The script reads saved files only and prints one JSON object:

- `precise`: rows, right rows, wrong rows and unrounded precision of the
  precise tier in each graph, by the match rule of `devscout audit`.
- `added`: precise rows that only the later graph has, right and wrong.
- `lost`: precise rows that only the earlier graph has.
- `unqualified`: in-graph calls without a receiver that the compiler records,
  and how many of them the precise tier of each graph names.

With `--units`, a row counts only when its file belongs to a unit the
compiler loaded; without it, when the compiler recorded a site in its file.
`--wrong` writes each wrong added row with the targets the compiler names.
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


def found_calls(refs, rows, files):
    """In-graph calls without a receiver, and those a precise row names."""
    wanted = Counter((r["file"], r["startLine"], r["member"], r["target"]) for r in refs
                     if r["shape"] == "bare" and not r.get("external") and r["file"] in files)
    named = Counter()
    for (file, line, member, to, _), n in rows.items():
        named[(file, line, member, to)] += n
    return sum(wanted.values()), sum(min(n, named[key]) for key, n in wanted.items())


def wrong_rows(rows, sites):
    out = []
    for row, n in sorted(rows.items(), key=lambda item: str(item[0])):
        if is_right(row, sites):
            continue
        file, line, member, to, to_file = row
        expected = sorted({r["target"] if not r.get("external") else "external"
                           for r in sites.get((file, line), ()) if r["member"] == member})
        out.append({"file": file, "line": line, "member": member, "bound": to,
                    "boundFile": to_file, "expected": expected, "count": n})
    return out


def compare(refs, before, after, units=None):
    files = loaded_files(refs, units)
    sites = sites_of(refs)
    old, new = (Counter({row: n for row, n in precise_rows(g).items() if row[0] in files})
                for g in (before, after))
    added, lost = new - old, old - new
    calls, found_before = found_calls(refs, old, files)
    _, found_after = found_calls(refs, new, files)
    report = {
        "precise": {"before": tally(old, sites), "after": tally(new, sites)},
        "added": tally(added, sites),
        "lost": tally(lost, sites),
        "unqualified": {"calls": calls, "before": found_before, "after": found_after,
                        "missed": calls - found_after},
    }
    return report, wrong_rows(added, sites)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--refs", required=True)
    parser.add_argument("--before", required=True)
    parser.add_argument("--after", required=True)
    parser.add_argument("--units")
    parser.add_argument("--wrong")
    args = parser.parse_args(argv)
    graphs = []
    for path in (args.before, args.after):
        with open(path, encoding="utf-8") as fh:
            graphs.append(json.load(fh))
    units = read_lines(args.units) if args.units else None
    report, wrong = compare(read_lines(args.refs), *graphs, units)
    if args.wrong:
        with open(args.wrong, "w", encoding="utf-8") as fh:
            fh.writelines(json.dumps(row, sort_keys=True) + "\n" for row in wrong)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
