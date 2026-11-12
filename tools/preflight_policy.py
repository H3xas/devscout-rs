"""Enforce base-owned lint declarations; report file sizes as review signals."""

from collections import Counter
from pathlib import Path
import re
import tomllib

from preflight_input import Refusal, Violation, display
from preflight_source import Source


LEVELS = {"allow": 0, "expect": 0, "warn": 1, "deny": 2, "forbid": 3}


def split_arguments(values):
    result, start, stack = [], 0, []
    for i, value in enumerate(values):
        if value in ("(", "[", "{"):
            stack.append(value)
        elif value in (")", "]", "}"):
            if not stack:
                raise Refusal("policy declaration: unbalanced arguments")
            stack.pop()
        elif value == "," and not stack:
            if i == start:
                raise Refusal("policy declaration: empty argument")
            result.append(values[start:i])
            start = i + 1
    if stack:
        raise Refusal("policy declaration: incomplete arguments")
    if start < len(values):
        result.append(values[start:])
    return result


def attribute_values(values):
    values = [v[2:] if re.fullmatch(r"r#[^\W\d]\w*", v) else v for v in values]
    return values[2:] if values[:2] == [":", ":"] else values


def lint_entries(values, vocabulary, conditions=()):
    values = attribute_values(values)
    if not values:
        raise Refusal("policy declaration: empty attribute")
    name = values[0]
    hidden_docs = name == "doc" and values[1:2] == ["("] and "hidden" in values[2:]
    if name in ("clippy", "automatically_derived") or hidden_docs:
        end = next((i for i, value in enumerate(values) if value in ("=", "(")), len(values))
        attribute = "doc(hidden)" if hidden_docs else "".join(values[:end])
        raise Refusal(f"unsupported lint configuration attribute {display(attribute)}; "
                      "repair: remove the attribute and use the base-owned lint/Clippy policy; "
                      "support for this form requires separate target-policy review")
    if name not in LEVELS and name != "cfg_attr":
        return []
    if len(values) < 4 or values[1] != "(" or values[-1] != ")":
        raise Refusal(f"policy declaration: malformed {name}")
    arguments = split_arguments(values[2:-1])
    if name == "cfg_attr":
        if len(arguments) < 2:
            raise Refusal("policy declaration: incomplete cfg_attr")
        condition = tuple(arguments[0])
        if not condition:
            raise Refusal("policy declaration: missing condition")
        return [entry for child in arguments[1:]
                for entry in lint_entries(child, vocabulary, conditions + (condition,))]
    result = []
    seen_reason = False
    for arg in arguments:
        if len(arg) == 3 and arg[0:2] == ["reason", "="] and arg[2].startswith(('"', 'r"', 'r#')):
            if seen_reason:
                raise Refusal("policy declaration: duplicate reason")
            seen_reason = True
            continue
        lint = "".join(arg).replace("-", "_")
        if seen_reason or not re.fullmatch(r"[a-z][a-z0-9_]*(?:::[a-z0-9_]+)?", lint):
            raise Refusal(f"policy declaration: malformed lint {display(lint)}")
        if vocabulary is not None and lint not in vocabulary:
            raise Refusal(f"policy declaration: unknown lint/group {display(lint)}")
        result.append((lint, name, conditions))
    if not result:
        raise Refusal(f"policy declaration: {name} has no lints")
    return result


