#!/usr/bin/env python3
"""Canonical architecture rows checked against complete tracked inputs."""

from collections import Counter
from pathlib import Path
import re
import sys

from preflight_input import Refusal, Runner, display, tracked, unreadable


def architecture(root, paths):
    expected = set()
    for name in paths:
        path = Path(name)
        if name.startswith("src/") and path.suffix == ".rs":
            expected.add(name)
        elif name.startswith("tests/") and len(path.parts) == 2 and path.suffix == ".rs":
            expected.add(name)
        for folder in ("tests", "fixtures"):
            if name.startswith(folder + "/") and len(path.parts) > 2:
                expected.add("/".join(path.parts[:2]) + "/")
    try:
        lines = (root / "ARCHITECTURE.md").read_text(encoding="utf-8").splitlines()
    except (OSError, UnicodeError) as error:
        raise Refusal(f"ARCHITECTURE.md: {error}") from None
    seen, errors, fence, table = Counter(), [], None, False
    kind = re.compile(r"(?:src/(?:[\w-]+/)*[\w.-]+\.rs|tests/[\w.-]+\.rs|(?:tests|fixtures)/[\w-]+/)", re.ASCII)
    for number, line in enumerate(lines, 1):
        marker = re.match(r"^ {0,3}(`{3,}|~{3,})(.*)$", line)
        if marker:
            table = False
            if fence is None:
                fence = marker[1]
            elif marker[1][0] == fence[0] and len(marker[1]) >= len(fence) and not marker[2].strip():
                fence = None
            continue
        if fence:
            continue
        if "|" not in line:
            table = False
            continue
        if line.lstrip().startswith("|"):
            table = True
        elif not table:
            continue
        cells = [x.strip() for x in line.split("|")]
        cell = cells[1] if not cells[0] else cells[0]
        if not re.search(r"(^|[^\w])(?:src|tests|fixtures)(?:/|`|\s|$)", cell.replace("\\", "/")):
            continue
        valid = (not cells[0] and len(cells) >= 5 and not cells[-1]
                 and re.fullmatch(r"`[^`]+`", cell) and cells[2] and cells[3])
        path = cell[1:-1]
        if not valid or not kind.fullmatch(path) or re.search(r"(^|/)\.\.?($|/)|//", path):
            errors.append(f"ARCHITECTURE.md:{number}: invalid architecture row: {display(line)}")
            continue
        seen[path] += 1
        if seen[path] > 1:
            errors.append(f"ARCHITECTURE.md: duplicate row for {display(path)}")
        if path not in expected:
            errors.append(f"ARCHITECTURE.md: stale row for {display(path)}")
    errors.extend(f"ARCHITECTURE.md: no row for {display(path)}; repair: add its responsibility and invariant row"
                  for path in sorted(expected - seen.keys()))
    for error in errors:
        print(error)
    if not errors:
        print("check-architecture: source modules, integration tests, test support and fixture folders have exactly one row")
    return 1 if errors else 0


def main():
    try:
        root = Path(__file__).resolve().parent.parent
        for name in ("src", "tests", "fixtures"):
            if not (root / name).is_dir():
                raise Refusal(f"cannot inventory {name}")
        _, entries = tracked(Runner(), root)
        return architecture(root, entries)
    except (Refusal, OSError, UnicodeError) as error:
        print(unreadable("architecture", "tracked inventory", error), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
