#!/bin/sh
# The support matrix dates each capability by the release that first shipped
# it. Every dated cell cites a test. A citation is dated from the release tags:
# the earliest release whose tree defines that function in the cited file. A
# cell may be dated earlier than its bound, but never later.
#
# The bound of a cell is the later of two releases: the first release that
# holds each cited test, and the release where `find` is dated for the same
# language. The language part exists because the matrix promises a language
# only once its basic search works, so a test that predates that promise does
# not date the row.
#
# A test that is in no release tag but is in the checked tree dates the minor
# after the latest release tag. That is the release still being assembled.
#
# The consumers are the build-and-test CI job and a contributor's run before a
# pull request. Both need a full clone that holds the release tags. A shallow
# clone, a source tarball, or a directory outside Git cannot answer, and the
# check refuses there instead of reporting a result it cannot support.
#
# It prints exactly one of three results and never a result after a refusal:
#   0  a pass line
#   1  one line for each late cell
#   2  one refusal line, naming the input and the reason
# Only the program's own pass and late statuses map to 0 and 1. Every other
# status, from a crash, a missing interpreter or a signal, maps to 2. A pass or
# a late line can therefore never come from a failed run.
set -u

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P) || {
  printf 'check-support-matrix-since: cannot date script: the script directory cannot be read\n' >&2
  exit 2
}
repo_root=$(CDPATH= cd -- "$script_dir/.." && pwd -P) || {
  printf 'check-support-matrix-since: cannot date script: the repository root cannot be read\n' >&2
  exit 2
}
caller_dir=$(pwd -P) || {
  printf 'check-support-matrix-since: cannot date arguments: the caller directory cannot be read\n' >&2
  exit 2
}

if [ "$#" -gt 1 ]; then
  printf 'check-support-matrix-since: cannot date arguments: at most one data file is accepted\n' >&2
  exit 2
