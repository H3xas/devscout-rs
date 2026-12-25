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
from dataclasses import dataclass, field
from pathlib import Path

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




class PeerAnswerError(ValueError):
    pass


@dataclass
class PeerAnswer:
    locations: list = field(default_factory=list)
    observations: set = field(default_factory=set)

    def add(self, root, path, line, reason):
        if not isinstance(path, str) or not path or "\\" in path or "\0" in path:
            raise PeerAnswerError("answer row has no usable file")
        base = Path(root).resolve()
        name = path.removeprefix("{root}/")
        candidate = Path(name)
        if ".." in candidate.parts:
            raise PeerAnswerError("answer path escapes the clone")
        candidate = base / candidate
        try:
            candidate.resolve().relative_to(base)
            relative = candidate.relative_to(base).as_posix()
        except (ValueError, RuntimeError) as error:
            raise PeerAnswerError("answer path escapes the clone") from error
        if relative == ".":
            raise PeerAnswerError("answer path names the clone directory")
        self.locations.append({"file": relative, "line": line if type(line) is int and line > 0 else None,
                               "reason": reason if isinstance(reason, str) and reason.strip() else None})

    def grades(self):
        return ({row["file"] for row in self.locations}, len(self.locations),
                bool(self.locations) and all(row["line"] and row["reason"] for row in self.locations))


def object_list(payload, key):
    rows = payload.get(key)
    if not isinstance(rows, list) or not all(isinstance(row, dict) for row in rows):
        raise PeerAnswerError(f"invalid {key} rows")
    return rows


def crg(kind, results, root, calls):
    field_name = "impacted_nodes" if kind == "impact" else "results"
    if not isinstance(results, list) or len(results) != len(calls) or not results:
        raise PeerAnswerError("missing or extra MCP answer")
    answer = PeerAnswer()
    for entry, call in zip(results, calls):
        if not isinstance(entry, (tuple, list)) or len(entry) != 2 or entry[0] != call["tool"]:
            raise PeerAnswerError("MCP answer tool differs from the registered call")
        try:
            data = json.loads(entry[1])
        except (ValueError, TypeError) as error:
            raise PeerAnswerError("invalid MCP answer JSON") from error
        if not isinstance(data, dict):
            raise PeerAnswerError("invalid MCP answer structure")
        status = data.get("status")
        if status in ("ambiguous", "not_found") and kind == "references":
            if data.get(field_name):
                raise PeerAnswerError("non-answer carries result rows")
            if status == "ambiguous":
                object_list(data, "candidates")
                answer.observations.add("ambiguous target")
            else:
                answer.observations.add("target not found")
            continue
        if status != "ok":
            raise PeerAnswerError("MCP tool reported an error")
        if kind == "references" and (data.get("pattern") != call["arguments"]["pattern"]
                                     or data.get("target") != call["arguments"]["target"]):
            raise PeerAnswerError("graph answer differs from the registered selector")
        if data.get("truncated") is True or any(
                type(data.get(key)) is int and data[key] > 0 for key in ("results_omitted", "nodes_omitted")):
            answer.observations.add("truncated")
        edges = object_list(data, "edges") if kind == "references" and "edges" in data else []
        reasons = {e["source"]: e.get("kind") for e in edges if isinstance(e.get("source"), str)}
        for row in object_list(data, field_name):
            name = row.get("qualified_name")
            edge_reason = reasons.get(name) if isinstance(name, str) else None
            reason = row.get("reason") or row.get("signature") or edge_reason
            answer.add(root, row.get("file_path"), row.get("line_start"), reason)
    return answer


def ripwire(kind, text, root, calls, log):
    from xml.etree import ElementTree

    class NoDoctype(ElementTree.TreeBuilder):
        def doctype(self, name, pubid, system):
            raise PeerAnswerError("XML declarations of external or custom entities are forbidden")

    if len(calls) != 1 or len(log) != 1 or log[0].get("argv") != calls[0]["argv"]:
        raise PeerAnswerError("CLI invocation differs from the registered call")
    rc = log[0].get("rc")
    expected = {"locate": ("grep", "grep"), "references": ("uses", "uses"),
                "impact": ("query", "graph-query"), "e2e-retrieval": ("ctx", "for")}
    tag, schema = expected[kind]
    if rc not in (0, 1) or (rc == 1 and not text.strip()):
        raise PeerAnswerError(f"CLI exit {rc}")
    try:
        doc = ElementTree.fromstring(text, parser=ElementTree.XMLParser(target=NoDoctype()))
    except (ElementTree.ParseError, ValueError) as error:
        raise PeerAnswerError(f"invalid CLI XML after exit {rc}") from error
    if doc.tag != tag or doc.get("schema") != f"ripwire.{schema}/v1":
        raise PeerAnswerError("unexpected CLI answer schema")
    selector = calls[0]["argv"][-1]
    if tag in ("uses", "query") and any(row.tag != ("u" if tag == "uses" else "s") for row in doc):
        raise PeerAnswerError("unexpected CLI graph answer rows")
    if tag == "uses" and doc.get("of") != selector.removeprefix("--uses="):
        raise PeerAnswerError("CLI answer identifies a different selector")
    if doc.get("found") == "0":
        if tag != "uses" or rc != 1 or len(doc) or doc.get("count", "0") != "0":
            raise PeerAnswerError("contradictory CLI empty answer")
        return PeerAnswer(observations={"selector not found"})
    if rc != 0:
        raise PeerAnswerError(f"CLI exit {rc}")

    answer = PeerAnswer()
    if any(node.get("capped") == "1" or node.get("hits_capped") == "1"
           for node in [doc, *doc.findall("./sigs"), *doc.findall("./tail")]):
        answer.observations.add("truncated")
    if doc.get("counts_floor") == "1":
        answer.observations.add("counts are a floor")
    if doc.get("graph_ambiguous", "0") != "0":
        answer.observations.add("graph ambiguity")
    if doc.get("graph_unresolved", "0") != "0":
        answer.observations.add("unresolved graph edges")
    if doc.get("regex_lines_skipped", "0") != "0":
        answer.observations.add("regex skipped lines")
    if tag == "grep":
        for group in doc.findall("./f") + doc.findall("./unindexed/f"):
            for hit in group.findall("./hit"):
                answer.add(root, group.get("p"), positive_line(hit.get("l")), hit.get("in") or hit.text)
    elif tag == "ctx":
        if doc.find("./sigs") is None:
            raise PeerAnswerError("retrieval answer lacks its signature rows")
        for row in doc.findall("./sigs/d"):
            answer.add(root, row.get("p"), positive_line(row.get("l")), row.text)
    else:
        for row in doc.findall("./u" if tag == "uses" else "./s"):
            path, _, line = row.get("p", "").rpartition(":")
            if not positive_line(line):
                raise PeerAnswerError("CLI graph row has no file and line")
            answer.add(root, path, positive_line(line), row.get("role"))
    return answer


def positive_line(value):
    return int(value) if value and re.fullmatch(r"[0-9]{1,9}", value) else None


CLI = {"devscout": devscout, "rg": rg, "astgrep": astgrep}
MCP = {"serena": serena, "codeindex": codeindex, "vector": vector}
