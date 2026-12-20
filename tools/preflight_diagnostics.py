"""Complete Cargo streams normalized to source-owned warning occurrences."""

from collections import defaultdict
from dataclasses import dataclass
import json
from pathlib import Path
import re
import tomllib

from preflight_input import Refusal, display
from preflight_source import Source, corresponding


def read_run(data, side):
    messages, finished = [], False
    try:
        lines = data.decode("utf-8").split("\n")
        if lines[-1] == "":
            lines.pop()
        for line in lines:
            record = json.loads(line, parse_constant=lambda _: (_ for _ in ()).throw(ValueError()))
            if not isinstance(record, dict) or finished:
                raise ValueError("unexpected record after trailer")
            reason = record.get("reason")
            if reason in ("compiler-artifact", "build-script-executed"):
                continue
            if reason == "build-finished":
                if record.get("success") is not True:
                    raise ValueError("build did not succeed")
                finished = True
                continue
            if reason != "compiler-message":
                raise ValueError("unknown record reason")
            message = record["message"]
            if (message["level"] != "warning" or not isinstance(message["code"]["code"], str)
                    or not isinstance(message["message"], str)
                    or not isinstance(message["spans"], list)
                    or not any(s.get("is_primary") is True for s in message["spans"])):
                raise ValueError("invalid warning")
            for span in message["spans"]:
                if (not isinstance(span["file_name"], str)
                        or type(span["is_primary"]) is not bool
                        or any(type(span[k]) is not int or span[k] < 1
                               for k in ("line_start", "column_start"))):
                    raise ValueError("invalid source position")
            if not isinstance(record["package_id"], str) or not isinstance(record["target"], dict):
                raise ValueError("invalid package/target")
            messages.append(record)
    except (ValueError, UnicodeError, KeyError, TypeError, AttributeError) as error:
        raise Refusal(f"diagnostic stream {side}: {error}") from None
    if not finished:
        raise Refusal(f"diagnostic stream {side}: missing successful build-finished")
    return messages


@dataclass
class Occurrence:
    key: tuple
    anchors: tuple
    location: str
    message: str