fi
if [ "$#" -eq 1 ]; then
  data_display=$1
  if [ -z "$data_display" ]; then
    printf 'check-support-matrix-since: cannot date arguments: the data file name is empty\n' >&2
    exit 2
  fi
  case "$data_display" in
    /*) data_path=$data_display ;;
    *) data_path=$caller_dir/$data_display ;;
  esac
else
  data_display=docs/reference/support-matrix.json
  data_path=$repo_root/$data_display
fi

# An exported GIT_DIR, GIT_INDEX_FILE or GIT_WORK_TREE makes every command act
# on the caller's repository instead of on this checkout. Git lists the
# variables it treats as local to a repository, so clearing that list follows
# the installed version. The read is an assignment: a failed substitution
# clears nothing, so a failed read stops the check.
inherited_git_variables=$(git rev-parse --local-env-vars) || {
  printf 'check-support-matrix-since: cannot date git: git rev-parse --local-env-vars failed\n' >&2
  exit 2
}
unset $inherited_git_variables

cd "$repo_root" || {
  printf 'check-support-matrix-since: cannot date %s: the repository root cannot be entered\n' "$repo_root" >&2
  exit 2
}

top_level=$(git rev-parse --show-toplevel 2>/dev/null) || {
  printf 'check-support-matrix-since: cannot date %s: the directory is not inside a Git work tree\n' "$repo_root" >&2
  exit 2
}
if [ "$top_level" != "$repo_root" ]; then
  printf 'check-support-matrix-since: cannot date %s: the check is not at the top of its Git work tree (found %s)\n' "$repo_root" "$top_level" >&2
  exit 2
fi

shallow=$(git rev-parse --is-shallow-repository 2>/dev/null) || {
  printf 'check-support-matrix-since: cannot date git: git rev-parse --is-shallow-repository failed\n' >&2
  exit 2
}
if [ "$shallow" != "false" ]; then
  printf 'check-support-matrix-since: cannot date %s: the clone is shallow or its depth cannot be read\n' "$repo_root" >&2
  exit 2
fi

python3 -I - "$repo_root" "$data_path" "$data_display" <<'PROGRAM'
import json
import os
import re
import subprocess
import sys

PREFIX = "check-support-matrix-since"
PASS_STATUS = 10
LATE_STATUS = 11
REFUSAL_STATUS = 12


class Refusal(Exception):
    def __init__(self, input_name, reason):
        self.input_name = input_name
        self.reason = reason


def refuse(input_name, reason):
    raise Refusal(input_name, reason)


def run_git(repo, args, input_bytes=None):
    result = subprocess.run(
        ["git", "-C", repo] + args,
        input=input_bytes,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if result.returncode != 0:
        refuse("git", "git " + args[0] + " failed")
    return result.stdout


def read_data(path, display):
    try:
        with open(path, "rb") as handle:
            raw = handle.read()
    except OSError:
        refuse(display, "the file cannot be read")
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError:
        refuse(display, "the file is not UTF-8")
    try:
        document = json.loads(text)
    except ValueError:
        refuse(display, "the file is not JSON")
    if not isinstance(document, dict):
        refuse(display, "the top level is not a JSON object")
    version = document.get("schema_version")
    if isinstance(version, bool) or not isinstance(version, int) or version != 2:
        refuse(display, "schema_version is not 2")
    return document


def release_tags(repo):
    listing = run_git(repo, ["tag", "-l"]).decode("utf-8", "strict")
    tags = []
    for name in listing.split():
        match = re.fullmatch(r"v(\d+)\.(\d+)\.(\d+)", name)
        if match:
            major = int(match.group(1))
            minor = int(match.group(2))
            patch = int(match.group(3))
            tags.append((((major, minor, patch), (major, minor)), name))
    tags.sort()
    if not tags:
        refuse("git", "the clone has no release tag")
    return tags


def split_citation(citation, display, row_id, language):
    where = "row %s %s" % (row_id, language)
    if citation.count("::") != 1:
        refuse(display, "the citation of " + where + " is not <path>::<name>")
    path, name = citation.split("::")
    parts = path.split("/")
    unsafe = (
        path.startswith("/")
        or any(part == "" or part == ".." for part in parts)
        or any(ord(ch) < 32 or ord(ch) == 127 for ch in path)
    )
    if unsafe:
        refuse(display, "the path of " + where + " is not relative inside the repository")
    if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", name):
        refuse(display, "the test name of " + where + " is not a function name")
    return path, name


def collect_cells(document, display):
    groups = document.get("groups")
    if not isinstance(groups, list):
        refuse(display, "there is no group list")
    dated = []
    find_since = {}
    for group in groups:
        if not isinstance(group, dict):
            refuse(display, "a group is not an object")
        rows = group.get("rows")
        if not isinstance(rows, list):
            refuse(display, "a group has no row list")
        for row in rows:
            if not isinstance(row, dict):
                refuse(display, "a row is not an object")
            row_id = row.get("id")
            cells = row.get("cells")
            if not isinstance(row_id, str) or not row_id:
                refuse(display, "a row has no id")
            if not isinstance(cells, dict):
                refuse(display, "row " + row_id + " has no cell map")
            for language, cell in cells.items():
                if not isinstance(cell, dict):
                    refuse(display, "row " + row_id + " " + language + " is not an object")
                if "since" not in cell:
                    continue
                since_text = cell.get("since")
                match = (
                    re.fullmatch(r"(\d+)\.(\d+)", since_text)
                    if isinstance(since_text, str)
                    else None
                )
                if match is None:
                    refuse(display, "the since of row " + row_id + " " + language + " is not two numbers")
                since = (int(match.group(1)), int(match.group(2)))
                if row_id == "find" and language not in find_since:
                    find_since[language] = since
                evidence = cell.get("evidence")
                if not isinstance(evidence, list) or not evidence:
                    refuse(display, "row " + row_id + " " + language + " is dated but cites no test")
                citations = []
                for entry in evidence:
                    if not isinstance(entry, dict):
                        refuse(display, "row " + row_id + " " + language + " has a malformed evidence entry")
                    if "fixture" in entry:
                        refuse(display, "row " + row_id + " " + language + " cites a fixture")
                    test = entry.get("test")
                    if not isinstance(test, str):
                        refuse(display, "row " + row_id + " " + language + " has an evidence entry with no test")
                    citations.append(split_citation(test, display, row_id, language))
                dated.append((row_id, language, since_text, since, citations))
    return dated, find_since


def read_objects(repo, tags, paths):
    requests = []
    for _, tag in tags:
        for path in paths:
            requests.append((tag, path))
    payload = "".join(tag + ":" + path + "\n" for tag, path in requests).encode("utf-8")
    raw = run_git(repo, ["cat-file", "--batch"], input_bytes=payload)
    blobs = {}
    position = 0
    for tag, path in requests:
        end = raw.find(b"\n", position)
        if end < 0:
            refuse("git", "git cat-file printed a short header")
        fields = raw[position:end].split(b" ")
        position = end + 1
        if fields[-1] == b"missing":
            blobs[(tag, path)] = None
            continue
        if len(fields) != 3:
            refuse("git", "git cat-file printed an unexpected header")
        try:
            size = int(fields[2])
        except ValueError:
            refuse("git", "git cat-file printed an unexpected size")
        if fields[1] != b"blob":
            refuse(tag + ":" + path, "the cited path is not a file in that release")
        body = raw[position:position + size]
        if len(body) != size or raw[position + size:position + size + 1] != b"\n":
            refuse("git", "git cat-file printed a short body")
        position += size + 1
        try:
            blobs[(tag, path)] = body.decode("utf-8")
        except UnicodeDecodeError:
            refuse(tag + ":" + path, "the cited file is not UTF-8")
    if position != len(raw):
        refuse("git", "git cat-file printed trailing data")
    return blobs


def defines(text, name):
    pattern = r"(?<!\w)fn[ \t]+" + re.escape(name) + r"[ \t]*[(<]"
    return re.search(pattern, text) is not None


def work_tree_defines(repo, path, name):
    full = os.path.join(repo, path)
    try:
        with open(full, "rb") as handle:
            raw = handle.read()
    except FileNotFoundError:
        return False
    except OSError:
        refuse(path, "the cited file cannot be read in the work tree")
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError:
        refuse(path, "the cited file is not UTF-8 in the work tree")
    return defines(text, name)


def main():
    repo = sys.argv[1]
    data_path = sys.argv[2]
    data_display = sys.argv[3]

    tags = release_tags(repo)
    document = read_data(data_path, data_display)
    dated, find_since = collect_cells(document, data_display)

    paths = sorted({path for _, _, _, _, citations in dated for path, _ in citations})
    blobs = read_objects(repo, tags, paths)

    for _, language, _, _, _ in dated:
        if language not in find_since:
            refuse(data_display, "the language " + language + " has no dated find cell")

    latest = (0, 0)
    for release, _ in tags:
        if release[1] > latest:
            latest = release[1]
    next_minor = (latest[0], latest[1] + 1)

    late = []
    for row_id, language, since_text, since, citations in dated:
        bound = find_since[language]
        for path, name in citations:
            first = None
            for release, tag in tags:
                text = blobs[(tag, path)]
                if text is not None and defines(text, name):
                    first = release[1]
                    break
            if first is None:
                if work_tree_defines(repo, path, name):
                    first = next_minor
                else:
                    refuse(data_display, "the test " + path + "::" + name + " is in no release and not in the tree")
            if first > bound:
                bound = first
        if since > bound:
            late.append((row_id, language, since_text, bound))

    if late:
        lines = "".join(
            "%s: late: %s %s: since %s, bound %d.%d\n" % (PREFIX, row_id, language, since_text, bound[0], bound[1])
            for row_id, language, since_text, bound in late
        )
        sys.stdout.write(lines)
        sys.stdout.flush()
        sys.exit(LATE_STATUS)

    sys.stdout.write(
        "%s: %d dated cells are not later than their bound\n" % (PREFIX, len(dated))
    )
    sys.stdout.flush()
    sys.exit(PASS_STATUS)


try:
    main()
except Refusal as refusal:
    sys.stderr.write("%s: cannot date %s: %s\n" % (PREFIX, refusal.input_name, refusal.reason))
    sys.exit(REFUSAL_STATUS)
except Exception:
    sys.stderr.write("%s: cannot date python3: an unexpected failure stopped the check\n" % PREFIX)
    sys.exit(REFUSAL_STATUS)
PROGRAM
status=$?
case "$status" in
  10) exit 0 ;;
  11) exit 1 ;;
  12) exit 2 ;;
  *)
    printf 'check-support-matrix-since: cannot date python3: exit %s\n' "$status" >&2
    exit 2
    ;;
esac
