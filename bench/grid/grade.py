"""Band grading for the eight scorecard tasks, text truth and oracle truth.

Text rules are the registered 2026-08 / 0.7.0 / 0.8.0 rules, ported unchanged:
- references: core = files naming the symbol as a whole word minus its declaring file;
  `correct` at recall >= 0.75 with at most 2 files outside core, declaring file and admissible
  set; `partial` at recall >= 0.40; else `wrong`. precision = |files in core| / |files|.
- impact: graded set = the seed's hop-1 dependents; `correct` needs recall 1.0 with rows
  within 5x the graded set, `partial` recall >= 0.5.
- locate / e2e-retrieval: `correct` names the primary file, `partial` names a credited file
  (registered per task, compared by full path), else `wrong`.
- an output byte-identical (sha256) to a registered earlier stream carries that cell's grade.

Oracle grades use the same bands. The references core and the impact graded set come from
`oracle.json`; the admissible set is the text truth set, so a file either truth set holds is
never counted outside, and oracle precision counts files in core or admissible.
"""

from fractions import Fraction

REF_CORRECT = Fraction(3, 4)
REF_PARTIAL = Fraction(2, 5)
REF_OUTSIDE_MAX = 2
IMPACT_PARTIAL = Fraction(1, 2)
IMPACT_CAP = 5


def _ratio(num, den):
    return None if den == 0 else round(num / den, 6)


def references(files, core, declaring=(), admissible=()):
    files, core = set(files), set(core)
    if not core:
        raise ValueError("references: empty core set")
    hit = files & core
    ok = core | set(admissible)
    outside = sorted(files - core - set(declaring) - set(admissible))
    rec = Fraction(len(hit), len(core))
    if rec >= REF_CORRECT and len(outside) <= REF_OUTSIDE_MAX:
        grade = "correct"
    elif rec >= REF_PARTIAL:
        grade = "partial"
    else:
        grade = "wrong"
    return {"grade": grade, "recall": _ratio(len(hit), len(core)),
            "precision": _ratio(len(files & ok), len(files)) if files else 0.0,
            "files": len(files), "outside": outside}


def impact(files, rows, graded, admissible=()):
    files, graded = set(files), set(graded)
    if not graded:
        raise ValueError("impact: empty graded set")
    hit = files & graded
    cap = IMPACT_CAP * len(graded)
    rec = Fraction(len(hit), len(graded))
    if rec == 1 and rows <= cap:
        grade = "correct"
    elif rec >= IMPACT_PARTIAL:
        grade = "partial"
    else:
        grade = "wrong"
    ok = graded | set(admissible)
    return {"grade": grade, "recall": _ratio(len(hit), len(graded)),
            "precision": _ratio(len(files & ok), len(files)) if files else 0.0,
            "files": len(files), "rows": rows, "cap": cap}


def locate(files, primary, credited=()):
    files = set(files)
    if primary in files:
        grade = "correct"
    elif files & set(credited):
        grade = "partial"
    else:
        grade = "wrong"
    return {"grade": grade, "recall": None, "precision": None, "files": len(files)}


def hop_recall(files, hop):
    hop = set(hop)
    return _ratio(len(set(files) & hop), len(hop)) if hop else None


def carried_grade(stream_sha256, carried):
    """-> the registered grade when the stream is byte-identical to a registered one."""
    entry = carried.get(stream_sha256) if carried else None
    return entry
