"""Sealed agent-outcome tickets and their change-site truth.

Only the `## Ticket` section of a ticket file is ever shown to a lane, to admission and to the
judge; the metadata above it (upstream issue, fix and base) would point a model at the answer.
"""

import json
import re
from pathlib import Path

TRUTH_SCHEMA = "agent-outcome-truth/1"
TRUTH_KEYS = ("schema", "id", "repo", "issue", "fix", "base", "files", "hunks", "graph_only",
              "best_term", "best_term_recall", "excluded_test_files")
SHA_RE = re.compile(r"^[0-9a-f]{40}$")
UPSTREAM_RE = re.compile(r"^- Upstream: (\S+) issue #(\d+), fixed by ([0-9a-f]{40})\s*$", re.M)
BASE_RE = re.compile(r"^- Base: ([0-9a-f]{40})\s*$", re.M)
TITLE_RE = re.compile(r"^# (\S+)\s*$", re.M)


class TicketError(ValueError):
    pass


def ticket_text(path):
    lines = Path(path).read_text(encoding="utf-8").splitlines()
    try:
        start = lines.index("## Ticket") + 1
    except ValueError:
        raise TicketError(f"{path}: no '## Ticket' section") from None
    body = []
    for line in lines[start:]:
        if line.startswith("## ") or line.startswith("# "):
            break
        body.append(line)
    text = "\n".join(body).strip("\n")
    if not text.strip():
        raise TicketError(f"{path}: the ticket section is empty")
    return text


def ticket_meta(path):
    text = Path(path).read_text(encoding="utf-8")
    title, up, base = TITLE_RE.search(text), UPSTREAM_RE.search(text), BASE_RE.search(text)
    if not (title and up and base):
        raise TicketError(f"{path}: title, upstream or base line missing")
    return {"id": title.group(1), "repo": up.group(1), "issue": int(up.group(2)),
            "fix": up.group(3), "base": base.group(1)}


def validate_truth(t, where="truth"):
    if not isinstance(t, dict):
        raise TicketError(f"{where}: not an object")
    missing = [k for k in TRUTH_KEYS if k not in t]
    if missing:
        raise TicketError(f"{where}: missing keys {missing}")
    if t["schema"] != TRUTH_SCHEMA:
        raise TicketError(f"{where}: schema {t['schema']!r}")
    for k in ("fix", "base"):
        if not isinstance(t[k], str) or not SHA_RE.match(t[k]):
            raise TicketError(f"{where}: {k} is not a full sha")
    files = t["files"]
    if not files or files != sorted(set(files)):
        raise TicketError(f"{where}: files must be non-empty, sorted and unique")
    if set(t["hunks"]) - set(files):
        raise TicketError(f"{where}: hunks name a file outside files")
    for f, hs in t["hunks"].items():
        for h in hs:
            if not (isinstance(h, list) and len(h) == 2 and all(isinstance(x, int) and x >= 0 for x in h)):
                raise TicketError(f"{where}: bad hunk {h!r} in {f}")
    if set(t["graph_only"]) - set(files):
        raise TicketError(f"{where}: graph_only is not a subset of files")
    return t


def load_truth(path):
    try:
        t = json.loads(Path(path).read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise TicketError(f"{path}: {e}") from None
    return validate_truth(t, str(path))
