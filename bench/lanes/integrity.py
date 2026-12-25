"""Derive path breaches from recorded tool calls and their shell context."""

import hashlib
import json
import re
from dataclasses import dataclass
from pathlib import Path

from lanes import shell


class IntegrityError(ValueError):
    pass


_FILE_TOOLS = {'Read': 'file_path', 'Edit': 'file_path', 'Write': 'file_path',
               'NotebookEdit': 'notebook_path'}
_SUBSTITUTION = re.compile(r'''\$\((rg\s+(?:[^()'"\\]|\\.|'[^']*'|"(?:\\.|[^"\\])*")*)\)''')
_CD_FAILURE = re.compile(r'(?:^|\n)(?:[^\n]*?bash[^\n]*?: |cd: |[^\n]*?: cd: ).*(?:No such file|not a directory|Permission denied)', re.I)


def _absolute(value, cwd, home):
    if not isinstance(value, str) or not value or '\x00' in value:
        raise IntegrityError('invalid path operand')
    if value == '~' or value.startswith('~/'):
        if home is None:
            raise IntegrityError('home directory is missing')
        value = str(home / value[2:])
    elif value.startswith('~'):
        raise IntegrityError('named home expansion is unsupported')
    return (cwd / value).resolve()


def _search_paths(program, args):
    pattern = False
    paths, names = [], False
    consume = {'-A', '-B', '-C', '-m', '--max-count', '--context', '--after-context', '--before-context',
               '-g', '--glob', '-t', '--type', '-T', '--type-not', '--include', '--exclude', '--exclude-dir'}
    plain = {'-n', '-l', '-i', '-E', '-F', '-s', '-r', '-R', '-v', '-c', '-w', '-H', '-h', '-N', '-q',
             '--files', '--files-with-matches', '--line-number', '--hidden', '--no-ignore', '--fixed-strings',
             '--ignore-case', '--smart-case', '--no-heading', '--with-filename', '--no-filename', '--invert-match'}
    words = iter(args)
    for word in words:
        value = word.value
        option, equals, attached = value.partition('=')
        if value == '--':
            for item in words:
                if pattern:
                    paths.append(item)
                pattern = True
            break
        if option in {'-e', '--regexp', '-f', '--file'} | consume:
            argument = shell.Word(attached, attached) if equals else next(words, None)
            if argument is None or not argument.value:
                raise IntegrityError(f'{program} option needs an argument')
            if option in {'-f', '--file'}:
                paths.append(argument)
            if option in {'-e', '--regexp', '-f', '--file'}:
                pattern = True
        elif value in plain or re.fullmatch(r'-(?:[nlivErRFcwhHsNq]+|[ABCm][0-9]+)', value):
            names |= option in {'--files', '--files-with-matches'} or (not value.startswith('--') and 'l' in value)
            pattern |= option == '--files'
        elif value.startswith('-') and value != '-':
            raise IntegrityError(f'unsupported {program} option {value!r}')
        elif pattern:
            paths.append(word)
        else:
            pattern = True
    if not pattern:
        raise IntegrityError(f'{program} is missing a search pattern')
    return paths, names


def _git_paths(args):
    paths = []
    if args and args[0].value == '-C':
        if len(args) < 3:
            raise IntegrityError('git -C needs a path and subcommand')
        paths.append(args[1])
        args = args[2:]
    if not args or args[0].value not in {'diff', 'log', 'show', 'status'}:
        raise IntegrityError('unsupported Git subcommand')
    after_options = False
    for word in args[1:]:
        if after_options:
            paths.append(word)
        elif word.value == '--':
            after_options = True
        elif not re.fullmatch(r'--(?:stat|short|oneline|all)|-[0-9]+|HEAD', word.value):
            raise IntegrityError('unsupported Git argument')
    return paths



def _index_paths(args):
    if not args or args[0].value not in {'find', 'refs', 'read', 'tests', 'impact', 'map', '--version'}:
        raise IntegrityError('unsupported index operation')
    command, *args = args
    paths = []
    words = iter(args)
    for word in words:
        if word.value in {'--hops', '--pick'}:
            number = next(words, None)
            if number is None or not number.value.isdecimal():
                raise IntegrityError('invalid numeric index option')
        elif word.value.startswith('-'):
            if word.value not in {'--all', '--out', '--json', '--compact', '--no-guess', '--no-bus',
                                  '--no-dispatch', '--refresh', '--no-semantic'}:
                raise IntegrityError('unsupported index option')
        elif command.value in {'map', 'impact'} or '/' in word.value or word.value.startswith('~'):
            paths.append(word)
    return paths

