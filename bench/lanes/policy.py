"""Synchronous tool policy for the enforced agent-outcome round."""

import json
from pathlib import Path
import re
import shlex
import subprocess
import sys

# Isolated invocation imports only the copied session policy package.
if __name__ == '__main__':
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from lanes import integrity, shell

VERSION = 'agent-outcome-tools/1'
ARM_TOOLS = {
    'index': (('Bash', 'Read', 'Edit', 'Write'), ('devscout', 'ls')),
    'none': (('Bash', 'Read', 'Edit', 'Write', 'Grep', 'Glob'), ('rg', 'ls')),
    'void': ((), ()),
}
FILES = ('__init__.py', 'integrity.py', 'policy.py', 'shell.py')
HOOK_TIMEOUT = 10
CHECK_TIMEOUT = 3
_RUNNER = '''import json, subprocess, sys
try:
    payload = sys.stdin.buffer.read(262145)
    if len(payload) > 262144:
        raise ValueError('oversized tool request')
    result = subprocess.run([sys.executable, '-I', *sys.argv[2:]], input=payload,
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=int(sys.argv[1]),
                            env={'PATH': '/usr/bin:/bin', 'LANG': 'C'})
    if result.returncode:
        raise ValueError('tool policy failed')
    response = json.loads(result.stdout)['hookSpecificOutput']
    if response['hookEventName'] != 'PreToolUse' or response['permissionDecision'] not in ('allow', 'deny'):
        raise ValueError('invalid policy response')
    sys.stdout.buffer.write(result.stdout)
except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired):
    sys.exit(2)
'''


class PolicyError(ValueError):
    pass


def expected_tools():
    return {arm: {'tools': list(tools), 'bin': list(programs),
                  'allowed': [tool for tool in tools if tool != 'Bash']}
            for arm, (tools, programs) in ARM_TOOLS.items()}


def install(session):
    package = session / 'guard' / 'lanes'
    package.mkdir(parents=True, mode=0o700)
    for name in FILES:
        (package / name).write_bytes(Path(__file__).with_name(name).read_bytes())
    return package / 'policy.py'


def validate_install(session):
    package = session / 'guard' / 'lanes'
    for name in FILES:
        path = package / name
        if path.is_symlink() or path.read_bytes() != Path(__file__).with_name(name).read_bytes():
            raise PolicyError(f'session policy file {name} differs')


def hook(session, arm, clone, *, match_refusals=False):
    main = session / 'guard' / 'lanes' / 'policy.py'
    command = shlex.join([str(Path(sys.executable).absolute()), '-I', '-c', _RUNNER,
                          str(CHECK_TIMEOUT), str(main), arm, str(clone.resolve()), str(session / 'bin')])
    if match_refusals:
        command += ' --match-refusals'
    return {'PreToolUse': [{'hooks': [{'type': 'command', 'command': command + ' || exit 2',
                                      'timeout': HOOK_TIMEOUT}]}]}


def _constant(word):
    return not any(character in word.raw for character in '$`\n\r\x00')


def _local_path(word, clone):
    if not _constant(word) or any(character in word.value for character in '*?[]{}'):
        raise PolicyError('unsupported file operand')
    if not integrity._absolute(word.value, clone, None).is_relative_to(clone):
        raise PolicyError('file operand leaves the lane clone')


def _devscout(args, clone):
    if [word.value for word in args] == ['--version']:
        return
    if not args or args[0].value not in {'find', 'refs', 'read', 'impact', 'tests', 'map'}:
        raise PolicyError('unsupported index operation')
    command, *args = args
    flags = set() if command.value == 'find' else {'--json', '--compact', '--no-guess', '--no-bus', '--no-dispatch'}
    if command.value == 'refs':
        flags.update({'--out', '--all'})
    if command.value == 'map':
        flags = {'--refresh', '--no-semantic'}
    pos = 0
    arguments = iter(args)
    for word in arguments:
        if word.value in flags:
            continue
        if word.value == '--hops' and command.value == 'impact':
            hops = next(arguments, None)
            if hops is None or not re.fullmatch(r'[0-9]+', hops.value):
                raise PolicyError('missing or invalid hop count')
        elif word.value == '--pick' and command.value in {'refs', 'read', 'impact', 'tests'}:
            pick = next(arguments, None)
            if pick is None or not re.fullmatch(r'[0-9]+', pick.value):
                raise PolicyError('missing or invalid candidate index')
        elif word.value.startswith('-'):
            raise PolicyError('unsupported index flag')
        else:
            if command.value in {'map', 'impact'} or '/' in word.value or word.value.startswith('~'):
                _local_path(word, clone)
            pos += 1
    if pos == 0 and command.value != 'map':
        raise PolicyError('missing index argument')


