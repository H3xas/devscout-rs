"""Conservative ordinary Rust source ownership and unchanged-anchor matching."""

from dataclasses import dataclass
from collections import Counter
import re

from preflight_input import Refusal, display


@dataclass(frozen=True)
class Token:
    text: str
    start: int
    end: int


def lex(data, path):
    try:
        text = data.decode("utf-8")
    except UnicodeError as error:
        raise Refusal(f"decode {display(path)}: {error}") from None
    offsets = [0]
    for char in text:
        offsets.append(offsets[-1] + len(char.encode("utf-8")))
    tokens, i = [], 0
    while i < len(text):
        start = i
        if text[i].isspace():
            i += 1
            continue
        if text.startswith("//", i):
            end = text.find("\n", i)
            i = len(text) if end < 0 else end
            if text.startswith(("///", "//!"), start) and not text.startswith("////", start):
                tokens.append(Token(text[start:i].rstrip("\r"), offsets[start], offsets[i]))
            continue
        if text.startswith("/*", i):
            depth, i = 1, i + 2
            while i < len(text) and depth:
                if text.startswith("/*", i):
                    depth, i = depth + 1, i + 2
                elif text.startswith("*/", i):
                    depth, i = depth - 1, i + 2
                else:
                    i += 1
            if depth:
                raise Refusal(f"Rust lexer {display(path)}: incomplete block comment")
            if text.startswith(("/**", "/*!"), start):
                tokens.append(Token(text[start:i].replace("\r\n", "\n"), offsets[start], offsets[i]))
            continue
        raw = re.match(r'(?:br|cr|r)(#*)"', text[i:])
        if raw:
            tail = '"' + raw[1]
            end = text.find(tail, i + len(raw[0]))
            if end < 0:
                raise Refusal(f"Rust lexer {display(path)}: incomplete raw string")
            i = end + len(tail)
        elif text[i] == '"' or text.startswith(('b"', 'c"'), i):
            i += 1 if text[i] == '"' else 2
            while i < len(text) and text[i] != '"':
                i += 2 if text[i] == "\\" else 1
            if i >= len(text):
                raise Refusal(f"Rust lexer {display(path)}: incomplete string")
            i += 1
        else:
            char = re.match(r"b?'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'", text[i:])
            word = re.match(r"(?:r#)?[^\W\d]\w*", text[i:], re.UNICODE)
            number = re.match(r"(?:0[xX][0-9a-fA-F_]+|0[oO][0-7_]+|0[bB][01_]+|"
                              r"[0-9][0-9_]*(?:\.(?!\.|[A-Za-z_])[0-9_]*)?(?:[eE][+-]?[0-9_]+)?)"
                              r"(?:[A-Za-z_]\w*)?", text[i:])
            if char:
                i += len(char[0])
            elif word:
                i += len(word[0])
            elif number:
                i += len(number[0])
            else:
                i += 1
        tokens.append(Token(text[start:i].replace("\r\n", "\n"), offsets[start], offsets[i]))
    return tokens


@dataclass
class Owner:
    key: tuple
    start: int
    end: int
    body: int


@dataclass
class Anchor:
    owner: tuple
    content: tuple
    interval: tuple
    owner_content: tuple
    occurrence: int

    @property
    def key(self):
        return self.owner, self.content, self.interval