def suppressions(tree, paths, vocabulary, renames=None):
    result = Counter()
    renames = renames or {}
    for path in paths:
        if not (path.endswith(".rs") and (path.startswith(("src/", "tests/", "examples/", "benches/")) or path == "build.rs")):
            continue
        if "tests/data/" in path:
            continue
        source = Source((tree / path).read_bytes(), path)
        owner_conditions = {}
        for a, b, inner in source.attributes:
            values = attribute_values(source.values[a + (3 if inner else 2):b - 1])
            if values and (values[0] == "cfg" or values[0] == "cfg_attr" and "cfg" in values[2:]):
                if len(values) < 4 or values[1] != "(" or values[-1] != ")":
                    raise Refusal(f"policy condition {display(path)}: malformed cfg")
                cfg_owner = source.owners[0] if inner else source.owner_at(a, b)
                owner_conditions.setdefault(cfg_owner.key, []).append(tuple(values if values[0] == "cfg_attr" else values[2:-1]))
        for start, end, inner in source.attributes:
            opening = start + (3 if inner else 2)
            try:
                entries = lint_entries(source.values[opening:end - 1], vocabulary)
            except Refusal as error:
                raise Refusal(f"policy {display(path)}: {error}") from None
            if not entries:
                continue
            if inner:
                owners = [o for o in source.owners if o.body < start < o.end - 1]
                owner = min(owners, key=lambda o: (o.end - o.start, -len(o.key))) if owners else source.owners[0]
                scope = ("inner", owner.key)
            else:
                owner = source.owner_at(start, end)
                after = end
                while after < len(source.values) and source.values[after].startswith(("///", "//!")):
                    after += 1
                for a, b, _ in source.attributes:
                    if a == after:
                        after = b
                finish = after
                while finish < len(source.values) and source.values[finish] not in ("{", ";", "=", ","):
                    finish += 1
                if after == finish or finish >= len(source.values):
                    raise Refusal(f"policy scope {display(path)}: unsupported attribute owner")
                scope = ("outer", owner.key, tuple(source.values[after:finish]))
            for lint, level, condition in entries:
                inherited = tuple(c for key, conditions in owner_conditions.items()
                                  if owner.key[:len(key)] == key for c in conditions)
                members = vocabulary[lint] if isinstance(vocabulary, dict) else (lint,)
                for member in members:
                    result[(renames.get(path, path), scope, inherited + condition, member, level)] += 1
    return result


def review_required(obj, reason):
    raise Violation(f"policy-review-required: {display(obj)}: {reason}; repair: remove or narrow the change, "
                    "or obtain separate target-policy review and incorporate that accepted policy into the comparison base")


def compare_suppressions(base, head):
    remaining = base.copy()
    for key, count in head.items():
        path, scope, condition, lint, level = key
        exact = min(count, remaining[key])
        remaining[key] -= exact
        count -= exact
        if not count:
            continue
        if level in ("allow", "expect"):
            for old in remaining:
                if (old[0:2] == key[0:2] and old[3:] == key[3:]
                        and condition[:len(old[2])] == old[2]):
                    used = min(count, remaining[old])
                    count -= used
                    remaining[old] -= used
            if count:
                review_required(f"{path} {scope} {lint}", "new, replaced or broadened suppression")
        weaker = sum(n for k, n in base.items() if k[:4] == key[:4] and LEVELS[k[4]] > LEVELS[level])
        if weaker:
            review_required(f"{path} {lint}", "weakened lint level")
    for key, count in base.items():
        if key[-1] in ("deny", "forbid", "warn") and head[key] < count:
            stronger = sum(n for k, n in head.items() if k[:2] == key[:2] and k[3] == key[3]
                           and key[2][:len(k[2])] == k[2] and LEVELS[k[4]] >= LEVELS[key[-1]]
                           and k != key)
            if stronger < count - head[key]:
                review_required(f"{key[0]} {key[3]}", "removed or changed enforcing lint declaration")


def read_toml(tree, name, optional=False):
    path = tree / name
    if optional and not path.exists():
        return None
    try:
        return tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeError, tomllib.TOMLDecodeError) as error:
        raise Refusal(f"policy {display(name)}: {error}") from None


def file_paths(tree):
    return sorted(p.relative_to(tree).as_posix() for p in tree.rglob("*") if p.is_file())