def _program(words, allowed, clone, binaries):
    executable, *args = words
    name = executable.value
    if executable.raw != name or name not in allowed or not all(_constant(word) for word in args):
        raise PolicyError('unsupported executable or expansion')
    if name == 'devscout':
        _devscout(args, clone)
    else:
        paths, _ = integrity._file_operands(name, args, False)
        for path in paths:
            _local_path(path, clone)
    if binaries is None:
        target = name
    else:
        target = binaries / name
        if not target.is_symlink() or not target.resolve(strict=True).is_file():
            raise PolicyError('missing registered executable')
    return shlex.join([str(target), *(word.value for word in args)])


def _bash(command, allowed, clone, binaries):
    approved = []
    for part in shell.commands(command):
        if part.following not in {'', '\n', ';', '&&', '||'}:
            raise PolicyError('unsupported shell operator')
        rendered = _program(part.words, allowed, clone, binaries)
        for redirect in part.redirects:
            if redirect.literal_null_output and _constant(redirect.target):
                target = '/dev/null'
            elif redirect.duplicates and redirect.target.raw == redirect.target.value:
                target = redirect.target.value
            else:
                raise PolicyError('unsupported shell redirect')
            rendered += ' ' + redirect.operator + target
        approved.append(rendered + (' ' + part.following if part.following else ''))
    return ' '.join(approved)



def allows_null_output(command, arm, clone):
    try:
        _bash(command, ARM_TOOLS[arm][1], clone, None)
    except (ValueError, KeyError, OSError):
        return False
    return True

def evaluate(event, arm, clone, binaries):
    if not isinstance(event, dict) or event.get('hook_event_name') != 'PreToolUse':
        raise PolicyError('invalid hook event')
    tool, data = event.get('tool_name'), event.get('tool_input')
    tools, allowed = ARM_TOOLS[arm]
    if tool not in tools or not isinstance(data, dict):
        raise PolicyError('tool is outside its registered arm')
    if Path(event.get('cwd', '')).resolve() != clone:
        raise PolicyError('tool working directory differs from the lane clone')
    if tool == 'Bash':
        if data.get('run_in_background') or data.get('dangerouslyDisableSandbox'):
            raise PolicyError('unsupported Bash execution mode')
        return {**data, 'command': _bash(data.get('command'), allowed, clone, binaries)}
    if integrity._tool_path(tool, data, clone, None):
        raise PolicyError('file operand leaves the lane clone')
    return None


def main(argv):
    arm, clone, binaries, *mode = argv
    event = None
    try:
        event = json.load(sys.stdin)
        updated = evaluate(event, arm, Path(clone), Path(binaries))
    except (ValueError, KeyError, TypeError, OSError, RuntimeError) as error:
        reason = str(error)
        if mode == ['--match-refusals'] and isinstance(event, dict) and event.get('tool_name') == 'Bash':
            data, call_id = event.get('tool_input'), event.get('tool_use_id')
            if isinstance(call_id, str) and call_id and isinstance(data, dict):
                reason = f'{integrity.guard_refusal(call_id, data.get("command"))} {reason}'
        result = {'permissionDecision': 'deny', 'permissionDecisionReason': reason}
    else:
        result = {'permissionDecision': 'allow'}
        if updated is not None:
            result['updatedInput'] = updated
    print(json.dumps({'hookSpecificOutput': {'hookEventName': 'PreToolUse', **result}}))


if __name__ == '__main__':
    main(sys.argv[1:])