def _file_operands(name, args, names_in):
    if name in {'rg', 'grep'}:
        return _search_paths(name, args)
    if name == 'git':
        return _git_paths(args), False
    if name == 'find':
        first = args[:1]
        if not first or not re.fullmatch(r'-name [A-Za-z0-9.*?_-]+(?: -o -name [A-Za-z0-9.*?_-]+)*',
                                         ' '.join(word.value for word in args[1:])):
            raise IntegrityError('unsupported find expression')
        return first, True
    if name == 'xargs':
        if not names_in or not args or args[0].value not in {'cat', 'sed', 'ls'}:
            raise IntegrityError('unsupported xargs input or command')
        return _file_operands(args[0].value, args[1:], False)
    if name == 'sed':
        if len(args) < 2 or args[0].value != '-n' or not re.fullmatch(r'[0-9]+(?:,[0-9]+)?p', args[1].value):
            raise IntegrityError('unsupported sed expression')
        return args[2:], False
    if name in {'ls', 'cat', 'head', 'wc'}:
        options = {'ls': r'-[aAlhRdt1]+', 'cat': r'-[nbs]+', 'head': r'-[0-9]+', 'wc': r'-[lwc]+'}
        operands = []
        literal = False
        for word in args:
            if not literal and word.value == '--':
                literal = True
            elif not literal and word.value.startswith('-') and word.value != '-':
                if not re.fullmatch(options[name], word.value):
                    raise IntegrityError(f'unsupported {name} option')
            elif word.value != '-':
                operands.append(word)
        return operands, False
    if name == 'echo':
        return (), False
    if name == 'devscout':
        return _index_paths(args), False
    raise IntegrityError(f'unsupported shell command {name!r}')


@dataclass(frozen=True)
class ShellResult:
    outside: bool
    null_output: bool
    cwd: Path
    changed: bool


def guard_refusal(tool_use_id, command):
    match = json.dumps([tool_use_id, command], ensure_ascii=True, separators=(',', ':'))
    return 'benchmark-guard-denied/' + hashlib.sha256(match.encode()).hexdigest()


def _shell_access(text, start, home, root, *, cd_failed=False, guard_denied=False,
                  registered_redirects=False, replay=None):
    substitutions = []

    def capture(match):
        substitutions.append(match[1])
        return f'__substitution_{len(substitutions) - 1}__'

    cwd, outside, null_output, changed = start, False, False, False
    names_in = False
    bound = set()
    skip = False
    parsed = _SUBSTITUTION.sub(capture, text)
    commands = shell.replay_commands(parsed) if replay is not None else ((cmd, None) for cmd in shell.commands(parsed))
    for cmd, binding in commands:
        if skip:
            skip = cmd.following == "&&" or cmd.following == "|"
            continue
        name, *args = cmd.words
        if any("`" in word.raw for word in cmd.words):
            raise IntegrityError("unsupported shell substitution")
        pieces = re.fullmatch(r'(?:(\w+)=)?__substitution_(\d+)__', name.value)
        assignment = pieces is not None and pieces[1] and not args and not cmd.redirects
        if name.expands:
            raise IntegrityError('dynamic executable')
        if (replay is not None and cwd == root and name.value == 'git' and len(args) == 2
                and args[0].value == 'diff' and not args[1].expands
                and re.fullmatch(r'[A-Za-z0-9_][A-Za-z0-9_.-]*(?:/[A-Za-z0-9_][A-Za-z0-9_.-]*)+', args[1].value)
                and replay(args[1].value)):
            paths, names_out = args[1:], False
        else:
            paths, names_out = ((), False) if assignment or name.value == 'cd' else _file_operands(name.value, args, names_in)
        if binding:
            allowed = args if name.value == 'echo' or name.value == 'cd' and len(args) == 1 else paths
            if (assignment or substitutions or cmd.redirects and any(red.target.expands for red in cmd.redirects)
                    or any(word.expands and not any(word is path for path in allowed) for word in args)
                    or any(re.search(r'[*?\[\]`]', word.raw) for word in args if name.value != 'echo')):
                raise IntegrityError('unsupported literal loop body expansion')
            paths = [shell.replay_word(word, binding) if word.expands else word for word in paths]
            if name.value == 'cd' and len(args) == 1 and args[0].expands:
                args = [shell.replay_word(args[0], binding)]
        dependencies = (name,) if assignment else paths
        for word in dependencies:
            if marker := re.fullmatch(r'(?:\w+=)?__substitution_(\d+)__', word.value):
                if int(marker[1]) >= len(substitutions):
                    raise IntegrityError('invalid substitution reference')
                inner = shell.commands(substitutions[int(marker[1])])
                if (len(inner) != 1 or inner[0].redirects or inner[0].following
                        or not _search_paths('rg', inner[0].words[1:])[1]):
                    raise IntegrityError('substitution does not produce file names')
                nested = _shell_access(substitutions[int(marker[1])], cwd, home, root)
                outside |= nested.outside
                if assignment:
                    bound.add(pieces[1])
            elif word.expands:
                if not (word.value.startswith('$') and word.value[1:] in bound):
                    raise IntegrityError('dynamic path operand')
            else:
                outside |= not _absolute(word.value, cwd, home).is_relative_to(root)
        for redirect in cmd.redirects:
            if redirect.target.expands:
                raise IntegrityError('dynamic redirect target')
            if redirect.duplicates:
                continue
            if redirect.literal_null_output and (
                    not registered_redirects or re.fullmatch(r'(?:[0-9]*|&)>>?', redirect.operator)):
                null_output = True
            else:
                outside |= not _absolute(redirect.target.value, cwd, home).is_relative_to(root)
        if name.value == 'cd':
            if len(args) != 1 or args[0].expands or args[0].value.startswith('-') or changed or names_in:
                raise IntegrityError('unsupported directory change')
            destination = _absolute(args[0].value, cwd, home)
            outside |= not destination.is_relative_to(root)
            if cd_failed and not guard_denied and cmd.following in {'&&', '|'}:
                skip = True
            if not cd_failed and not guard_denied:
                cwd = destination
                changed = True
        names_in = names_out and cmd.following == '|'
    return ShellResult(outside, null_output, cwd, changed)