def check_policy(base_tree, candidate, vocabulary, renames=None):
    check_classifier(base_tree, candidate)
    for name in ("Cargo.toml",):
        a, b = read_toml(base_tree, name), read_toml(candidate, name)
        for field in ("lints", "workspace", "features", "profile"):
            if a.get(field) != b.get(field):
                review_required(f"{name} [{field}]", "changed compiler or lint configuration")
        for field in ("autolib", "autobins", "autoexamples", "autotests", "autobenches", "build"):
            if a.get("package", {}).get(field) != b.get("package", {}).get(field):
                review_required(f"{name} package.{field}", "changed compiler input selection")
        for kind in ("lib", "bin", "test", "bench", "example"):
            old_targets, new_targets = a.get(kind, []), b.get(kind, [])
            old_targets = [old_targets] if isinstance(old_targets, dict) else old_targets
            new_targets = [new_targets] if isinstance(new_targets, dict) else new_targets
            fields = ("test", "doctest", "bench", "harness", "required-features")
            old_policy = {t.get("name", kind): {k: t[k] for k in fields if k in t} for t in old_targets}
            for target in new_targets:
                policy = {k: target[k] for k in fields if k in target}
                if policy != old_policy.get(target.get("name", kind), {}):
                    review_required(f"{name} {kind} {target.get('name', kind)}", "changed target lint/feature applicability")
    for name in (".cargo/config", ".cargo/config.toml"):
        a, b = read_toml(base_tree, name, True), read_toml(candidate, name, True)
        if a != b:
            review_required(name, "changed Cargo producer configuration")
        if b:
            raise Refusal(f"policy {name}: repository Cargo overrides need producer qualification")
    for name in ("clippy.toml", ".clippy.toml"):
        a, b = read_toml(base_tree, name, True), read_toml(candidate, name, True)
        if a is None and b is None:
            continue
        a, b = a or {}, b or {}
        for field in set(a) | set(b):
            if a.get(field) == b.get(field):
                continue
            if field in ("too-many-lines-threshold", "cognitive-complexity-threshold"):
                if type(b.get(field)) is int and type(a.get(field)) is int and 0 < b[field] <= a[field]:
                    continue
            review_required(f"{name} {field}", "changed or raised enforcing compiler policy")
    for tree in (base_tree, candidate):
        ratchet = read_toml(tree, "tools/size-ratchet.toml")
        if set(ratchet) != {"allow_counts", "file_ceilings"}:
            raise Refusal("policy tools/size-ratchet.toml: unsupported fields")
        for table in ratchet.values():
            if not isinstance(table, dict) or any(type(v) is not int or v < 0 for v in table.values()):
                raise Refusal("policy tools/size-ratchet.toml: invalid advisory values")
    base = suppressions(base_tree, file_paths(base_tree), vocabulary, renames)
    head = suppressions(candidate, file_paths(candidate), vocabulary)
    compare_suppressions(base, head)
    print(f"base exception policy: {sum(base.values())} base declarations; {sum(head.values())} candidate declarations")


def check_classifier(base_tree, candidate):
    for name in (".claude/hooks/comment-hygiene.py",):
        a, b = base_tree / name, candidate / name
        if a.exists() and (not b.exists() or a.read_bytes() != b.read_bytes()):
            review_required(name, "classifier bytes differ from base authority")
    prefix_file = ".claude/hooks/comment-hygiene.allow"
    def prefixes(tree):
        path = tree / prefix_file
        if not path.exists():
            return set()
        values = {line.split("#", 1)[0].strip().upper() for line in path.read_text(encoding="utf-8").splitlines()}
        values.discard("")
        if any(not re.fullmatch(r"[A-Z][A-Z0-9_]*", p) for p in values):
            raise Refusal(f"policy {prefix_file}: malformed prefix")
        return values
    if not prefixes(candidate) <= prefixes(base_tree):
        review_required(prefix_file, "new scanner prefix exemption")


def sizes(tree):
    policy = read_toml(tree, "tools/size-ratchet.toml")
    for path in file_paths(tree):
        if not path.startswith("src/") or not path.endswith(".rs"):
            continue
        count = (tree / path).read_bytes().count(b"\n")
        ceiling = policy["file_ceilings"].get(path, 800)
        if count > 800 or count > ceiling:
            print(f"size advisory: {display(path)} has {count} lines (historical signal {ceiling}); "
                  "review cohesion and dependencies; file length alone does not fail")
