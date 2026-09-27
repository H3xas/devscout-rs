"""Blind grading packets, verdict validation and unblinding.

Per ticket, the judge sees the published judge prompt, the ticket text, the reference fix and
each lane's final diff under an opaque label. Lane notes, final messages, arm names and lane
ids never enter a packet; labels are assigned after a shuffle seeded by the registered seed and
the ticket, and the label key stays outside the packet until every verdict is in.
"""

import random
import re

VERDICTS = ("correct", "partial", "wrong")
LINE_RE = re.compile(r"^(L\d\d):\s*(\S+)\s+(?:—|-)\s*(.*)$")
LABEL_LINE_RE = re.compile(r"^(L\d\d):")
HINT_RE = re.compile(r"\bdevscout\b", re.I)


class JudgeError(RuntimeError):
    pass


def _fenced(body, info="diff"):
    longest = max((len(m) for m in re.findall(r"`+", body)), default=0)
    fence = "`" * max(3, longest + 1)
    text = body if body.endswith("\n") else body + "\n"
    return f"{fence}{info}\n{text}{fence}"


def judged_lanes(diffs, ticket):
    return sorted(l for l in diffs if l.startswith(ticket + "-") and not l.endswith("-void"))


def build_packets(tickets, diffs, judge_prompt, seed):
    """-> ({ticket: packet text}, {ticket: {label: lane id}})."""
    packets, keys = {}, {}
    for g in sorted(tickets):
        lanes = judged_lanes(diffs, g)
        random.Random(f"{seed}:{g}").shuffle(lanes)
        key = {f"L{i:02d}": lane for i, lane in enumerate(lanes, start=1)}
        parts = [judge_prompt.rstrip("\n"), "", "## Ticket", "", tickets[g]["text"].strip("\n"), "",
                 "## Reference fix", "", _fenced(tickets[g]["fix_diff"])]
        for label in sorted(key):
            diff = diffs[key[label]]
            parts += ["", f"## Candidate {label}", "",
                      _fenced(diff) if diff.strip() else "(empty diff)"]
        packets[g] = "\n".join(parts) + "\n"
        keys[g] = key
    return packets, keys


def validate(output_text, labels):
    """-> (verdicts {label: {verdict, reason}}, problems); verdicts are usable only with no problems."""
    verdicts, problems = {}, []
    for raw in output_text.splitlines():
        line = raw.strip()
        if line[:2] in ("- ", "* "):
            line = line[2:].strip()
        if not LABEL_LINE_RE.match(line):
            continue
        m = LINE_RE.match(line)
        label = LABEL_LINE_RE.match(line).group(1)
        if not m or m.group(2) not in VERDICTS or not m.group(3).strip():
            problems.append(f"{label}: malformed verdict line: {line}")
            continue
        if label not in labels:
            problems.append(f"{label}: unknown label")
            continue
        if label in verdicts:
            problems.append(f"{label}: given twice")
            continue
        verdicts[label] = {"verdict": m.group(2), "reason": m.group(3).strip()}
    problems += [f"{l}: no verdict" for l in sorted(set(labels) - set(verdicts))]
    return verdicts, problems


def unblind(keys, verdicts, attempts):
    out = {}
    for g, key in sorted(keys.items()):
        for label, lane in sorted(key.items()):
            v = verdicts.get(g, {}).get(label)
            if v is None:
                raise JudgeError(f"{g} {label}: no verdict; unblinding waits for every verdict")
            out[lane] = {"verdict": v["verdict"], "reason": v["reason"], "label": label,
                         "attempt": attempts[g]}
    return out


def arm_hints(diff_text):
    """Occurrences of the index tool's name in a diff: a way the judge could infer the arm."""
    return len(HINT_RE.findall(diff_text))
