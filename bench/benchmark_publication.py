"""Publication metadata shared by the benchmark docs check and report writers."""

import os
import re
import stat
import tempfile
from dataclasses import dataclass
from datetime import date
from pathlib import Path

import markers

MAILBOX = "devscout@rafalczabaj.com"
POLICY = Path("docs/benchmarks/contact.md")
CONTACT_LABEL = "Benchmark contact:"
CORRECTIONS = "## Corrections"
ALIASES = {
    "rg", "ripgrep", "astgrep", "ast-grep", "serena", "repomap", "aider",
    "codeindex", "code-index-mcp", "vector", "claude-context", "crg",
    "code-review-graph", "devscout", "typescript", "tsc", "tsserver",
    "roslyn", "rust-analyzer", "compiler oracle", "scip-typescript", "omnisharp",
}
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})(.*)$")
HTML_TAG = re.compile(r"</?([a-z][\w-]*)(?=[\s/>])(?:[^<>\"']|\"[^\"]*\"|'[^']*')*>", re.I)
HTML_OPEN = re.compile(
    r"^ {0,3}<(?:address|article|aside|blockquote|details|dialog|div|figure|footer|form|header|"
    r"main|nav|ol|p|pre|script|section|span|style|summary|table|template|ul)(?=[\s>/])"
    r"|^ {0,3}<[a-z][\w-]*\s+[^>]*(?:\bhidden\b|\bstyle\s*=)",
    re.I,
)
VOID_TAGS = {"area", "base", "br", "col", "embed", "hr", "img", "input",
             "link", "meta", "param", "source", "track", "wbr"}
HEADING = re.compile(r"^ {0,3}#{1,2}(?:[ \t]|$)")
CORRECTIONS_LABEL = re.compile(r"^ {0,3}##[ \t]+corrections\b", re.I)
CONTACT_CANDIDATE = re.compile(r"^ {0,3}(?:\*{1,2})?benchmark[ \t]+contact\b", re.I)
DISPUTE = re.compile(r"^ {0,3}(?:> )?(?:\*\*Disputed:\*\*|Disputed:)\s+\S", re.I)
ENTRY = re.compile(r"- (\d{4}-\d{2}-\d{2}) — (metadata|disputed|corrected|removed|resolved): (\S.*)")


class PublicationError(ValueError):
    pass


def unreadable(path, detail):
    return PublicationError(f"benchmark-contact-input-unreadable: {path}: {detail}")


def publication_date(value):
    if not isinstance(value, str):
        raise ValueError("publication date must be text")
    parsed = date.fromisoformat(value)
    if parsed.isoformat() != value:
        raise ValueError(f"expected a YYYY-MM-DD date, got {value!r}")
    return parsed


def policy_for(path):
    for parent in reversed(path.absolute().parents):
        if parent.name == "benchmarks" and parent.parent.name == "docs":
            return parent / POLICY.name
    return Path(__file__).resolve().parents[1] / POLICY


def contact_line(path):
    relative = Path(os.path.relpath(policy_for(path), path.absolute().parent)).as_posix()
    return (f"{CONTACT_LABEL} [{MAILBOX}](mailto:{MAILBOX}) · "
            f"[Corrections and takedown policy]({relative}).")


def read_text(path):
    try:
        return path.read_bytes().decode("utf-8")
    except (OSError, UnicodeError) as error:
        raise unreadable(path, error) from error


def strip_comments(line, open_comment):
    visible = []
    position = 0
    while position < len(line):
        if open_comment:
            end = line.find("-->", position)
            if end < 0:
                return "".join(visible), True
            position = end + 3
            open_comment = False
        else:
            start = line.find("<!--", position)
            if start < 0:
                return "".join(visible) + line[position:], False
            visible.append(line[position:start])
            position = start + 4
            open_comment = True
    return "".join(visible), open_comment


def advance_html(raw_html, line):
    for match in HTML_TAG.finditer(line):
        tag = match[1].lower()
        spelling = match[0]
        if spelling.startswith("</"):
            if tag in raw_html:
                while raw_html.pop() != tag:
                    pass
        elif tag not in VOID_TAGS and not spelling.endswith("/>"):
            raw_html.append(tag)