class Source:
    def __init__(self, data, path):
        self.path, self.data = path, data
        self.tokens = lex(data, path)
        self.values = [t.text for t in self.tokens]
        self.pairs = {}
        stack = []
        for i, value in enumerate(self.values):
            if value in ("(", "[", "{"):
                stack.append(i)
            elif value in (")", "]", "}"):
                if not stack or self.values[stack[-1]] != {")": "(", "]": "[", "}": "{"}[value]:
                    raise Refusal(f"Rust delimiters {display(path)}: unbalanced {value}")
                start = stack.pop()
                self.pairs[start] = i
        if stack:
            raise Refusal(f"Rust delimiters {display(path)}: incomplete source")
        self.attributes = []
        for i, value in enumerate(self.values):
            if value == "#":
                start = i + 1
                inner = start < len(self.values) and self.values[start] == "!"
                start += int(inner)
                if start < len(self.values) and self.values[start] == "[":
                    self.attributes.append((i, self.pairs[start] + 1, inner))
        self.owners = [Owner(("crate",), 0, len(self.tokens), 0)]
        self._declarations(0, len(self.tokens), ("crate",))
        self._unique_names()

    def _unique_names(self):
        def ordinary(identity):
            if isinstance(identity, tuple) and isinstance(identity[-1], tuple) and identity[-1][0] == "conditions":
                return identity[:-1]
            return identity
        siblings = Counter((o.key[:-1], ordinary(o.key[-1])) for o in self.owners[1:])
        for owner in self.owners[1:]:
            original = owner.key
            owner.key = ("crate",) + tuple(ordinary(part) if siblings[(original[:i], ordinary(part))] == 1 else part
                                           for i, part in enumerate(original[1:], 1))

    def _declarations(self, start, end, parent):
        i, attached = start, start
        attrs = {a: b for a, b, _ in self.attributes}
        kinds = {"fn", "mod", "impl", "trait", "struct", "enum", "type", "const", "static", "use"}
        while i < end:
            value = self.values[i]
            if i in attrs:
                i = attrs[i]
                continue
            if value.startswith(("///", "//!", "/**", "/*!")) or value in ("pub", "unsafe", "async", "extern", "default"):
                if value == "pub" and i + 1 < end and self.values[i + 1] == "(":
                    i = self.pairs[i + 1] + 1
                    continue
                i += 1
                continue
            if value not in kinds:
                if value in ("(", "[", "{"):
                    i = self.pairs[i] + 1
                else:
                    i += 1
                attached = i
                continue
            kind, keyword = value, i
            if kind == "const" and i + 1 < end and self.values[i + 1] == "fn":
                i += 1
                continue
            j, body = i + 1, None
            while j < end:
                if self.values[j] == ";" or self.values[j] == "{" and kind != "use":
                    body = j
                    break
                if self.values[j] in ("(", "[") or self.values[j] == "{" and kind == "use":
                    j = self.pairs[j] + 1
                else:
                    j += 1
            if body is None:
                raise Refusal(f"Rust owner {display(self.path)}: incomplete {kind} declaration")
            finish = self.pairs[body] + 1 if self.values[body] == "{" else body + 1
            if kind in ("impl", "use"):
                identity = tuple(self.values[keyword:body])
            else:
                if keyword + 1 >= body or not re.fullmatch(r"(?:r#)?[^\W\d]\w*", self.values[keyword + 1]):
                    i, attached = keyword + 1, keyword + 1
                    continue
                identity = (kind, self.values[keyword + 1])
            conditions = []
            for a, b, inner in self.attributes:
                if inner or not attached <= a < b <= keyword:
                    continue
                values = self.values[a + 2:b - 1]
                if values and (values[0] == "cfg" or values[0] == "cfg_attr" and "cfg" in values[2:]):
                    conditions.append(tuple(values))
            if conditions:
                identity += (("conditions", tuple(conditions)),)
            key = parent + (identity,)
            self.owners.append(Owner(key, attached, finish, body))
            if self.values[body] == "{" and kind in ("mod", "impl", "trait", "fn"):
                self._declarations(body + 1, finish - 1, key)
            i, attached = finish, finish

    def owner_at(self, start, end):
        choices = [o for o in self.owners if o.start <= start and end <= o.end]
        if not choices:
            raise Refusal(f"source owner {display(self.path)}: no enclosing declaration")
        owner = min(choices, key=lambda o: (o.end - o.start, -len(o.key)))
        if sum(o.key == owner.key for o in self.owners) != 1:
            raise Refusal(f"source owner {display(self.path)}: ambiguous declaration {owner.key}")
        return owner

    def anchor(self, byte_start, byte_end):
        if type(byte_start) is not int or type(byte_end) is not int or not 0 <= byte_start <= byte_end <= len(self.data):
            raise Refusal(f"source span {display(self.path)}: invalid byte interval")
        indexes = [i for i, t in enumerate(self.tokens)
                   if t.end > byte_start and t.start < max(byte_end, byte_start + 1)]
        if not indexes:
            raise Refusal(f"source span {display(self.path)}: no ordinary token anchor")
        first, last = indexes[0], indexes[-1] + 1
        owner = self.owner_at(first, last)
        if owner.key == ("crate",) and not all(self.values[i].startswith(("//!", "/*!")) for i in indexes):
            raise Refusal(f"source owner {display(self.path)}: diagnostic lacks ordinary item owner")
        left, right = first, last
        if self.values[first].startswith(("///", "//!", "/**", "/*!")):
            while left > owner.start and self.values[left - 1].startswith(("///", "//!", "/**", "/*!")):
                left -= 1
            while right < owner.end and self.values[right].startswith(("///", "//!", "/**", "/*!")):
                right += 1
        elif first <= owner.body:
            left, right = owner.start, owner.body + 1
        else:
            while left > owner.body + 1 and self.values[left - 1] not in (";", "{", "}"):
                left -= 1
            while right < owner.end - 1 and self.values[right - 1] not in (";", "{", "}"):
                right += 1
        content = tuple(self.values[left:right])
        owner_content = tuple(self.values[owner.start:owner.end])
        occurrence = sum(tuple(self.values[k:k + len(content)]) == content
                         for k in range(owner.start, left))
        return Anchor(owner.key, content, (first - left, last - left), owner_content, occurrence)


def occurrences(sequence, part):
    return [i for i in range(len(sequence) - len(part) + 1) if sequence[i:i + len(part)] == part]


def corresponding(base, candidate):
    if base.key != candidate.key:
        return False
    if base.owner_content == candidate.owner_content:
        return base.occurrence == candidate.occurrence
    a = occurrences(base.owner_content, base.content)
    b = occurrences(candidate.owner_content, candidate.content)
    if len(a) != 1 or len(b) != 1:
        raise Refusal(f"ambiguous unchanged-token correspondence in owner {base.owner}")
    left, right = base.owner_content, candidate.owner_content
    forward = [[0] * (len(right) + 1) for _ in range(len(left) + 1)]
    backward = [[0] * (len(right) + 1) for _ in range(len(left) + 1)]
    for i, value in enumerate(left):
        for j, other in enumerate(right):
            forward[i + 1][j + 1] = forward[i][j] + 1 if value == other else max(forward[i][j + 1], forward[i + 1][j])
    for i in range(len(left) - 1, -1, -1):
        for j in range(len(right) - 1, -1, -1):
            backward[i][j] = backward[i + 1][j + 1] + 1 if left[i] == right[j] else max(backward[i + 1][j], backward[i][j + 1])
    optimum = forward[-1][-1]
    for offset in range(len(base.content)):
        i, wanted = a[0] + offset, b[0] + offset
        possible = [j for j in range(len(right)) if left[i] == right[j]
                    and forward[i][j] + 1 + backward[i + 1][j + 1] == optimum]
        skipped = any(forward[i][j] + backward[i + 1][j] == optimum for j in range(len(right) + 1))
        if skipped or possible != [wanted]:
            raise Refusal(f"ambiguous monotone unchanged-token correspondence in owner {base.owner}")
    return True
