import re
import subprocess
import sys
from pathlib import Path


TIERS = ("Stable", "Preview", "Experimental", "Internal")
KINDS = {
    "verb", "option", "flag", "variable", "exit code", "output", "format",
    "language", "edge", "artifact",
}
IDENTITY = r"[a-z][a-z0-9-]*"
PAGE = "docs/reference/stability.md"
TIMEOUT = 10


class Refusal(ValueError):
    pass


def usage_tail(tail, continuation=False):
    rest = tail.strip()
    while rest:
        if rest.startswith("["):
            depth = 0
            for i, char in enumerate(rest):
                if char == "[":
                    depth += 1
                elif char == "]":
                    depth -= 1
                    if depth == 0:
                        break
            else:
                raise Refusal("help: unclosed usage bracket")
            if i == 1 or (len(rest) > i + 1 and not rest[i + 1].isspace()):
                raise Refusal("help: malformed usage bracket")
            if continuation and not re.match(r"\[--[a-z]", rest[:i + 1]):
                raise Refusal("help: unrecognized option continuation")
            rest = rest[i + 1:].lstrip()
            continue
        if continuation:
            raise Refusal("help: unrecognized option continuation")
        token, _, following = rest.partition(" ")
        if token == "<":
            match = re.match(r"< [a-zA-Z0-9_.-]+\s+", rest)
            if not match:
                raise Refusal("help: malformed stdin usage")
            rest = rest[match.end():].lstrip()
            continue
        if (re.fullmatch(r"<[^<>\s]+>(?::<[^<>\s]+>)?", token)
                or re.fullmatch(r"--[a-z][a-z0-9-]*", token)
                or re.fullmatch(r"[A-Z][A-Z0-9_]*(?:\|[a-z]+)?", token)
                or re.fullmatch(r"[a-z][a-z-]*(?:\|[a-z][a-z-]*)+", token)):
            rest = following.lstrip()
            continue
        if re.match(r"[a-zA-Z]", rest) and not any(c in token for c in "[]<>"):
            return
        raise Refusal("help: unrecognized usage tail")
    if not continuation:
        raise Refusal("help: missing declaration description")


def parse_help(body):
    if not body.endswith("\n"):
        raise Refusal("help: incomplete closing line")
    lines = body.splitlines()
    if len(lines) < 8 or not re.fullmatch(r"devscout -- .+", lines[0]):
        raise Refusal("help: missing banner")
    if lines[1:4] != ["", "usage: devscout <command> [args]", ""]:
        raise Refusal("help: unrecognized usage framing")
    if not re.fullmatch(r"docs: https://[^\s]+/tree/v\d+\.\d+\.\d+(?:[-+][\w.-]+)?/docs", lines[-1]):
        raise Refusal("help: missing versioned docs footer")
    groups = []
    counts = {}
    verbs = set()
    previous = False
    for line in lines[4:-1]:
        if not line.strip():
            previous = False
            continue
        if line in ("index", "query", "plumbing"):
            if line in groups:
                raise Refusal("help: duplicate command group")
            groups.append(line)
            counts[line] = 0
            previous = False
            continue
        if not groups:
            raise Refusal("help: declaration outside command group")
        if re.match(r" {3,}\S", line):
            if not previous or not line.lstrip().startswith("["):
                raise Refusal("help: orphan or unrecognized continuation")
            usage_tail(line, continuation=True)
            continue
        match = re.fullmatch(r"  (\S+)(?: +)(.+)", line)
        if not match:
            raise Refusal("help: unrecognized declaration")
        token, tail = match.groups()
        if token.startswith("-"):
            option = re.fullmatch(r"(-[A-Za-z],) (--[a-z][a-z-]*)( +)(.+)", token + " " + tail)
            if option:
                usage_tail(option[4])
            elif re.fullmatch(r"-[A-Za-z]|--[a-z][a-z-]*", token):
                usage_tail(tail)
            else:
                raise Refusal("help: malformed global option")
        elif re.fullmatch(IDENTITY, token):
            usage_tail(tail)
            verbs.add(token)
            counts[groups[-1]] += 1
        else:
            raise Refusal("help: malformed verb identity")
        previous = True
    if groups != ["index", "query", "plumbing"] or not all(counts.values()) or not verbs:
        raise Refusal("help: missing or empty command group")
    return verbs


def visible_lines(body):
    comment = False
    fence = None
    for line in body.splitlines():
        if fence:
            if re.fullmatch(r" {0,3}" + re.escape(fence[0]) + "{" + str(fence[1]) + r",}\s*", line):
                fence = None
            continue
        visible = ""
        rest = line
        while rest:
            if comment:
                _, end, rest = rest.partition("-->")
                if not end:
                    break
                comment = False
            else:
                prefix, start, rest = rest.partition("<!--")
                visible += prefix
                if not start:
                    break
                comment = True
        opening = re.match(r" {0,3}(`{3,}|~{3,})(.*)$", visible)
        if opening:
            if comment:
                raise Refusal(PAGE + ": ambiguous comment/fence")
            fence = (opening[1][0], len(opening[1]))
            continue
        yield visible
    if comment or fence:
        raise Refusal(PAGE + ": unclosed comment or fence")


