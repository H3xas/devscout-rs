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