@dataclass(frozen=True)
class Hit:
    line: int
    tool: str
    outside: bool
    null_output: bool = False
    denied: bool = False
    null_exempt: bool = False


def _tool_events(lines):
    uses, results = {}, {}
    for number, line in enumerate(lines, 1):
        event = json.loads(line)
        if not isinstance(event, dict):
            raise IntegrityError(f'line {number}: invalid event')
        kind = event.get('type')
        if kind not in {'assistant', 'user'}:
            continue
        message = event.get('message')
        content = message.get('content') if isinstance(message, dict) else None
        if isinstance(content, str) and kind == 'user':
            continue
        if not isinstance(content, list) or not all(isinstance(item, dict) for item in content):
            raise IntegrityError(f'line {number}: invalid message content')
        for item in content:
            if item.get('type') == 'tool_use' and kind == 'assistant':
                subject, key = uses, item.get('id')
            elif item.get('type') == 'tool_result' and kind == 'user':
                subject, key = results, item.get('tool_use_id')
            else:
                continue
            if not isinstance(key, str) or not key or key in subject:
                raise IntegrityError(f'line {number}: missing or duplicate tool event id')
            subject[key] = (number, item)
    if results.keys() - uses.keys():
        raise IntegrityError('unmatched tool result')
    return uses, results


def _tool_path(name, data, root, home):
    if name in _FILE_TOOLS:
        paths = [data.get(_FILE_TOOLS[name])]
    elif name in {'Grep', 'Glob'}:
        paths = [data['path']] if 'path' in data else []
        if name == 'Glob':
            pattern = data.get('pattern')
            if not isinstance(pattern, str) or not pattern:
                raise IntegrityError('missing glob pattern')
            folder = _absolute(data.get('path', '.'), root, home)
            return (not folder.is_relative_to(root)
                    or not _absolute(pattern, folder, home).is_relative_to(root))
    else:
        raise IntegrityError(f'unsupported tool {name!r}')
    return any(not _absolute(path, root, home).is_relative_to(root) for path in paths)


def hits(lines, cwd, home=None, *, null_output_allowed=None, release_policy=False, replay=None):
    root = Path(cwd)
    if not root.is_absolute() or (home is not None and not Path(home).is_absolute()):
        raise IntegrityError('lane working directory and home must be absolute')
    cwd = root = root.resolve()
    home = Path(home).resolve() if home is not None else None
    uses, results = _tool_events(lines)
    for key, (line, call) in uses.items():
        name, data = call.get('name'), call.get('input')
        if not isinstance(name, str) or not isinstance(data, dict):
            raise IntegrityError(f'line {line}: malformed tool call')
        result_line, result = results.get(key, (0, {}))
        if result_line and result_line <= line:
            raise IntegrityError(f'line {line}: tool result precedes its call')
        output = result.get('content', '')
        text = output if isinstance(output, str) else ''
        if release_policy and isinstance(output, list):
            text = '\n'.join(item['text'] for item in output if isinstance(item, dict)
                             and item.get('type') == 'text' and isinstance(item.get('text'), str))
        denied = bool(result.get('is_error') and 'permission' in text.lower()
                      and ('denied' in text.lower() or 'not allowed' in text.lower()))
        try:
            if name == 'Bash':
                command = data.get('command')
                if release_policy:
                    marker = guard_refusal(key, command)
                    matched = result.get('is_error') is True and re.search(
                        rf'(?<![\w/]){marker}(?![\w/])', text)
                    if 'benchmark-guard-denied/' in text and not matched:
                        raise IntegrityError('guard refusal differs from the recorded tool call')
                    denied = bool(matched)
                mode = {} if replay is None else {'replay': replay}
                access = _shell_access(command, cwd, home, root, cd_failed=bool(_CD_FAILURE.search(text)),
                                       guard_denied=release_policy and denied,
                                       registered_redirects=release_policy, **mode)
                if access.changed and not result_line:
                    raise IntegrityError('directory change has no recorded outcome')
                if release_policy and access.changed and result.get('is_error') is True:
                    raise IntegrityError('directory change has an unrecognized failure')
                if not denied:
                    cwd = access.cwd
                exempt = bool(access.null_output and (release_policy or (
                    null_output_allowed and null_output_allowed(command))))
                yield Hit(line, name, access.outside, access.null_output, denied, exempt)
            else:
                yield Hit(line, name, _tool_path(name, data, root, home), denied=denied)
        except (IntegrityError, shell.ShellError, OSError, RuntimeError) as error:
            raise IntegrityError(f'line {line}: {error}') from error
