"""Parse the shell shapes used by the benchmark without running them."""

import re
import shlex
from dataclasses import dataclass


class ShellError(ValueError):
    pass


_TOKEN = re.compile(r'''(?P<space>[^\S\n]+)|(?P<op>\n|&&|\|\||;|\||&>>?|[0-9]*(?:>>|>&|<&|>|<))|(?P<word>(?:\\[^\n]|'[^']*'|"(?:\\.|[^"\\])*"|[^\s;|&<>()'"\\])+ )''', re.X)
_EXPANSION = re.compile(r'''\\.|'[^']*'|\$|`''')
_CONNECTORS = {';', '\n', '&&', '||', '|'}


@dataclass(frozen=True)
class Word:
    raw: str
    value: str

    @property
    def expands(self):
        return any(match.group() in {'$', '`'} for match in _EXPANSION.finditer(self.raw))


@dataclass(frozen=True)
class Redirect:
    operator: str
    target: Word

    @property
    def duplicates(self):
        return self.operator.endswith(('>&', '<&')) and re.fullmatch(r'[0-9]+', self.target.value) is not None

    @property
    def literal_null_output(self):
        return (self.operator.endswith('>') and not self.target.expands
                and self.target.value == '/dev/null')


@dataclass(frozen=True)
class Command:
    words: tuple[Word, ...]
    redirects: tuple[Redirect, ...]
    following: str = ''


def _tokens(text):
    offset = 0
    while offset < len(text):
        match = _TOKEN.match(text, offset)
        if match is None:
            raise ShellError('unsupported shell token')
        offset = match.end()
        if match.lastgroup == 'word':
            raw = match.group()
            if raw.startswith('#') or '\x00' in raw:
                raise ShellError('unsupported shell word')
            yield Word(raw, shlex.split(raw)[0])
        elif match.lastgroup == 'op':
            yield match.group()


def commands(text):
    if not isinstance(text, str) or not text.strip():
        raise ShellError('missing shell command')
    parsed = []
    args, redirects = [], []
    tokens = iter(_tokens(text.strip()))
    for token in tokens:
        if isinstance(token, Word):
            args.append(token)
        elif token in _CONNECTORS:
            if not args:
                if token == '\n' and parsed and not redirects:
                    continue
                raise ShellError('missing command before shell operator')
            parsed.append(Command(tuple(args), tuple(redirects), token))
            args, redirects = [], []
        else:
            target = next(tokens, None)
            if not isinstance(target, Word):
                raise ShellError('missing redirect target')
            redirects.append(Redirect(token, target))
    if args:
        parsed.append(Command(tuple(args), tuple(redirects)))
    elif redirects or not parsed or parsed[-1].following not in {';', '\n'}:
        raise ShellError('missing command after shell operator')
    return parsed


def replay_commands(text):
    """Expand a bounded literal-list loop into commands with a static binding."""
    parsed = commands(text)
    pending = iter(parsed)
    for cmd in pending:
        if cmd.words[0].value != 'for':
            yield cmd, None
            continue
        words = cmd.words
        if (len(words) < 4 or len(words) > 67 or cmd.redirects or cmd.following not in {';', '\n'}
                or not re.fullmatch(r'[A-Za-z_][A-Za-z_0-9]*', words[1].raw) or words[2].raw != 'in'
                or any(word.expands or not word.value or re.search(r'[*?\[\]~{}\\]', word.raw)
                       for word in words[3:])):
            raise ShellError('unsupported literal loop list')
        start = next(pending, None)
        if not start or start.words[0].raw != 'do' or len(start.words) < 2:
            raise ShellError('unsupported literal loop body')
        body = [Command(start.words[1:], start.redirects, start.following)]
        for item in pending:
            if item.words[0].raw == 'done':
                if (len(item.words) != 1 or item.redirects or item.following not in {'', ';', '\n'}
                        or body[-1].following not in {';', '\n'}):
                    raise ShellError('unsupported literal loop ending')
                break
            body.append(item)
            if len(body) > 16:
                raise ShellError('literal loop body exceeds replay bound')
        else:
            raise ShellError('literal loop has no ending')
        if any(item.words[0].value in {'for', 'do', 'done'} for item in body):
            raise ShellError('nested literal loop')
        for value in words[3:]:
            for item in body:
                yield item, (words[1].value, value.value)


def replay_word(word, binding):
    name, literal = binding
    pattern = re.compile(r'\$(?:\{' + re.escape(name) + r'\}|' + re.escape(name) + r'(?![\w]))')
    if ('\\' in word.raw or "'" in word.raw or '"' in word.raw.strip('"')
            or not pattern.search(word.value) or '$' in pattern.sub('', word.value)
            or re.search(r'[`*?\[\]~]', word.raw)):
        raise ShellError('unsupported literal loop expansion')
    value = pattern.sub(lambda _: literal, word.value)
    if value.startswith('-'):
        raise ShellError('literal loop expansion produces an option')
    return Word(shlex.quote(value), value)
