#!/usr/bin/env python3
"""Check source-relative Markdown destinations against the Git index, offline."""

from dataclasses import dataclass
import html
import os
from pathlib import Path
import posixpath
import re
import stat
import string
import subprocess
import sys
from urllib.parse import unquote_to_bytes


class CheckError(Exception):
    pass


@dataclass(frozen=True)
class Link:
    destination: str
    line: int


def display(value):
    return ascii(value) if any(ord(c) < 32 or 0xD800 <= ord(c) <= 0xDFFF for c in value) else value


def blank(text):
    return ''.join('\n' if c == '\n' else ' ' for c in text)


def code_end(text, start):
    run = len(text[start:]) - len(text[start:].lstrip('`'))
    match = re.search(r'(?<!`)`{' + str(run) + r'}(?!`)', text[start + run:])
    return start + run + match.end() if match else start


def mask_comments(line, start, original, state):
    chars = list(line)
    i = 0
    while i < len(line):
        if state['comment']:
            close = line.find('-->', i)
            end = len(line) if close < 0 else close + 3
            chars[i:end] = blank(line[i:end])
            state['comment'] = close < 0
            i = end
        elif start + i < state['code_until']:
            i = min(len(line), state['code_until'] - start)
        elif line[i] == '\\' and i + 1 < len(line) and line[i + 1] in string.punctuation:
            i += 2
        elif line[i] == '`':
            end = code_end(original, start + i)
            state['code_until'] = end
            i = max(i + 1, min(len(line), end - start))
        elif line.startswith('<!--', i):
            state['comment'] = True
        else:
            i += 1
    return ''.join(chars)


def block_text(text):
    result = []
    fence = None
    list_indent = 0
    paragraph = False
    state = {'comment': False, 'code_until': 0}
    offset = 0
    for line in text.splitlines(keepends=True):
        start = offset
        offset += len(line)
        content = re.sub(r'^(?: {0,3}>[ \t]?)+', '', line)
        item = re.match(r'^( {0,3})(?:[-+*]|\d+[.)])([ \t]+)', content)
        if item:
            list_indent = item.end()
            content = content[item.end():]
            paragraph = False
        elif list_indent and content.strip():
            indent = len(content) - len(content.lstrip(' '))
            if indent >= list_indent:
                content = content[list_indent:]
            else:
                list_indent = 0
        if fence:
            if re.match(r'^ {0,3}' + re.escape(fence[0]) + '{' + str(fence[1]) + r',}[ \t]*\n?$', content):
                fence = None
            result.append(blank(line))
            paragraph = False
            continue
        opening = re.match(r'^ {0,3}(`{3,}|~{3,})(.*)', content)
        if not state['comment'] and opening and (opening[1][0] != '`' or '`' not in opening[2]):
            fence = (opening[1][0], len(opening[1]))
            result.append(blank(line))
            paragraph = False
        elif not state['comment'] and (content.startswith('    ') or content.startswith('\t')) and not paragraph:
            result.append(blank(line))
        else:
            prefix_len = len(line) - len(content)
            line = mask_comments(line, start, text, state)
            content = line[prefix_len:]
            result.append(' ' * prefix_len + content)
            paragraph = bool(content.strip()) and not re.match(r'^ {0,3}(?:#{1,6}\s|[-*_]{3,}\s*$)', content)
    return ''.join(result)


def code_mask(text):
    result = list(text)
    i = 0
    while i < len(text):
        if text[i] == '\\' and i + 1 < len(text) and text[i + 1] in string.punctuation:
            i += 2
            continue
        end = code_end(text, i) if text[i] == '`' else i
        if end > i:
            result[i:end] = blank(text[i:end])
            i = end
        else:
            i += 1
    return ''.join(result)


def label_end(text, start):
    depth = 1
    i = start + 1
    while i < len(text):
        if text[i] == '\\' and i + 1 < len(text) and text[i + 1] in string.punctuation:
            i += 2
            continue
        if text[i] == '`':
            end = code_end(text, i)
            if end > i:
                i = end
                continue
        if text[i] == '[':
            depth += 1
        elif text[i] == ']':
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return None


def normalize_label(value):
    return ' '.join(value.split()).casefold()


