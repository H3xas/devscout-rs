#!/usr/bin/env python3
"""Check benchmark contact and corrections declarations in tracked public prose."""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "bench"))

import benchmark_publication as publication

BENCHMARKS = publication.POLICY.parent
ROSTER = BENCHMARKS / "peers.md"
ROSTER_HEADER = ["Peer", "Project", "Licence", "Shape"]
PEER = re.compile(r"`([a-z0-9][a-z0-9._-]*)`", re.I)
PROJECT = re.compile(r"([a-z0-9_.-]+/([a-z0-9_.-]+))(?:\s+\(.+\))?", re.I)
ADDRESS = re.compile(r"[\w.+%-]+@(?:[\w-]+\.)*[\w-]+")
PLACEHOLDER_HOST = re.compile(
    r"(?:^|\.)(?:example\.(?:com|net|org)|example|invalid|test|localhost)$", re.I
)
PLACEHOLDER_CONTACT = re.compile(
    r"(?im)^.*(?:\bbenchmark[ \t]+contact\b.*\b(?:todo|tbd)\b"
    r"|\b(?:todo|tbd)\b.*\bbenchmark[ \t]+contact\b)"
)


def tracked_markdown(root):
    try:
        raw = subprocess.check_output(
            ["git", "ls-files", "-z", "--cached"], cwd=root, stderr=subprocess.PIPE
        )
        if not raw or not raw.endswith(b"\0"):
            raise ValueError("empty or incomplete tracked-path inventory")
        names = [Path(name) for name in raw[:-1].decode("utf-8").split("\0")]
        if len(set(names)) != len(names) or any(
            name == Path(".") or name.is_absolute() or ".." in name.parts for name in names
        ):
            raise ValueError("duplicate or invalid tracked path")
        return [name for name in names if name.suffix.lower() == ".md" or name == Path("llms.txt")]
    except (OSError, UnicodeError, ValueError, subprocess.CalledProcessError) as error:
        raise publication.unreadable(root, f"cannot read Git inventory: {error}") from error


def read_public(root, name):
    path = root / name
    try:
        if path.resolve(strict=True) != path or not path.is_file():
            raise ValueError("expected a regular file inside the checkout")
    except (OSError, RuntimeError, ValueError) as error:
        raise publication.unreadable(name, error) from error
    return publication.read_text(path)


def cells(line):
    return [cell.strip() for cell in line.strip().strip("|").split("|")]


def roster_table(text):
    lines = text.splitlines(keepends=True)
    visible = dict(publication.visible_lines(ROSTER, lines))
    starts = [i for i, line in visible.items()
              if line.lstrip().startswith("|") and cells(line)[:1] == ROSTER_HEADER[:1]]
    if len(starts) != 1:
        raise publication.unreadable(ROSTER, "expected one peer roster table")
    start = starts[0]
    separator = visible.get(start + 1, "")
    if (cells(visible[start]) != ROSTER_HEADER
            or len(cells(separator)) != len(ROSTER_HEADER)
            or not publication.is_table_separator(separator)):
        raise publication.unreadable(ROSTER, "malformed peer roster columns")
    index = start + 2
    while index in visible and "|" in visible[index]:
        row = cells(visible[index])
        if len(row) != len(ROSTER_HEADER) or not all(row):
            raise publication.unreadable(ROSTER, f"malformed peer row on line {index + 1}")
        yield row
        index += 1
    if index == start + 2 or (index < len(lines) and lines[index].strip()):
        raise publication.unreadable(ROSTER, "missing or malformed peer roster row")


def peer_names(text):
    peers, projects = set(), set()
    names = set(publication.ALIASES)
    for peer, project, _, _ in roster_table(text):
        match = PEER.fullmatch(peer)
        project_match = PROJECT.fullmatch(project)
        if not match or (not project_match and (peer, project) != ("`devscout`", "this tool")):
            raise publication.unreadable(ROSTER, f"invalid peer or project name: {peer}, {project}")
        name = match[1].casefold()
        identity = project_match[1].casefold() if project_match else name
        if name in peers or identity in projects:
            raise publication.unreadable(ROSTER, f"duplicate peer or project: {peer}, {project}")
        peers.add(name)
        projects.add(identity)
        names.update((name, identity))
        if project_match:
            names.add(project_match[2].casefold())
    return names


def tool_pattern(names):
    alternatives = "|".join(re.escape(name) for name in sorted(names, key=lambda n: (-len(n), n)))
    return re.compile(r"(?<!\w)(?:" + alternatives + r")(?!\w)", re.I)


def matching_tools(pattern, text):
    content = "\n".join(line for line in text.splitlines() if not publication.CONTACT_CANDIDATE.match(line))
    return {match[0].casefold() for match in pattern.finditer(ADDRESS.sub("", content))}


def placeholder(text):
    return (any(PLACEHOLDER_HOST.search(match[0].rsplit("@", 1)[1]) for match in ADDRESS.finditer(text))
            or PLACEHOLDER_CONTACT.search(text) is not None)


def results_page(name):
    return any(part in {"results", "progress"} for part in name.relative_to(BENCHMARKS).parts[:-1])


def check(root, *, inventory=None):
    names = tracked_markdown(root) if inventory is None else inventory
    for required in (publication.POLICY, ROSTER):
        if required not in names:
            raise publication.unreadable(required, "required Markdown file is not tracked")
    tools = tool_pattern(peer_names(read_public(root, ROSTER)))
    problems = []
    for name in names:
        text = read_public(root, name)
        if placeholder(text):
            problems.append(f"{name}: placeholder email address or benchmark contact")
        if not name.is_relative_to(BENCHMARKS):
            continue
        results = results_page(name)
        try:
            if name in {publication.POLICY, ROSTER} or results or matching_tools(tools, text):
                publication.validate(root / name, text, results=results)
            else:
                publication.metadata(root / name, text)
        except publication.PublicationError as error:
            root_prefix = str(root) + "/"
            problems.append(str(error).replace(root_prefix, ""))
    return problems


def main(*, root=ROOT, inventory=None):
    try:
        problems = check(root.resolve(), inventory=inventory)
    except publication.PublicationError as error:
        problems = [str(error)]
    for problem in problems:
        print(problem, file=sys.stderr)
    if not problems:
        print("Benchmark contact and corrections checks passed.")
    return int(bool(problems))


if __name__ == "__main__":
    sys.exit(main())
