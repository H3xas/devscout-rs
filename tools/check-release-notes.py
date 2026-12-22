#!/usr/bin/env python3
"""Validate the checked-in Markdown body for a release tag."""

import html
from pathlib import Path
import re
import sys


TAG = re.compile(r"v((?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2})")
HEADINGS = ("What's new", "Upgrading", "Known limits", "Full changelog")
BENCHMARK_PENDING = "RELEASE_BENCHMARK_PENDING"
CHANGELOG = "https://github.com/H3xas/devscout-rs/blob/{tag}/CHANGELOG.md"
COMMENT = re.compile(r"<!--.*?-->", re.DOTALL)
ATX = re.compile(r" {0,3}(#{1,6})(?:[ \t]+(.*)|$)")
FENCE = re.compile(r" {0,3}(`{3,}|~{3,})(.*)")
INLINE_CODE = re.compile(r"(?<!`)(`+)(?!`).*?(?<!`)\1(?!`)")
LINK = re.compile(r"!?\[([^\[\]]*)\]\([^\n]*?\)")


def read_sections(body):
    if BENCHMARK_PENDING in body:
        raise ValueError(f"{BENCHMARK_PENDING} must be replaced before release")
    if any(ord(char) < 32 and char not in "\n\t" for char in body):
        raise ValueError("notes contain a control character")

    body = COMMENT.sub(lambda match: re.sub(r"[^\n]", " ", match[0]), body)
    if "<!--" in body or "-->" in body:
        raise ValueError("malformed HTML comment")

    sections = {}
    section = None
    fence = None
    for line in body.split("\n"):
        marker = FENCE.fullmatch(line)
        if fence:
            if marker and marker[1].startswith(fence) and not marker[2].strip():
                fence = None
            continue
        if marker:
            fence = marker[1]
            continue

        without_code = INLINE_CODE.sub("", line)
        if re.search(r"<(?:/?[A-Za-z][A-Za-z0-9-]*(?:[\s/>]|$)|[!?])", without_code):
            raise ValueError("use Markdown prose and links in place of raw HTML")
        if re.match(r" {0,3}\[[^\]]+\]:", line):
            raise ValueError("use inline Markdown links in place of link definitions")

        heading = ATX.fullmatch(line)
        if heading and heading[1] == "##":
            title = re.sub(r"[ \t]+#+[ \t]*$", "", heading[2] or "").strip()
            if title in sections:
                raise ValueError(f"duplicate heading: {title}")
            section = sections[title] = []
        elif section is not None:
            section.append(line)

    if fence:
        raise ValueError("unclosed code fence")
    if tuple(sections) != HEADINGS:
        raise ValueError("expected these ## headings in order: " + ", ".join(HEADINGS))
    return sections


def visible_prose(lines):
    for index, line in enumerate(lines):
        if ATX.fullmatch(line):
            continue
        if index + 1 < len(lines) and re.fullmatch(r" {0,3}(?:=+|-+)[ \t]*", lines[index + 1]):
            continue
        text = LINK.sub(r"\1", line)
        text = re.sub(r"^[ \t>]*(?:[-+*]|[0-9]+[.)])(?:[ \t]+|$)", "", text)
        if any(char.isalnum() for char in html.unescape(text)):
            yield line


def validate(path, tag):
    if path.parent.is_symlink() or path.is_symlink() or not path.is_file():
        raise ValueError("expected a readable, regular notes file")

    sections = read_sections(path.read_text(encoding="utf-8"))
    for heading, lines in sections.items():
        prose = list(visible_prose(lines))
        if not prose:
            raise ValueError(f"{heading} needs visible content")
        if heading == "Full changelog":
            target = re.escape(CHANGELOG.format(tag=tag))
            link = re.compile(rf" {{0,3}}(?:[-+*] )?\[([^\[\]]+)\]\({target}\)[ \t]*")
            if not any(link.fullmatch(line) for line in prose):
                raise ValueError(f"Full changelog must link to {CHANGELOG.format(tag=tag)}")


def main(args):
    tag = args[0] if args else ""
    match = TAG.fullmatch(tag)
    path = Path(f"release-notes/{match[1]}.md") if match else None
    try:
        if len(args) != 1 or path is None:
            raise ValueError("expected one stable tag of the form vX.Y.Z")
        validate(path, tag)
    except (OSError, ValueError) as error:
        expected = path if path is not None else "release-notes/X.Y.Z.md"
        print(f"Release notes for {tag!r} ({expected}): {error}", file=sys.stderr)
        return 1

    print(path)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
