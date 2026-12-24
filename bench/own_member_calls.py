"""Compares two graphs of one corpus on the names written without a receiver.

    python3 bench/own_member_calls.py --refs refs.jsonl --before graph.json \\
        --after graph.json [--units units.jsonl] \\
        [--facts compiler-facts.json --names names.jsonl --edges edges.jsonl \\
         [--wrong FILE] [--shared FILE]]

REFS is the `tools/scout-semantic` output for the corpus commit that both
graphs map. The script reads saved files only and prints one JSON object:

- `precise`: rows, right rows, wrong rows and unrounded precision of the
  precise tier in each graph, by the match rule of `devscout audit`. There one
  record can confirm more than one row.
- `lost`: precise rows that only the earlier graph has, by the same rule.
- `unqualified`: in-graph calls without a receiver that the compiler records,
  and how many of them the precise tier of each graph names.
- `unqualifiedReads`: the same for bare reads, when REFS has `name` records.

With `--units`, a row counts only when its file belongs to a unit the
compiler loaded; without it, when the compiler recorded a site in its file.

The precise rows that only the later graph has are judged one by one, by the
position of the reference that each row came from. That needs three files:

- `--edges`: what `devscout map` writes to the path in `SCOUT_EDGE_PROVENANCE`
  while it builds the later graph. It names the position of each row.
- `--facts`: the `--emit compiler-facts` output for the commit. It says what
  the name at each position binds.
- `--names`: the `--names` output of the same tool. It says from the syntax
  tree what the program does with the name there.

The report then has these parts:

- `added`: a row is `right` when the compiler binds a call or a read at its
  position to its member and owner, and each occurrence proves one row only.
  It is `wrong` when the compiler binds something else or nothing there, or
  when the name is written. It is `notDecidable` when the compiler leaves more
  than one owner. `precision` counts every row and only these right ones.
  `sharedLine` counts the rows whose line also has another use of the same
  member and owner: without the position, such a row could stand for that use.
- `calls` and `reads`: the same figures for the two kinds of use.
- `addedByRecords`: the same rows, where a right row also needs a record of
  REFS that names its line, member and owner. `added` never reads REFS.
- `names`: the reads of fields and properties of the graph without a receiver,
  how many the precise tier of each graph names, and the added rows that stand
  on a written name.

When a line has several rows of one member and owner and some of them are not
new, the wrong ones count as new first. `--wrong` writes each added row that is
not right, `--shared` each row of `sharedLine`.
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


def key_of(edge):
    return (edge["file"], edge["line"], edge["member"], edge["to"])


def owner_in_refs(record):
    target = record.get("target")
    if record.get("external") or not target:
        return None
    return target.rpartition(".")[0] if record.get("targetKind") == "enum-member" else target


def recorded_uses(refs):
    """The line, member and owner of every in-graph record that leaves one owner."""
    owners = defaultdict(set)
    for r in refs:
        owners[(r["file"], r["startLine"], r["member"], r["shape"])].add(owner_in_refs(r))
    return {(file, line, member, owner) for (file, line, member, _), found in owners.items()
            for owner in found if owner is not None and len(found) == 1}


def occurrences(facts, names, graph):
    """What the compiler binds at each position, as (kind, owners): `call` and
    `read` for a name without a receiver, `receiver` for one that has it,
    `written`, and `other` for a method group, an event or `nameof`. A call that
    fits no overload still has a known owner when every candidate has the same.

    The name of an access is found at its own position and at the start of the
    access, where the reference of the index begins."""
    ids = {d["id"].replace("+", "."): d["id"] for d in graph["defs"]}
    roles = defaultdict(set)
    for n in names:
        roles[(n["file"], n["line"], n["char"])].add(n["role"])
    found = {}
    for site in facts["occurrences"]["sites"]:
        bound = [site["target"]] if site.get("target") else site.get("candidates") or []
        bound = [b for b in bound if b.get("member")]
        if not bound:
            continue
        at = (site["file"], site["name"]["line"], site["name"]["char"])
        kind = {"invocation": "call", "identifier": "other"}.get(site["shape"], "receiver")
        if kind == "other" and not bound[0].get("overloadSignature") and len(roles[at]) == 1:
            role, = roles[at]
            kind = role if role in ("read", "written") else "other"
        owners = {ids.get(without_type_arguments(b["type"])) for b in bound}
        # A file that two projects compile has each of its names twice.
        entry = found.setdefault((at, bound[0]["member"]), (kind, set(), site["span"]))
        entry[1].update(owners)
    return found


def by_start(found):
    """The occurrences a reference that begins at a position can stand for."""
    starts = defaultdict(list)
    for ((file, line, char), member), (kind, owners, span) in found.items():
        entry = [kind, owners, False]
        for at in {(line, char), (span["startLine"], span.get("startChar", char))}:
            starts[(file, *at, member)].append(entry)
    return starts


def judge_edge(edge, starts):
    """(verdict, kind of the occurrence). One occurrence proves one edge, so a match takes it."""
    (line, char), = edge["at"] or [(None, None)]
    here = [o for o in starts.get((edge["file"], line, char, edge["member"]), ()) if not o[2]]
    named = [o for o in here if edge["to"] in o[1]]
    for occurrence in named:
        if occurrence[0] in ("call", "read", "receiver"):
            occurrence[2] = True
            return "right" if len(occurrence[1]) == 1 else "notDecidable", occurrence[0]
    return "written" if any(o[0] == "written" for o in named) else "wrong", None


def uses_per_line(found):
    uses = defaultdict(Counter)
    for ((file, _, _), member), (kind, owners, span) in found.items():
        for owner in owners - {None}:
            uses[(file, span["startLine"], member, owner)][kind] += 1
    return uses


def tally_verdicts(verdicts):
    counts = Counter(verdicts)
    total = sum(counts.values())
    return {"rows": total, "right": counts["right"], "notDecidable": counts["notDecidable"],
            "wrong": counts["wrong"] + counts["written"],
            "precision": counts["right"] / total if total else None}


def by_key(rows):
    keyed = Counter()
    for (file, line, member, to, _), n in rows.items():
        keyed[(file, line, member, to)] += n
    return keyed


def check_edges(edges, rows):
    listed = Counter((*key_of(e), e["to_file"]) for e in edges)
    if listed != rows:
        raise ValueError("--edges does not list the precise rows of --after: "
                         f"{sum((rows - listed).values())} missing, "
                         f"{sum((listed - rows).values())} more")


ORDER = ("written", "wrong", "notDecidable", "right")


def judge_added(added, edges, found):
    """(edge, verdict, kind) of each added row. Nothing tells which rows of one key
    are new, so the wrong ones count first and those on a receiver last."""
    starts = by_start(found)
    per_key = defaultdict(list)
    wanted = by_key(added)
    for edge in edges:
        if key_of(edge) in wanted:
            per_key[key_of(edge)].append((edge, *judge_edge(edge, starts)))
    out = []
    for key, n in sorted(wanted.items(), key=str):
        out += sorted(per_key[key],
                      key=lambda row: (ORDER.index(row[1]), row[2] == "receiver"))[:n]
    return out


def score_names(uses, old, new, judged, files):
    reads = {key: found["read"] for key, found in uses.items()
             if found["read"] and key[0] in files}
    named = [sum(min(n, rows[key]) for key, n in reads.items())
             for rows in (by_key(old), by_key(new))]
    return {"reads": {"sites": sum(reads.values()), "before": named[0], "after": named[1]},
            "addedOnWrites": sum(verdict == "written" for _, verdict, _ in judged)}


def is_use(row, use):
    """Edges with one line, member and owner share one `step`, so what stands at the
    position decides, and the step only where nothing does."""
    edge, _, kind = row
    return kind == use or (kind is None and edge["step"] == f"own-member-{use}")


def shares_line(uses, edge):
    found = uses.get(key_of(edge), Counter())
    return sum(found.values()) > found["call"] + found["read"]


def score_added(added, old, new, files, refs, facts, names, edges, graph):
    found = occurrences(facts, names, graph)
    uses = uses_per_line(found)
    edges = [e for e in edges if e["tier"] == "precise" and e["file"] in files]
    check_edges(edges, new)
    judged = judge_added(added, edges, found)
    shared = [row for row in judged if shares_line(uses, row[0])]
    recorded = recorded_uses(refs)
    by_records = [verdict if verdict != "right" or key_of(edge) in recorded else "wrong"
                  for edge, verdict, _ in judged]
    report = {"added": {**tally_verdicts(row[1] for row in judged), "sharedLine": len(shared)},
              "calls": tally_verdicts(row[1] for row in judged if is_use(row, "call")),
              "reads": tally_verdicts(row[1] for row in judged if is_use(row, "read")),
              "addedByRecords": tally_verdicts(by_records),
              "names": score_names(uses, old, new, judged, files)}
    not_right = [row[:2] for row, verdict in zip(judged, by_records) if verdict != "right"]
    return report, not_right, [row[:2] for row in shared]


def compare(refs, before, after, units=None, facts=None, names=(), edges=()):
    files = loaded_files(refs, units)
    sites = sites_of(refs)
    old, new = (Counter({row: n for row, n in precise_rows(g).items() if row[0] in files})
                for g in (before, after))
    added = new - old

    def found(shape):
        total, found_before = found_uses(refs, old, files, shape)
        _, found_after = found_uses(refs, new, files, shape)
        return {"sites": total, "before": found_before, "after": found_after,
                "missed": total - found_after}

    report = {"precise": {"before": tally(old, sites), "after": tally(new, sites)},
              "addedRows": sum(added.values()),
              "lost": tally(old - new, sites),
              "unqualified": found("bare")}
    if any(r["shape"] == "name" for r in refs):
        report["unqualifiedReads"] = found("name")
    if not facts:
        return report, [], []
    judged, not_right, shared = score_added(
        added, old, new, files, refs, facts, names, edges, after)
    return {**report, **judged}, not_right, shared


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("refs", "before", "after"):
        parser.add_argument(f"--{name}", required=True)
    for name in ("units", "facts", "names", "edges", "wrong", "shared"):
        parser.add_argument(f"--{name}")
    args = parser.parse_args(argv)
    if len({bool(args.facts), bool(args.names), bool(args.edges)}) != 1:
        parser.error("--facts, --names and --edges go together")
    graphs = []
    for path in (args.before, args.after):
        with open(path, encoding="utf-8") as fh:
            graphs.append(json.load(fh))
    units = read_lines(args.units) if args.units else None
    facts, names, edges = None, [], []
    if args.facts:
        with open(args.facts, encoding="utf-8") as fh:
            facts = json.load(fh)
        names, edges = read_lines(args.names), read_lines(args.edges)
    report, wrong, shared = compare(read_lines(args.refs), *graphs, units, facts, names, edges)
    for path, rows in ((args.wrong, wrong), (args.shared, shared)):
        if path:
            with open(path, "w", encoding="utf-8") as fh:
                fh.writelines(json.dumps({**edge, "verdict": verdict}, sort_keys=True) + "\n"
                              for edge, verdict in rows)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
