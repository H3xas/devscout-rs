"""Change-site coverage of a lane's final diff.

Hunks are compared on pre-image line ranges from `git diff --unified=0` against the ticket
base. A range of `count > 0` lines starting at `start` covers `[start, start + count - 1]`. A
pure insertion (`count == 0`) after old line `s` has no pre-image line of its own, so it counts
as the boundary between its two neighbouring lines, `[s, s + 1]`. A truth hunk is covered when a
lane hunk in the same file overlaps it; the file-level share is the headline and the hunk
share is printed beside it.
"""

import re
import statistics

HUNK_RE = re.compile(r"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@")


def _unquote(path):
    """Undo git's C-style quoting of a path with unusual bytes."""
    if not (len(path) >= 2 and path[0] == '"' and path[-1] == '"'):
        return path
    body, out, i = path[1:-1], bytearray(), 0
    simple = {"n": b"\n", "t": b"\t", '"': b'"', "\\": b"\\", "a": b"\a", "b": b"\b",
              "f": b"\f", "r": b"\r", "v": b"\v"}
    while i < len(body):
        c = body[i]
        if c == "\\" and i + 1 < len(body):
            n = body[i + 1]
            if n in simple:
                out += simple[n]
                i += 2
                continue
            if re.match(r"[0-7]{3}", body[i + 1:i + 4]):
                out.append(int(body[i + 1:i + 4], 8))
                i += 4
                continue
        out += c.encode("utf-8")
        i += 1
    return out.decode("utf-8", errors="replace")


def _strip_side(path, side):
    path = _unquote(path.rstrip("\t"))
    return path[2:] if path.startswith(side + "/") else path


def parse_u0(diff_text):
    """-> {path: [[old_start, old_count], ...]} for every file the diff touches."""
    files, cur, old_path = {}, None, None
    for line in diff_text.splitlines():
        if line.startswith("diff --git "):
            rest = line[len("diff --git "):]
            if rest.endswith('"'):
                cut = rest.rfind(' "b/')
            else:
                cut = rest.rfind(" b/")
            cur = _strip_side(rest[cut + 1:], "b") if cut >= 0 else None
            old_path = None
            if cur is not None:
                files.setdefault(cur, [])
            continue
        if line.startswith("rename to "):
            new = _unquote(line[len("rename to "):])
            if cur is not None and cur != new and not files.get(cur):
                files.pop(cur, None)
            cur = new
            files.setdefault(cur, [])
            continue
        if line.startswith("--- "):
            p = line[4:]
            old_path = None if p == "/dev/null" else _strip_side(p, "a")
            continue
        if line.startswith("+++ "):
            p = line[4:]
            new = old_path if p == "/dev/null" else _strip_side(p, "b")
            if new is not None and new != cur:
                if cur is not None and not files.get(cur):
                    files.pop(cur, None)
                cur = new
                files.setdefault(cur, [])
            continue
        m = HUNK_RE.match(line)
        if m and cur is not None:
            start = int(m.group(1))
            count = 1 if m.group(2) is None else int(m.group(2))
            files[cur].append([start, count])
    return files


def interval(hunk):
    start, count = hunk
    return (start, start + count - 1) if count > 0 else (start, start + 1)


def _overlap(a, b):
    return a[0] <= b[1] and b[0] <= a[1]


def hunk_coverage(truth_hunks, lane_hunks):
    total = covered = 0
    for path, hunks in truth_hunks.items():
        lane = [interval(h) for h in lane_hunks.get(path, [])]
        for h in hunks:
            total += 1
            t = interval(h)
            if any(_overlap(t, l) for l in lane):
                covered += 1
    return None if total == 0 else covered / total


def file_coverage(truth_files, touched):
    truth = set(truth_files)
    return len(truth & set(touched)) / len(truth) if truth else None


def subset_coverage(subset, touched):
    return file_coverage(subset, touched) if subset else None


def _clean_named(p):
    p = p.strip().replace("\\", "/")
    while p.startswith("./"):
        p = p[2:]
    return p


def void_coverage(truth_files, named):
    names = [n for n in (_clean_named(p) for p in named) if n]
    if not truth_files:
        return None
    hit = [s for s in truth_files if any(s == n or s.endswith("/" + n) for n in names)]
    return len(hit) / len(truth_files)


def summarize(values):
    vals = [v for v in values if v is not None]
    if not vals:
        return {"median": None, "min": None, "max": None, "n": 0}
    return {"median": statistics.median(vals), "min": min(vals), "max": max(vals), "n": len(vals)}


def paired_differences(index_by_ticket, none_by_ticket):
    """-> {ticket: median(index) - median(none)} for tickets both arms measured."""
    out = {}
    for t in sorted(set(index_by_ticket) & set(none_by_ticket)):
        a, b = summarize(index_by_ticket[t])["median"], summarize(none_by_ticket[t])["median"]
        if a is not None and b is not None:
            out[t] = a - b
    return out