def visible_lines(path, lines):
    """Keep source line numbers while ignoring Markdown that cannot declare metadata."""
    fence = None
    comment = False
    raw_html = []
    for index, raw in enumerate(lines):
        line = raw.rstrip("\r\n")
        opening = FENCE.match(line)
        if fence:
            if opening and opening[1].startswith(fence) and not opening[2].strip():
                fence = None
            continue
        if not comment and not raw_html and opening:
            if opening[1].startswith("~") or "`" not in opening[2]:
                fence = opening[1]
                continue
        visible, comment = strip_comments(line, comment)
        if raw_html or HTML_OPEN.match(visible):
            advance_html(raw_html, visible)
            continue
        if visible.strip() and not visible.startswith(("    ", "\t")):
            yield index, visible
    if fence or comment or raw_html:
        raise unreadable(path, "unclosed Markdown fence, comment or HTML block")


def is_table_separator(line):
    cells = line.strip().strip("|").split("|")
    return "|" in line and all(re.fullmatch(r":?-+:?", cell.strip()) for cell in cells)


@dataclass(frozen=True)
class Metadata:
    contact: int | None
    corrections: tuple[int, int] | None
    dispositions: tuple[str, ...]
    disputes: tuple[int, ...]


def history(path, lines, headings):
    if not headings:
        return None, ()
    start = headings[0]
    end = next((index for index, line in visible_lines(path, lines[start + 1:])
                if HEADING.match(line)), len(lines) - start - 1) + start + 1
    dispositions = []
    for line in lines[start + 1:end]:
        if not line.strip():
            continue
        entry = ENTRY.fullmatch(line.rstrip("\r\n"))
        if not entry:
            raise unreadable(path, "malformed dated Corrections entry")
        try:
            publication_date(entry[1])
        except ValueError as error:
            raise unreadable(path, f"invalid Corrections date {entry[1]}") from error
        dispositions.append(entry[2])
    if not dispositions:
        raise unreadable(path, "Corrections has no dated entries")
    return (start, end), tuple(dispositions)


def dispute_lines(lines, visible):
    indices = []
    end = 0
    for index, line in visible:
        if index < end or not DISPUTE.match(line):
            continue
        end = index + 1
        if line.lstrip().startswith(">"):
            while end < len(lines) and lines[end].lstrip().startswith(">"):
                end += 1
        indices.extend(range(index, end))
    return tuple(indices)


def metadata(path, text):
    lines = text.splitlines(keepends=True)
    visible = list(visible_lines(path, lines))
    contacts = [index for index, line in visible if CONTACT_CANDIDATE.match(line)]
    corrections = [index for index, line in visible if CORRECTIONS_LABEL.match(line)]
    if len(contacts) > 1 or len(corrections) > 1:
        raise unreadable(path, "duplicate Benchmark contact or Corrections declaration")
    contact = contacts[0] if contacts else None
    if contact is not None:
        if lines[contact].rstrip("\r\n") != contact_line(path):
            raise unreadable(path, "invalid Benchmark contact address or policy link")
        if any(index < contact and is_table_separator(line) for index, line in visible):
            raise unreadable(path, "Benchmark contact must precede the first comparison table")
    if corrections and lines[corrections[0]].rstrip("\r\n") != CORRECTIONS:
        raise unreadable(path, "invalid Corrections heading")
    span, dispositions = history(path, lines, corrections)
    disputes = dispute_lines(lines, visible)
    return Metadata(contact, span, dispositions, disputes)


def validate(path, text, *, results=True, reproducible=False):
    state = metadata(path, text)
    if state.contact is None:
        raise PublicationError(f"{path}: missing visible Benchmark contact")
    if results and state.corrections is None:
        raise PublicationError(f"{path}: missing dated Corrections section")
    if reproducible:
        refuse_removal(path, state)
    return state


def refuse_removal(path, state):
    if "removed" in state.dispositions:
        raise PublicationError(f"{path}: automatic regeneration refused for a withdrawn result")


def contact_position(path, lines):
    first = next(visible_lines(path, lines), None)
    if first is None or not re.match(r"^ {0,3}#(?:[ \t]|$)", first[1]):
        return 0
    at = first[0] + 1
    while at < len(lines) and not lines[at].strip():
        at += 1
    return at


