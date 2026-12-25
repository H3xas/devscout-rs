"""Per-release progress cards: one committed JSON per release, rendered to Markdown.

A card is `docs/benchmarks/progress/<version>.json`; its Markdown twin `<version>.md` is
generated whole from it, so `check` compares whole-file bytes and a hand edit cannot pass.

Card JSON (schema "progress-card/1"):

    {"schema": "progress-card/1",
     "version": "0.8.0",                      # x.y.z; must equal the file name
     "date": "YYYY-MM-DD",
     "tree": {"ref": "v0.8.0", "commit": "<sha>"},
     "sources": [{"id": "results", "title": "...", "path": "../results/<doc>.md"}],
     "lines": [                                # every id in LINE_IDS exactly once
        {"id": "graph.precise_precision",
         "label": "...",                       # optional; defaults to the registry label
         "status": "measured" | "carried" | "not_measured",
         "value": number | string | object | list | null,   # null only when not_measured
         "unit": "...",                        # optional, appended to the value
         "source": "<source id>",              # required unless not_measured
         "prediction": {"text": "...", "source": "<source id>",
                        "verdict": "HOLD" | "MISS" | "not registered"},   # optional
         "reason": "..."}],                    # required when not_measured
     "prior": [{"version": "0.7.0", "source": "<source id>",
                "values": {"<line id>": value}}]}   # releases before the card series

`measured` means measured for this card's release; `carried` means this release's value was
measured by an earlier run of the same tree and is cited from it. A line's delta is taken against
the most recent earlier release (by numeric semantic version) whose value for that line is known,
from another card's measured/carried line or from any card's `prior` entry. Two different values
for one (release, line) anywhere in the directory are an error, so a carried figure cannot drift.
"""

import json
import re
from decimal import Decimal
from pathlib import Path

import benchmark_publication as publication

SCHEMA = "progress-card/1"
GROUPS = ["graph correctness", "reach", "task answers", "agent outcome", "breadth"]
STATUSES = {"measured", "carried", "not_measured"}
VERDICTS = {"HOLD", "MISS", "not registered"}
REACH_RULE = Decimal("0.70")

_REGISTRY = [
    ("graph.precise_precision", "graph correctness", "Precise-tier precision (default lane)"),
    ("graph.precise_fp_wrong", "graph correctness", "Precise-tier wrong-target false positives"),
    ("graph.precise_fp_external", "graph correctness", "Precise-tier external-target false positives"),
    ("graph.precise_structural", "graph correctness", "Precise-tier structurally impossible edges"),
    ("reach.default_precise_ext_recall", "reach", "Precise+ext recall, default lane"),
    ("reach.enriched_precise_ext_recall", "reach", "Precise+ext recall, enriched lane"),
    ("answers.text_grading", "task answers", "Scorecard grades, text-search truth"),
    ("answers.oracle_grading", "task answers", "References and impact grades, compiler-oracle truth"),
    ("outcome.coverage", "agent outcome", "Change-site file coverage, median per arm"),
    ("outcome.cost", "agent outcome", "Context tokens summed over turns, median per arm"),
    ("breadth.dotnet_target_rows", "breadth", "Qualified .NET target rows"),
    ("breadth.languages", "breadth", "Languages indexed"),
]
LINE_IDS = [r[0] for r in _REGISTRY]
LINES = {lid: {"group": g, "label": label, "rule": REACH_RULE if g == "reach" else None}
         for lid, g, label in _REGISTRY}

VERSION_RE = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
DEFAULT_DIR = Path(__file__).resolve().parents[2] / "docs" / "benchmarks" / "progress"


class CardError(ValueError):
    pass


def semver(v):
    m = VERSION_RE.match(v) if isinstance(v, str) else None
    if not m:
        raise CardError(f"version {v!r} is not x.y.z")
    return tuple(int(x) for x in m.groups())


