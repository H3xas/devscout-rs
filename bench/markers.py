"""Generated sections inside a hand-written Markdown document.

A section is the lines between `<!-- generated:<name> -->` and `<!-- /generated -->`.
Generators own those bodies; everything outside the markers stays hand-written. `check`
regenerates nothing itself: callers pass the bodies they would write, and any byte
difference, or a marker that is missing, is reported so a hand edit cannot pass.
"""

import re

BEGIN_RE = re.compile(r"^<!-- generated:([A-Za-z0-9_.-]+) -->$")
END = "<!-- /generated -->"


class MarkerError(ValueError):
    pass


def _spans(text):
    """-> {name: (body_start, body_end)} as character offsets into `text`."""
    spans = {}
    open_name, open_at, pos = None, 0, 0
    for line in text.splitlines(keepends=True):
        bare = line.rstrip("\n")
        m = BEGIN_RE.match(bare)
        if m:
            if open_name is not None:
                raise MarkerError(f"section {m.group(1)!r} opens inside {open_name!r}")
            if m.group(1) in spans:
                raise MarkerError(f"section {m.group(1)!r} appears twice")
            open_name, open_at = m.group(1), pos + len(line)
        elif bare == END:
            if open_name is None:
                raise MarkerError("a section end has no start")
            spans[open_name] = (open_at, pos)
            open_name = None
        pos += len(line)
    if open_name is not None:
        raise MarkerError(f"section {open_name!r} is never closed")
    return spans


def sections(text):
    return {name: text[a:b] for name, (a, b) in _spans(text).items()}


def _norm(body):
    return body if body.endswith("\n") or body == "" else body + "\n"


def replace(text, bodies):
    spans = _spans(text)
    missing = sorted(set(bodies) - set(spans))
    if missing:
        raise MarkerError("no marker for section(s): " + ", ".join(missing))
    out, last = [], 0
    for name, (a, b) in sorted(spans.items(), key=lambda kv: kv[1][0]):
        out.append(text[last:a])
        out.append(_norm(bodies[name]) if name in bodies else text[a:b])
        last = b
    out.append(text[last:])
    return "".join(out)


def check(text, bodies):
    """-> one problem line per section that is missing or differs; empty when all match."""
    try:
        found = sections(text)
    except MarkerError as e:
        return [f"markers: {e}"]
    problems = []
    for name in sorted(bodies):
        if name not in found:
            problems.append(f"{name}: marker missing")
        elif found[name] != _norm(bodies[name]):
            problems.append(f"{name}: differs from the regenerated text")
    return problems