def read_destination(text, start, *, inline):
    i = start
    while i < len(text) and text[i].isspace():
        i += 1
    begin = i
    if i >= len(text):
        raise CheckError('missing destination')
    if text[i] == '<':
        i += 1
        begin = i
        while i < len(text) and text[i] != '>':
            if text[i] in '<\n':
                raise CheckError('malformed angle destination')
            if text[i] == '\\' and i + 1 < len(text) and text[i + 1] in string.punctuation:
                i += 2
            else:
                i += 1
        if i >= len(text):
            raise CheckError('unterminated angle destination')
        destination = text[begin:i]
        i += 1
    else:
        depth = 0
        while i < len(text):
            c = text[i]
            if c == '\\' and i + 1 < len(text) and text[i + 1] in string.punctuation:
                i += 2
                continue
            if c.isspace() or (c == ')' and depth == 0):
                break
            if c in '<>':
                raise CheckError('unescaped angle in destination')
            if c == '(':
                depth += 1
            elif c == ')':
                depth -= 1
            i += 1
        if depth:
            raise CheckError('unbalanced destination parentheses')
        destination = text[begin:i]
    if not destination and not inline:
        raise CheckError('missing reference destination')
    after_destination = i
    while i < len(text) and text[i].isspace():
        i += 1
    if i > after_destination and i < len(text) and text[i] in '\"\'(':
        close = ')' if text[i] == '(' else text[i]
        i += 1
        while i < len(text) and text[i] != close:
            if text[i] == '\\' and i + 1 < len(text) and text[i + 1] in string.punctuation:
                i += 2
            else:
                i += 1
        if i >= len(text):
            raise CheckError('unterminated link title')
        i += 1
    elif not inline:
        i = after_destination
    if inline:
        while i < len(text) and text[i].isspace():
            i += 1
        if i >= len(text) or text[i] != ')':
            raise CheckError('missing link closing parenthesis or malformed title')
        return destination, i + 1
    end = text.find('\n', i)
    end = len(text) if end < 0 else end
    if text[i:end].strip():
        raise CheckError('malformed reference title')
    return destination, end


def read_links(original):
    original = original.replace('\r\n', '\n').replace('\r', '\n')
    text = block_text(original)
    definitions = code_mask(text)
    links = []
    refs = {}
    spans = []
    consumed = 0
    for match in re.finditer(r'^[ \t]*\[', definitions, re.MULTILINE):
        start = match.end() - 1
        if start < consumed:
            continue
        end = label_end(text, start)
        if end is None or end + 1 >= len(text) or text[end + 1] != ':':
            continue
        label = text[start + 1:end]
        if not label or label.startswith('^'):
            continue
        line = original.count('\n', 0, start) + 1
        try:
            destination, consumed = read_destination(text, end + 2, inline=False)
        except CheckError as error:
            raise CheckError(f'{line}: {error}') from error
        link = Link(destination, line)
        links.append(link)
        refs.setdefault(normalize_label(label), link)
        spans.append((match.start(), consumed))
    chars = list(text)
    for start, end in spans:
        chars[start:end] = blank(text[start:end])
    text = ''.join(chars)
    return links + read_inline(text, refs)


def read_inline(text, refs, line_offset=0):
    links = []
    i = 0
    while i < len(text):
        if text[i] == '\\' and i + 1 < len(text) and text[i + 1] in string.punctuation:
            i += 2
            continue
        if text[i] == '`':
            end = code_end(text, i)
            if end > i:
                i = end
                continue
        if text[i] != '[':
            i += 1
            continue
        end = label_end(text, i)
        if end is None:
            i += 1
            continue
        line = text.count('\n', 0, i) + 1 + line_offset
        after = end + 1
        label = text[i + 1:end]
        if after < len(text) and text[after] == '(':
            try:
                destination, after = read_destination(text, after + 1, inline=True)
            except CheckError as error:
                raise CheckError(f'{line}: {error}') from error
            links.append(Link(destination, line))
            links.extend(read_inline(label, refs, line - 1))
        else:
            if after < len(text) and text[after] == '[':
                ref_end = label_end(text, after)
                if ref_end is not None:
                    label = text[after + 1:ref_end] or label
                    after = ref_end + 1
            reference = refs.get(normalize_label(label))
            if reference:
                links.append(Link(reference.destination, line))
        i = after
    return links


def git_output(root, args, env=None):
    try:
        result = subprocess.run(['git', *args], cwd=root, env=env,
                                capture_output=True, check=True, timeout=30)
        return result.stdout
    except (OSError, subprocess.SubprocessError) as error:
        raise CheckError(f'cannot enumerate Git index: {error}') from error


def inventory(root):
    names = git_output(root, ['rev-parse', '--local-env-vars']).decode('ascii').splitlines()
    if not names or any(not re.fullmatch(r'GIT_[A-Z0-9_]+', n) for n in names):
        raise CheckError('cannot discover repository-local Git variables')
    env = os.environ.copy()
    for name in names:
        env.pop(name, None)
    top = os.fsdecode(git_output(root, ['rev-parse', '--show-toplevel'], env)).removesuffix('\n')
    if Path(top) != root.resolve():
        raise CheckError('checker must live at the root of a complete Git checkout')
    return parse_inventory(git_output(root, ['ls-files', '--stage', '-z'], env))


def parse_inventory(data):
    if data and not data.endswith(b'\0'):
        raise CheckError('unterminated Git index inventory')
    entries = {}
    for record in data.split(b'\0')[:-1]:
        try:
            header, path = record.split(b'\t', 1)
            mode, oid, stage = header.split(b' ')
            if mode not in (b'100644', b'100755', b'120000', b'160000') or stage != b'0':
                raise ValueError('unsupported mode or unmerged index')
            if not re.fullmatch(b'[a-f0-9]{40}|[a-f0-9]{64}', oid):
                raise ValueError('invalid object id')
            name = os.fsdecode(path)
            if not name or name.startswith('/') or any(p in ('', '.', '..') for p in name.split('/')) or name in entries:
                raise ValueError('invalid or duplicate path')
            entries[name] = mode.decode('ascii')
        except (ValueError, UnicodeError) as error:
            raise CheckError(f'malformed Git index inventory: {error}') from error
    return entries


