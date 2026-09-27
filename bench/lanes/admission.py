"""Admission test for a graph-shaped agent-outcome ticket.

A ticket is admitted when its fix changes at least `min_sites` production `.cs` files and no
single ticket term recovers more than `max_recall` of them. Terms are the maximal
`[A-Za-z0-9_]` runs of the ticket text, lowercased, at least three characters long; a term held
by more than `df_max` of the base tree's production files is too common to be a search string
and is left out. A file holds a term when its text contains it case-insensitively, the reading
of a plain `rg -i -F` search. The change-site files the best term misses are the graph-only
subset: what an agent cannot reach from the ticket's words alone.

Every comparison is done on exact fractions, so a boundary value such as 3/5 = 0.60 admits and
nothing is decided by float rounding.
"""

import re
import subprocess
from fractions import Fraction
from pathlib import PurePosixPath

from lanes import coverage

TERM_RE = re.compile(r"[A-Za-z0-9_]+")
TEST_SUFFIXES = ("Tests", "Test", "Specs", "Testing", "Benchmarks")


class AdmissionError(RuntimeError):
    pass


def terms(text):
    return sorted({t.lower() for t in TERM_RE.findall(text) if len(t) >= 3})


def is_test_path(path):
    dirs = PurePosixPath(path).parts[:-1]
    return any(d.endswith(TEST_SUFFIXES) or d.lower() in ("tests", "test") for d in dirs)


def is_production(path):
    return path.endswith(".cs") and not is_test_path(path)


def _frac(value):
    return Fraction(str(value))


def admit(text, change_files, production_files, files_containing, df_max=0.03, min_sites=4,
          max_recall=0.60):
    sites = sorted({f for f in change_files if is_production(f)})
    prod = {f for f in production_files if is_production(f)}
    if not prod:
        raise AdmissionError("the base tree has no production files")
    df_cap, recall_cap = _frac(df_max), _frac(max_recall)
    rows, best = [], None
    for term in terms(text):
        holders = set(files_containing(term))
        df = Fraction(len(holders & prod), len(prod))
        recall = Fraction(len(holders & set(sites)), len(sites)) if sites else Fraction(0)
        excluded = df > df_cap
        rows.append({"term": term, "df": round(float(df), 6), "recall": round(float(recall), 6),
                     "excluded": excluded, "_df": df, "_recall": recall, "_holders": holders})
        if not excluded:
            key = (-recall, df, term)
            if best is None or key < best[0]:
                best = (key, rows[-1])
    best_row = best[1] if best else None
    best_recall = best_row["_recall"] if best_row else Fraction(0)
    reasons = []
    if len(sites) < min_sites:
        reasons.append(f"fewer than {min_sites} production change-site files ({len(sites)})")
    if best_recall > recall_cap:
        reasons.append(f"best single-term recall {float(best_recall):.3f} above {float(recall_cap):.2f} "
                       f"(term {best_row['term']!r})")
    graph_only = [s for s in sites if not best_row or s not in best_row["_holders"]]
    for r in rows:
        for k in ("_df", "_recall", "_holders"):
            r.pop(k)
    return {"admitted": not reasons, "reasons": reasons, "sites": sites,
            "production_files": len(prod), "df_max": df_max, "min_sites": min_sites,
            "max_recall": max_recall, "terms": rows,
            "best_term": best_row["term"] if best_row else None,
            "best_recall": round(float(best_recall), 6), "graph_only": graph_only}


def _git(repo, *args):
    p = subprocess.run(["git", "-C", str(repo), *args], capture_output=True)
    if p.returncode not in (0, 1) or (p.returncode == 1 and args[0] != "grep"):
        raise AdmissionError(f"git {' '.join(args[:3])}: {p.stderr.decode(errors='replace').strip()}")
    return p.stdout


class GitTree:
    """Production files and term holders of one commit of a local history source."""

    def __init__(self, history, base):
        self.history, self.base = history, base
        out = _git(history, "ls-tree", "-r", "-z", "--name-only", base)
        self.production_files = {p for p in out.decode().split("\0") if p and is_production(p)}
        self._cache = {}

    def files_containing(self, term):
        if term not in self._cache:
            out = _git(self.history, "grep", "-l", "-z", "-i", "-F", "-e", term, self.base, "--", "*.cs")
            prefix = self.base + ":"
            self._cache[term] = {p[len(prefix):] if p.startswith(prefix) else p
                                 for p in out.decode().split("\0") if p}
        return self._cache[term]


def change_sites(history, fix):
    """The fix's production change sites against its only parent."""
    parents = _git(history, "rev-list", "--parents", "-n", "1", fix).decode().split()[1:]
    if len(parents) != 1:
        raise AdmissionError(f"{fix}: expected one parent, found {len(parents)}")
    parent = parents[0]
    names = _git(history, "diff", "--name-only", "-z", "--no-renames", parent, fix).decode().split("\0")
    names = sorted(n for n in names if n)
    files = [n for n in names if is_production(n)]
    tests = [n for n in names if n.endswith(".cs") and is_test_path(n)]
    specs = [f":(literal){f}" for f in files]
    u0 = _git(history, "diff", "--no-renames", "--unified=0", parent, fix, "--", *specs).decode() if files else ""
    full = _git(history, "diff", "--no-renames", parent, fix, "--", *specs).decode() if files else ""
    hunks = coverage.parse_u0(u0)
    return {"parent": parent, "files": files, "test_files": tests,
            "hunks": {f: hunks.get(f, []) for f in files}, "diff_u0": u0, "diff_full": full}