def add_contact(path, text, *, disputes=()):
    lines = text.splitlines(keepends=True)
    at = contact_position(path, lines)
    before, after = "".join(lines[:at]), "".join(lines[at:])
    newline = "\r\n" if lines and lines[0].endswith("\r\n") else "\n"
    if before and not before.endswith(newline * 2):
        before += newline if before.endswith(newline) else newline * 2
    notes = "".join(note if note.endswith("\n") else note + newline for note in disputes)
    return before + contact_line(path) + newline * 2 + (notes + newline if notes else "") + after


def add_history(path, text, day, *, entry, existing=""):
    try:
        publication_date(day)
    except ValueError as error:
        raise unreadable(path, f"invalid publication date {day!r}") from error
    newline = "\r\n" if text.splitlines(keepends=True)[0].endswith("\r\n") else "\n"
    section = existing or f"{CORRECTIONS}{newline * 2}- {day} — metadata: {entry}{newline}"
    return (text if text.endswith(newline) else text + newline) + newline + section


def add_missing(path, text, day, *, results=True, entry="Added benchmark contact and corrections history."):
    state = metadata(path, text)
    if state.contact is None:
        text = add_contact(path, text)
    if results and state.corrections is None:
        text = add_history(path, text, day, entry=entry)
    validate(path, text, results=results)
    return text


def without_metadata(text, state):
    lines = text.splitlines(keepends=True)
    excluded = set()
    for index in (state.contact, *state.disputes):
        if index is None:
            continue
        excluded.add(index)
        if index + 1 < len(lines) and not lines[index + 1].strip():
            excluded.add(index + 1)
    if state.corrections:
        start, end = state.corrections
        excluded.update(range(start, end))
        if end == len(lines):
            prior = start - 1
            while prior in excluded:
                prior -= 1
            if prior >= 0 and not lines[prior].strip():
                excluded.add(prior)
    return "".join(line for index, line in enumerate(lines) if index not in excluded)


def prepare_report(path, body, day, *, check=False):
    current = read_text(path) if check or os.path.lexists(path) else ""
    state = validate(path, current, reproducible=True) if check else metadata(path, current)
    refuse_removal(path, state)
    if without_metadata(current, state) == body:
        return current if check else add_missing(path, current, day)
    if check:
        raise PublicationError(f"{path}: differs from the regenerated report")
    if "corrected" in state.dispositions:
        raise PublicationError(f"{path}: automatic regeneration would overwrite a manual correction")
    lines = current.splitlines(keepends=True)
    notes = tuple(lines[index] for index in state.disputes)
    section = "".join(lines[slice(*state.corrections)]) if state.corrections else ""
    rendered = add_history(path, add_contact(path, body, disputes=notes), day,
                           entry="Published with benchmark contact.", existing=section)
    validate(path, rendered)
    return rendered


def write_text(path, text, *, exclusive=False):
    with tempfile.TemporaryDirectory(dir=path.parent, prefix=f".{path.name}.") as directory:
        prepared = Path(directory) / path.name
        prepared.write_bytes(text.encode("utf-8"))
        if exclusive:
            os.link(prepared, path)
        else:
            if path.exists():
                prepared.chmod(stat.S_IMODE(path.stat().st_mode))
            os.replace(prepared, path)


def write_report(path, body, day, *, check=False, exclusive=False):
    rendered = prepare_report(path, body, day, check=check)
    if not check:
        write_text(path, rendered, exclusive=exclusive)


def prepare_marked(path, current, bodies, day):
    before = metadata(path, current)
    refuse_removal(path, before)
    rendered = markers.replace(current, bodies)
    if "corrected" in before.dispositions and rendered != current:
        raise PublicationError(f"{path}: automatic regeneration would overwrite a manual correction")
    after = metadata(path, rendered)
    old_lines, new_lines = current.splitlines(keepends=True), rendered.splitlines(keepends=True)
    if (before.contact is not None and after.contact is None
            or [old_lines[i] for i in before.disputes] != [new_lines[i] for i in after.disputes]
            or before.corrections and (not after.corrections
                or old_lines[slice(*before.corrections)] != new_lines[slice(*after.corrections)])):
        raise PublicationError(f"{path}: generated sections would overwrite publication metadata")
    return add_missing(path, rendered, day, entry="Published with benchmark contact.")