def _canon(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"))


def validate(c):
    """Raise CardError on the first structural problem of one card."""
    if not isinstance(c, dict) or c.get("schema") != SCHEMA:
        raise CardError(f"schema must be {SCHEMA!r}")
    ver = c.get("version")
    semver(ver)
    where = f"card {ver}"
    for key in ("date", "tree", "sources", "lines"):
        if key not in c:
            raise CardError(f"{where}: missing {key!r}")
    if not re.match(r"^\d{4}-\d{2}-\d{2}$", str(c["date"])):
        raise CardError(f"{where}: date must be YYYY-MM-DD")
    tree = c["tree"]
    if not isinstance(tree, dict) or not tree.get("ref") or not tree.get("commit"):
        raise CardError(f"{where}: tree needs ref and commit")
    ids = set()
    for s in c["sources"]:
        if not isinstance(s, dict) or not all(s.get(k) for k in ("id", "title", "path")):
            raise CardError(f"{where}: each source needs id, title and path")
        if s["id"] in ids:
            raise CardError(f"{where}: source {s['id']!r} appears twice")
        ids.add(s["id"])
    seen = set()
    for ln in c["lines"]:
        lid = ln.get("id") if isinstance(ln, dict) else None
        if lid not in LINES:
            raise CardError(f"{where}: unknown line {lid!r}")
        if lid in seen:
            raise CardError(f"{where}: line {lid!r} appears twice")
        seen.add(lid)
        if "group" in ln and ln["group"] != LINES[lid]["group"]:
            raise CardError(f"{where}: line {lid!r} belongs to group {LINES[lid]['group']!r}")
        status = ln.get("status")
        if status not in STATUSES:
            raise CardError(f"{where}: line {lid!r} status {status!r}")
        if status == "not_measured":
            if ln.get("value") is not None:
                raise CardError(f"{where}: line {lid!r} is not measured but carries a value")
            if not ln.get("reason"):
                raise CardError(f"{where}: line {lid!r} is not measured and gives no reason")
        else:
            if ln.get("value") is None:
                raise CardError(f"{where}: line {lid!r} is {status} but has no value")
            if ln.get("source") not in ids:
                raise CardError(f"{where}: line {lid!r} cites unknown source {ln.get('source')!r}")
        pred = ln.get("prediction")
        if pred is not None:
            if not isinstance(pred, dict) or not pred.get("text"):
                raise CardError(f"{where}: line {lid!r} prediction needs text")
            if pred.get("verdict") not in VERDICTS:
                raise CardError(f"{where}: line {lid!r} prediction verdict {pred.get('verdict')!r}")
            if pred.get("source") not in ids:
                raise CardError(f"{where}: line {lid!r} prediction cites unknown source {pred.get('source')!r}")
    missing = [lid for lid in LINE_IDS if lid not in seen]
    if missing:
        raise CardError(f"{where}: missing line(s) {', '.join(missing)}")
    for p in c.get("prior", []):
        if not isinstance(p, dict):
            raise CardError(f"{where}: prior entry must be an object")
        if semver(p.get("version")) >= semver(ver):
            raise CardError(f"{where}: prior entry {p.get('version')} is not earlier than the card")
        if p.get("source") not in ids:
            raise CardError(f"{where}: prior {p.get('version')} cites unknown source {p.get('source')!r}")
        for lid, v in (p.get("values") or {}).items():
            if lid not in LINES:
                raise CardError(f"{where}: prior {p['version']} names unknown line {lid!r}")
            if v is None:
                raise CardError(f"{where}: prior {p['version']} line {lid!r} has no value")
    return c


def known_values(cards):
    """-> {(version, line id): value} from every card line and prior entry; conflicts raise."""
    known, origin = {}, {}
    for c in cards:
        entries = [(c["version"], ln["id"], ln["value"], f"card {c['version']}")
                   for ln in c["lines"] if ln["status"] != "not_measured"]
        for p in c.get("prior", []):
            entries += [(p["version"], lid, v, f"card {c['version']} prior {p['version']}")
                        for lid, v in p["values"].items()]
        for ver, lid, v, where in entries:
            key = (ver, lid)
            if key in known and _canon(known[key]) != _canon(v):
                raise CardError(f"release {ver} line {lid}: {origin[key]} says {_canon(known[key])}, "
                                f"{where} says {_canon(v)}")
            known.setdefault(key, v)
            origin.setdefault(key, where)
    return known


def load_dir(d):
    d = Path(d)
    if not d.is_dir():
        raise CardError(f"{d}: not a directory")
    cards = []
    for p in sorted(d.glob("*.json")):
        try:
            c = json.loads(p.read_text(encoding="utf-8"))
        except json.JSONDecodeError as e:
            raise CardError(f"{p.name}: {e}") from None
        validate(c)
        if p.stem != c["version"]:
            raise CardError(f"{p.name}: file name does not match version {c['version']}")
        cards.append(c)
    if not cards:
        raise CardError(f"{d}: no <version>.json card found")
    cards.sort(key=lambda c: semver(c["version"]))
    known_values(cards)
    return cards


# ---------------------------------------------------------------- formatting

def _dec(x):
    return Decimal(repr(x)) if isinstance(x, float) else Decimal(x)


def _places(x):
    if isinstance(x, bool) or not isinstance(x, (int, float)):
        return 0
    exp = _dec(x).as_tuple().exponent
    return -exp if exp < 0 else 0


def _is_num(x):
    return isinstance(x, (int, float)) and not isinstance(x, bool)


def fmt_value(v):
    if isinstance(v, bool):
        return "yes" if v else "no"
    if _is_num(v):
        return repr(v) if isinstance(v, float) else str(v)
    if isinstance(v, str):
        return v
    if isinstance(v, list):
        return ", ".join(fmt_value(x) for x in v)
    if isinstance(v, dict):
        return "; ".join(f"{k}: {fmt_value(x)}" if not isinstance(x, dict) else f"{k}: {{{fmt_value(x)}}}"
                         for k, x in v.items())
    return str(v)


def num_delta(now, before):
    places = max(_places(now), _places(before))
    d = _dec(now) - _dec(before)
    q = Decimal(1).scaleb(-places)
    d = d.quantize(q)
    text = f"{d:f}"
    if d == 0:
        text = text.lstrip("-")
    return text if text.startswith("-") else "+" + text


def _flatten(v, prefix=""):
    if isinstance(v, dict):
        out = {}
        for k, x in v.items():
            out.update(_flatten(x, f"{prefix}{k}."))
        return out
    return {prefix[:-1]: v}


def delta(now, before):
    if _is_num(now) and _is_num(before):
        return num_delta(now, before)
    if isinstance(now, dict) and isinstance(before, dict):
        a, b = _flatten(now), _flatten(before)
        parts = []
        for k, x in a.items():
            if k not in b:
                parts.append(f"{k} new")
            elif _is_num(x) and _is_num(b[k]):
                parts.append(f"{k} {num_delta(x, b[k])}")
            elif _canon(x) != _canon(b[k]):
                parts.append(f"{k} changed from {fmt_value(b[k])}")
            else:
                parts.append(f"{k} unchanged")
        parts += [f"{k} dropped" for k in b if k not in a]
        return "; ".join(parts)
    if _canon(now) == _canon(before):
        return "unchanged"
    return f"changed from {fmt_value(before)}"


def earlier(known, version, lid):
    """-> (release, value) of the most recent release before `version` that knows `lid`."""
    mine = semver(version)
    best = None
    for (ver, l), v in known.items():
        if l == lid and semver(ver) < mine and (best is None or semver(ver) > semver(best[0])):
            best = (ver, v)
    return best


def _cell(text):
    return str(text).replace("\n", " ").replace("|", "\\|")


def render(cards, version):
    by_ver = {c["version"]: c for c in cards}
    c = by_ver[version]
    known = known_values(cards)
    src = {s["id"]: s for s in c["sources"]}
    lines = {ln["id"]: ln for ln in c["lines"]}

    def link(sid):
        s = src[sid]
        return f"[{s['title']}]({s['path']})"

    out = [f"# Progress card — devscout {version}", "",
           f"Generated by `python3 -m card render` from `{version}.json`. Keep manual edits in the publication metadata. "
           f"Tree `{c['tree']['ref']}` (`{c['tree']['commit']}`), card dated {c['date']}. Each delta "
           "is against the most recent earlier release that measured the line, named in the Against "
           "column.", ""]
    for group in GROUPS:
        out += [f"## {group[0].upper()}{group[1:]}", ""]
        rows = [lid for lid in LINE_IDS if LINES[lid]["group"] == group and lines[lid]["status"] != "not_measured"]
        if not rows:
            out += ["Every line of this group is listed under Not measured.", ""]
            continue
        out += ["| Line | Value | Delta | Against | Prediction | Source |", "| --- | --- | --- | --- | --- | --- |"]
        for lid in rows:
            ln = lines[lid]
            label = ln.get("label") or LINES[lid]["label"]
            value = fmt_value(ln["value"])
            if ln.get("unit"):
                value += f" {ln['unit']}"
            rule = LINES[lid]["rule"]
            if rule is not None and _is_num(ln["value"]):
                value += f" ({'meets' if _dec(ln['value']) >= rule else 'below'} {rule})"
            prev = earlier(known, version, lid)
            d, against = ("—", "no earlier measurement") if prev is None else (delta(ln["value"], prev[1]), prev[0])
            pred = ln.get("prediction")
            ptext = "—" if pred is None else f"{pred['text']} (registered in {link(pred['source'])}; {pred['verdict']})"
            stext = f"{ln['status']}: {link(ln['source'])}"
            out.append("| " + " | ".join(_cell(x) for x in (label, value, d, against, ptext, stext)) + " |")
        out.append("")
    out += ["## Not measured", ""]
    unmeasured = [lid for lid in LINE_IDS if lines[lid]["status"] == "not_measured"]
    if unmeasured:
        for lid in unmeasured:
            ln = lines[lid]
            out.append(f"- **{ln.get('label') or LINES[lid]['label']}** — {ln['reason']}")
    else:
        out.append("Every registered line was measured or carried.")
    out += ["", "## Sources", ""]
    out += [f"- `{s['id']}` — {link(s['id'])}" for s in c["sources"]]
    return "\n".join(out) + "\n"


def render_all(d):
    cards = load_dir(d)
    return {
        f"{c['version']}.md": publication.prepare_report(
            Path(d) / f"{c['version']}.md", render(cards, c["version"]), c["date"]
        )
        for c in cards
    }


def check_dir(d):
    """Return publication and regeneration problems for the cards in this directory."""
    d = Path(d)
    try:
        cards = load_dir(d)
    except CardError as e:
        return [f"invalid card data: {e}"]
    problems = []
    versions = {c["version"] for c in cards}
    for c in cards:
        path = d / f"{c['version']}.md"
        try:
            publication.prepare_report(path, render(cards, c["version"]), c["date"], check=True)
        except publication.PublicationError as error:
            problems.append(str(error))
    for p in sorted(d.glob("*.md")):
        if VERSION_RE.match(p.stem) and p.stem not in versions:
            problems.append(f"{p.name}: no {p.stem}.json generates it")
    return problems