def file_kind(root, name):
    current = root
    for part in name.split('/'):
        current = current / part
        try:
            mode = current.lstat().st_mode
        except FileNotFoundError:
            return None
        except OSError as error:
            raise CheckError(f'cannot inspect {display(name)}: {error}') from error
        if stat.S_ISLNK(mode):
            raise CheckError(f'symlink path is unsupported: {display(name)}')
        if current != root / name and not stat.S_ISDIR(mode):
            raise CheckError(f'non-directory ancestor: {display(name)}')
    if stat.S_ISREG(mode):
        return 'file'
    if stat.S_ISDIR(mode):
        return 'directory'
    raise CheckError(f'unsupported file kind: {display(name)}')


def markdown_unescape(value):
    def replace(match):
        token = match.group()
        if token.startswith('\\'):
            return token[1:]
        if token.startswith('&#') or token[1:] in html.entities.html5:
            return html.unescape(token)
        return token

    return re.sub(r'\\[!"#$%&\'()*+,\-./:;<=>?@\[\]\\^_`{|}~]|&(?:#[xX][0-9a-fA-F]{1,6}|#[0-9]{1,7}|[A-Za-z][A-Za-z0-9]+);',
                  replace, value)


def local_path(destination):
    value = markdown_unescape(destination)
    if not value or value.startswith(('#', '/', '?')) or re.match(r'^[A-Za-z][A-Za-z0-9+.-]*:', value):
        return None
    value = re.split(r'[?#]', value, maxsplit=1)[0]
    if re.search(r'%(?![0-9a-fA-F]{2})', value):
        raise CheckError('malformed percent encoding')
    try:
        decoded = unquote_to_bytes(value).decode('utf-8', errors='strict')
    except UnicodeError as error:
        raise CheckError('destination is not UTF-8') from error
    if '\0' in decoded:
        raise CheckError('NUL in destination')
    if decoded.startswith('/'):
        raise CheckError('decoded absolute path is unsupported')
    return decoded


def valid_destination(root, entries, source, destination):
    path = local_path(destination)
    if path is None:
        return True
    parts = posixpath.dirname(source).split('/') if posixpath.dirname(source) else []
    for part in path.split('/'):
        if part in ('', '.'):
            continue
        if part == '..':
            if not parts:
                return False
            parts.pop()
        else:
            parts.append(part)
            prefix = '/'.join(parts)
            if prefix in entries and entries[prefix] not in ('100644', '100755'):
                raise CheckError(f'unsupported tracked destination: {display(prefix)}')
            file_kind(root, prefix)
    name = posixpath.normpath(posixpath.join(posixpath.dirname(source), path))
    if name == '..' or name.startswith('../'):
        return False
    if name in entries and entries[name] not in ('100644', '100755'):
        raise CheckError(f'unsupported tracked destination: {display(name)}')
    kind = file_kind(root, name)
    if kind == 'file':
        return name in entries
    if kind == 'directory':
        prefix = '' if name == '.' else name + '/'
        descendants = [p for p in entries if p.startswith(prefix)]
        for p in descendants:
            if entries[p] in ('100644', '100755') and file_kind(root, p) == 'file':
                return True
        if any(entries[p] not in ('100644', '100755') for p in descendants):
            raise CheckError(f'unsupported directory content: {display(name)}')
    return False


def scan(root):
    entries = inventory(root)
    sources = [p for p in entries if p.lower().endswith('.md')]
    broken = []
    count = 0
    for source in sources:
        try:
            if entries[source] not in ('100644', '100755') or file_kind(root, source) != 'file':
                raise CheckError('tracked Markdown source is missing or not a regular file')
            text = (root / source).read_bytes().decode('utf-8', errors='strict')
            links = read_links(text)
            for link in links:
                count += 1
                try:
                    valid = valid_destination(root, entries, source, link.destination)
                except CheckError as error:
                    raise CheckError(f'{link.line}: {error}') from error
                if not valid:
                    broken.append(f'{display(source)}:{link.line}: broken relative link: {display(link.destination)}')
        except Exception as error:
            raise CheckError(f'{display(source)}:{error}') from error
    return len(sources), count, broken


def main(args=None, *, root=None):
    args = sys.argv[1:] if args is None else args
    try:
        if args:
            raise CheckError('usage: python3 tools/check-markdown-links.py (no arguments)')
        files, links, broken = scan(root or Path(__file__).resolve().parent.parent)
    except Exception as error:
        print(f'cannot check relative link: {error}', file=sys.stderr)
        return 2
    if broken:
        print('\n'.join(broken), file=sys.stderr)
        return 1
    print(f'relative links OK: {files} Markdown files, {links} destinations checked')
    return 0


if __name__ == '__main__':
    sys.exit(main())