class Normalizer:
    def __init__(self, root, renames=None):
        self.root = root.resolve()
        self.renames = renames or {}
        self.sources = {}

    def path(self, value):
        path = Path(value)
        resolved = (path if path.is_absolute() else self.root / path).resolve()
        if not resolved.is_relative_to(self.root) or not resolved.is_file():
            raise Refusal(f"diagnostic source {display(value)}: not a snapshot source file")
        return resolved.relative_to(self.root).as_posix()

    def mapped(self, path):
        return self.renames.get(path, path)

    def source(self, path):
        if path not in self.sources:
            self.sources[path] = Source((self.root / path).read_bytes(), path)
        return self.sources[path]

    def target(self, record):
        target = record["target"]
        try:
            manifest = self.path(record["manifest_path"])
            package = tomllib.loads((self.root / manifest).read_text())["package"]
            package_version = package["version"]
            if not isinstance(package["name"], str) or not isinstance(package_version, str):
                raise ValueError("nonliteral package identity")
            name = target["name"]
            kind = tuple(target["kind"])
            if not isinstance(name, str) or not kind or any(not isinstance(x, str) for x in kind):
                raise ValueError("invalid target kind/name")
            source = self.path(target["src_path"])
            version_key = None if manifest == "Cargo.toml" else package_version
            return (package["name"], version_key, self.mapped(manifest), kind, name,
                    self.mapped(source), target["edition"], target["test"], target["doctest"])
        except (KeyError, TypeError, ValueError, tomllib.TOMLDecodeError) as error:
            raise Refusal(f"diagnostic target: {error}") from None

    def occurrence(self, record):
        message = record["message"]
        code, target = message["code"]["code"], self.target(record)
        primary = [s for s in message["spans"] if s["is_primary"]]
        if code == "clippy::duplicate_mod":
            vector, anchors = self.duplicate(record, primary)
        else:
            vector, anchors = [], []
            for span in primary:
                path = self.path(span["file_name"])
                if span.get("expansion") is not None:
                    raise Refusal(f"diagnostic source {display(path)}: expanded source lacks unique ordinary owner")
                anchor = self.source(path).anchor(span.get("byte_start"), span.get("byte_end"))
                vector.append((self.mapped(path), anchor.key))
                anchors.append(anchor)
        first = primary[0]
        location = f"{display(first['file_name'])}:{first['line_start']}:{first['column_start']}"
        return Occurrence((code, target, tuple(vector)), tuple(anchors), location, message["message"])

    def duplicate(self, record, spans):
        text = record["message"]["message"]
        match = re.fullmatch(r"file is loaded as a module multiple times: `([^`]+)`", text)
        if not match:
            raise Refusal("duplicate module diagnostic: unsupported message template")
        loaded = self.path(match[1])
        target = self.path(record["target"]["src_path"])
        sites = []

        def walk(path, chain, active, spelling=None):
            spelling = spelling or path
            if path in active:
                raise Refusal(f"module load graph {display(path)}: cycle")
            source = self.source(path)
            for owner in source.owners[1:]:
                identity = owner.key[-1]
                if not isinstance(identity, tuple) or identity[0] != "mod":
                    continue
                if source.values[owner.body] != ";":
                    continue
                prefix = source.values[owner.start:owner.body]
                paths = [prefix[i + 2] for i, word in enumerate(prefix[:-2])
                         if word == "path" and prefix[i + 1] == "="]
                if len(paths) > 1:
                    raise Refusal(f"module load graph {display(path)}: conditional path is ambiguous")
                inline = [x[1] for x in owner.key[1:-1] if isinstance(x, tuple) and x[0] == "mod"]
                if paths:
                    try:
                        relative = json.loads(paths[0])
                    except (ValueError, TypeError):
                        raise Refusal(f"module load graph {display(path)}: nonliteral path") from None
                    parent = self.root / path
                    child = parent.parent.joinpath(*inline, relative).resolve()
                    child_spelling = str(Path(spelling).parent.joinpath(*inline, relative))
                    choices = [child] if child.is_file() else []
                else:
                    parent = self.root / path
                    base_dir = parent.parent if path == target or parent.name == "mod.rs" else parent.with_suffix("")
                    base_dir = base_dir.joinpath(*inline)
                    choices = [p for p in (base_dir / (identity[1] + ".rs"), base_dir / identity[1] / "mod.rs") if p.is_file()]
                    spelling_dir = Path(spelling).parent if path == target or parent.name == "mod.rs" else Path(spelling).with_suffix("")
                    if len(choices) == 1:
                        child_spelling = str(spelling_dir.joinpath(*inline, identity[1] + ".rs" if choices[0].name != "mod.rs" else identity[1] + "/mod.rs"))
                if not choices:
                    # Inactive platform modules have no load in this target.
                    if "cfg" in prefix:
                        continue
                    raise Refusal(f"module load graph {display(path)}: unresolved {identity[1]}")
                if len(choices) != 1 or not choices[0].is_relative_to(self.root):
                    raise Refusal(f"module load graph {display(path)}: nonunique or foreign module")
                child_path = choices[0].relative_to(self.root).as_posix()
                token = next(i for i in range(owner.start, owner.body) if source.values[i] == "mod")
                anchor = source.anchor(source.tokens[token].start, source.tokens[owner.body].end)
                link = (self.mapped(path), anchor.key)
                if child_path == loaded:
                    sites.append((spelling, chain + (link,), anchor))
                else:
                    walk(child_path, chain + (link,), active | {path}, child_spelling)

        walk(target, (), set())
        vector, anchors, remaining = [], [], list(sites)
        for span in spans:
            self.path(span["file_name"])
            parent = span["file_name"]
            if Path(parent).is_absolute():
                parent = str(Path(parent).relative_to(self.root))
            matches = [s for s in remaining if s[0] == parent]
            if len(matches) > 1 and span.get("text"):
                ordinary = self.source(self.path(parent)).anchor(span.get("byte_start"), span.get("byte_end"))
                matches = [s for s in matches if s[2].owner == ordinary.owner]
            if len(matches) != 1:
                raise Refusal(f"duplicate module diagnostic: ambiguous source load sites for {display(parent)}")
            site = matches[0]
            remaining.remove(site)
            vector.append((self.mapped(loaded), site[1]))
            anchors.append(site[2])
        if remaining or len(sites) < 2:
            raise Refusal("duplicate module diagnostic: inconsistent source load set")
        return vector, anchors


def compare(base, candidate):
    available = defaultdict(list)
    for occurrence in base:
        available[occurrence.key].append(occurrence)
    new = []
    for occurrence in candidate:
        choices = available[occurrence.key]
        matched = next((old for old in choices if all(corresponding(a, b)
                       for a, b in zip(old.anchors, occurrence.anchors))), None)
        if matched is None:
            new.append(occurrence)
        else:
            choices.remove(matched)
    for occurrence in new:
        print(f"preflight: new-diagnostic-debt: {occurrence.location}: {occurrence.key[0]}: "
              f"{display(occurrence.message)}; repair: fix this diagnostic in its source owner")
    print(f"identified diagnostics: base={len(base)} candidate={len(candidate)} new={len(new)}")
    return 1 if new else 0
