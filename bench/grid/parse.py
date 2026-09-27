"""Parsers from one cell's stored output to (file set, rows, reach).

Paths come back corpus-relative. Reach follows the methodology: a row reaches when it carries
a repository-relative path, a 1-based line on that path and a reason token; one row that does
not reach fails the cell. A tool whose own documentation says its line numbers are 0-based
does not carry a 1-based line, so its rows do not reach.

CLI arms parse their stdout (the devscout, rg and ast-grep parsers are the earlier rounds'
rules, ported). MCP arms parse the list of tool results of the cell's final answering calls,
`[(tool, text), ...]`. repomap parses the map text.
"""

import json
import re

PREFIX = "bench/corpora/csharp/"
SEP = "----\n"


def strip(p):
    p = p[len(PREFIX):] if p.startswith(PREFIX) else p
    return p[2:] if p.startswith("./") else p


# ---- CLI arms ------------------------------------------------------------------

def rg(kind, text):
    if kind == "impact":
        parts = text.split(SEP)
        if len(parts) != 4:
            raise ValueError(f"rg impact chain: expected 4 parts, got {len(parts)}")
        fs = {strip(line) for line in parts[3].splitlines() if line}
        return fs, len(fs), False
    rows = [line for line in text.splitlines() if line]
    m = [re.match(r"^(\S+?\.\w+):(\d+):", line) for line in rows]
    if rows and all(m):
        return {strip(x.group(1)) for x in m}, len(rows), True
    return {strip(line) for line in rows}, len(rows), False


def astgrep(kind, text):
    hits = re.findall(r"┌─ (\S+?):(\d+):\d+", text)
    return {strip(h[0]) for h in hits}, len(hits), bool(hits)


def devscout(kind, text):
    if kind == "references":
        d = json.loads(text)
        fs = {s["file"] for s in d.get("sites", [])}
        reach, n = True, 0
        for v in d.get("inbound", {}).values():
            for r in v["rows"]:
                n += 1
                fs.add(r["file"])
                reach &= isinstance(r.get("line"), int) and r["line"] >= 1 and bool(r.get("source") or r.get("why"))
        return fs, n, reach
    if kind == "impact":
        d = json.loads(text)
        fs = set(d.get("seedFiles", [])) | {r["file"] for r in d["rows"]}
        reach = all(isinstance(r.get("line"), int) for r in d["rows"])
        return fs, len(d["rows"]) + len(d.get("seedFiles", [])), reach
    fs, rows, reach = set(), 0, True
    for line in text.splitlines():
        m = re.match(r"^(\S+?\.\w+):(\d+)(?:  |: )", line)
        if m:
            rows += 1
            fs.add(m.group(1))
            continue
        m = re.match(r"^(\S+?\.\w+): ", line)
        if m:
            rows += 1
            fs.add(m.group(1))
            reach = False
    return fs, rows, reach


# ---- MCP arms ------------------------------------------------------------------

def _json(text):
    try:
        return json.loads(text)
    except ValueError:
        return None


def serena(kind, results):
    """Rows: one per matched line or referencing entry. Lines are 0-based per the tool's own
    documentation of search_for_pattern, and the same numbering appears in reference snippets."""
    fs, rows = set(), 0
    for tool, text in results:
        d = _json(text)
        if tool == "search_for_pattern" and isinstance(d, dict):
            for f, lines in d.items():
                fs.add(strip(f))
                rows += len(lines)
        elif tool == "find_referencing_symbols" and isinstance(d, dict):
            for f, kinds in d.items():
                fs.add(strip(f))
                rows += sum(len(v) for v in kinds.values()) if isinstance(kinds, dict) else 1
        elif tool == "find_file" and isinstance(d, dict):
            for f in d.get("files", []):
                fs.add(strip(f))
                rows += 1
        elif tool == "find_symbol" and isinstance(d, list):
            for s in d:
                if s.get("relative_path"):
                    fs.add(strip(s["relative_path"]))
                    rows += 1
    return fs, rows, False


def codeindex(kind, results):
    fs, rows, reach = set(), 0, True
    for tool, text in results:
        d = _json(text)
        if not isinstance(d, dict):
            continue
        for r in d.get("results", []):
            rows += 1
            fs.add(strip(r.get("file", "")))
            reach &= isinstance(r.get("line"), int) and r["line"] >= 1 and bool(r.get("text"))
    return fs, rows, reach and rows > 0


LOCATION_RE = re.compile(r"^\s*Location: (.+?):(\d+)-(\d+)\s*$", re.M)


def vector(kind, results):
    """Rows are the numbered result blocks; each carries `Location: path:start-end` and a
    fenced snippet. Line numbers are 1-based in the tool's splitter output."""
    fs, rows, reach = set(), 0, True
    for tool, text in results:
        for m in LOCATION_RE.finditer(text):
            rows += 1
            fs.add(strip(m.group(1)))
            reach &= int(m.group(2)) >= 1
    return fs, rows, reach and rows > 0


def repomap(kind, text):
    """File entries are the lines of the map that are neither a `⋮` elision nor a `│` code line."""
    fs = set()
    for line in text.splitlines():
        if not line.strip() or line.startswith(("⋮", "│")):
            continue
        fs.add(strip(line.rstrip(":")))
    return fs, len(fs), False


CLI = {"devscout": devscout, "rg": rg, "astgrep": astgrep}
MCP = {"serena": serena, "codeindex": codeindex, "vector": vector}