def table_cells(line):
    line = line.strip()
    if not line.startswith("|") or not line.endswith("|"):
        raise Refusal(PAGE + ": row needs outside pipes")
    cells = []
    value = ""
    code = 0
    i = 1
    while i < len(line):
        char = line[i]
        if char == "\\":
            if i + 1 >= len(line):
                raise Refusal(PAGE + ": incomplete escape")
            value += line[i:i + 2]
            i += 2
            continue
        if char == "`":
            end = i
            while end < len(line) and line[end] == "`":
                end += 1
            width = end - i
            if not code:
                code = width
            elif code == width:
                code = 0
            value += line[i:end]
            i = end
            continue
        if char == "|" and not code:
            cells.append(value.strip())
            value = ""
        else:
            value += char
        i += 1
    if code or value or len(cells) != 3:
        raise Refusal(PAGE + ": unclosed code span or wrong column count")
    return cells


def parse_inventory(body):
    sections = {}
    current = None
    for line in visible_lines(body):
        if line.startswith("## "):
            heading = line[3:]
            current = heading if heading in TIERS else None
            if current:
                if current in sections:
                    raise Refusal(PAGE + ": duplicate tier " + current)
                sections[current] = []
        elif current:
            sections[current].append(line)
    if set(sections) != set(TIERS):
        raise Refusal(PAGE + ": missing tier section")
    verbs = {}
    for tier in TIERS:
        state = "header"
        rows = 0
        for line in sections[tier]:
            if not line.lstrip().startswith("|"):
                if state == "rows" and "|" in line:
                    raise Refusal(PAGE + ": malformed table row")
                if state == "separator":
                    raise Refusal(PAGE + ": missing table separator")
                if state == "rows":
                    state = "ended"
                continue
            cells = table_cells(line)
            if state == "header":
                if cells != ["Surface", "Kind", "Note"]:
                    raise Refusal(PAGE + ": wrong table header")
                state = "separator"
            elif state == "separator":
                if not all(re.fullmatch(r":?-{3,}:?", cell) for cell in cells):
                    raise Refusal(PAGE + ": malformed table separator")
                state = "rows"
            elif state == "rows":
                surface, kind, _ = cells
                if not surface or kind not in KINDS:
                    raise Refusal(PAGE + ": empty identity or invalid row kind")
                if kind == "verb":
                    match = re.fullmatch("`(" + IDENTITY + ")`", surface)
                    if not match:
                        raise Refusal(PAGE + ": malformed verb identity")
                    verb = match[1]
                    if verb in verbs:
                        raise Refusal(PAGE + ": duplicate verb " + verb)
                    verbs[verb] = tier
                rows += 1
            else:
                raise Refusal(PAGE + ": extra tier table")
        if not rows:
            raise Refusal(PAGE + ": missing or empty tier table " + tier)
    return verbs


def compare(help_body, page_body):
    advertised = parse_help(help_body)
    inventoried = parse_inventory(page_body)
    return sorted(advertised - inventoried.keys())


def read_help(binary, timeout=TIMEOUT):
    try:
        result = subprocess.run([str(Path(binary).resolve()), "--help"],
                                capture_output=True, timeout=timeout, check=False)
    except subprocess.TimeoutExpired:
        raise Refusal("binary: help timed out") from None
    except OSError:
        raise Refusal("binary: cannot execute help") from None
    if result.returncode:
        raise Refusal("binary: help exited with status " + str(result.returncode))
    try:
        return result.stdout.decode("utf-8", errors="strict")
    except UnicodeError:
        raise Refusal("binary: help is not UTF-8") from None


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    try:
        if args == ["--self-test"]:
            status = subprocess.run([sys.executable, str(Path(__file__).with_name(
                "check-stability-inventory-selftest.py"))], check=False).returncode
            if status:
                raise Refusal("self-test: runner failed")
            return 0
        if len(args) != 2 or args[0] != "--binary" or not args[1] or args[1].startswith("--"):
            raise Refusal("arguments: expected --binary <path> or --self-test")
        help_body = read_help(args[1])
        try:
            page_body = (Path(__file__).resolve().parent.parent / PAGE).read_text(encoding="utf-8")
        except (OSError, UnicodeError):
            raise Refusal(PAGE + ": cannot read UTF-8 inventory") from None
        missing = compare(help_body, page_body)
        if missing:
            for verb in missing:
                print(PAGE + ": missing verb " + verb, file=sys.stderr)
            return 1
        print("stability inventory: advertised verbs covered")
        return 0
    except (Refusal, OSError, ValueError):
        error = sys.exc_info()[1]
        message = str(error) if isinstance(error, Refusal) else "input: unavailable"
        print("stability inventory refused: " + message, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
