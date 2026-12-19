"""Blind grading packets, verdict validation and unblinding.

Per ticket, the judge sees the published judge prompt, the ticket text, the reference fix and
each lane's final diff under an opaque label. Lane notes, final messages, arm names and lane
ids never enter a packet; labels are assigned after a shuffle seeded by the registered seed and
the ticket, and the label key stays outside the packet until every verdict is in.

A round can register two texts of its own: the judge's system prompt, and a reply block that
closes every packet. A judge session has no tools, so an output that holds tool-call markup is
invalid as a whole, even when it also holds verdict lines.
"""

import dataclasses
import random
import re
from pathlib import Path

from lanes import tickets as ticket_files

VERDICTS = ("correct", "partial", "wrong")
LINE_RE = re.compile(r"^(L\d\d):\s*(\S+)\s+(?:—|-)\s*(.*)$")
LABEL_LINE_RE = re.compile(r"^(L\d\d):")
HINT_RE = re.compile(r"\bdevscout\b", re.I)
MARKUP_RE = re.compile(r"</?(?:antml:)?(?:function_calls|function_results|invoke|parameter|tool_use|tool_call|"
                       r"tool_result)(?=[\s>])")


class JudgeError(RuntimeError):
    pass


@dataclasses.dataclass(frozen=True)
class JudgeTexts:
    system: str
    reply: str

    @property
    def block(self):
        return f"\n{self.reply}\n"


def load_texts(folder, settings):
    """The round's two judge texts, or None for a round that registered neither."""
    names = settings.get("system_text"), settings.get("reply_text")
    if names == (None, None):
        return None
    out = []
    for name in names:
        path = Path(folder) / str(name)
        if not name or Path(name).name != name or path.is_symlink() or not path.is_file():
            raise JudgeError(f"judge text {name!r} is missing from the round")
        out.append(path.read_text(encoding="utf-8").strip())
        if not out[-1]:
            raise JudgeError(f"judge text {name!r} is empty")
    return JudgeTexts(*out)


def has_markup(text):
    return MARKUP_RE.search(text or "") is not None


def _fenced(body, info="diff"):
    longest = max((len(m) for m in re.findall(r"`+", body)), default=0)
    fence = "`" * max(3, longest + 1)
    text = body if body.endswith("\n") else body + "\n"
    return f"{fence}{info}\n{text}{fence}"


def judged_lanes(diffs, ticket):
    return sorted(l for l in diffs if l.startswith(ticket + "-") and not l.endswith("-void"))


def build_packets(tickets, diffs, judge_prompt, seed, reply=""):
    """-> ({ticket: packet text}, {ticket: {label: lane id}}). `reply` closes every packet."""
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
        if reply:
            parts += ["", reply.strip("\n")]
        packets[g] = "\n".join(parts) + "\n"
        keys[g] = key
    return packets, keys


def round_packets(prereg, records, lanes_root, shared_dir, reply=""):
    """The packets of a finished round, from its records and the retained diff of each lane's last
    attempt. A void lane and a lane with a classifier error are left out."""
    shared, diffs = Path(shared_dir), {}
    for lane, row in records.items():
        if row["arm"] == "void" or row["integrity"].get("classifier_error"):
            continue
        diff = Path(lanes_root) / lane / f"attempt-{row['attempts'][-1]['n']}" / "diff.patch"
        diffs[lane] = diff.read_text(encoding="utf-8")
    tickets = {g: {"text": ticket_files.ticket_text(shared / f"{g}-ticket.md"),
                   "fix_diff": (shared / f"{g}-fix.diff").read_text(encoding="utf-8")} for g in prereg["tickets"]}
    return build_packets(tickets, diffs, (shared / "prompts" / "judge.md").read_text(encoding="utf-8"),
                         prereg["shuffle_seed"], reply=reply)


def validate(output_text, labels):
    """-> (verdicts {label: {verdict, reason}}, problems); verdicts are usable only with no problems."""
    verdicts, problems = {}, ["tool-call markup in the output"] if has_markup(output_text) else []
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
