#!/usr/bin/env python3
"""Standalone scope and sign-off compatibility checks for a self-contained scanner."""

import argparse
import contextlib
import io
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

SCANNER = Path(__file__).resolve().parent.parent / 'comment-hygiene.py'
PROFILE = 'devscout-rs'
EXTENSIONS = ('rs', 'cs', 'ts', 'tsx', 'js', 'py', 'sh', 'yml', 'yaml', 'toml')


def creatable(paths):
    """The paths this platform can hold: Windows refuses a quote in a name and
    reads a backslash as a separator."""
    return tuple(p for p in paths if os.name != 'nt' or not set(p) & set('"\\'))


class Contract(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='hygiene-scope-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.env = dict(os.environ, GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL=os.devnull,
                        GIT_TERMINAL_PROMPT='0', PYTHONDONTWRITEBYTECODE='1')
        for key in tuple(self.env):
            if key.startswith(('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_CONFIG_COUNT')):
                del self.env[key]
        self.git('init', '-q')
        self.git('config', 'user.name', 'Example Contributor')
        self.git('config', 'user.email', 'contributor@example.invalid')
        self.git('config', 'core.hooksPath', str(self.root / 'no-hooks'))
        self.scanner = SCANNER

    def git(self, *args, data=None):
        result = subprocess.run(['git', *args], cwd=self.root, env=self.env, input=data,
                                text=True, capture_output=True, check=True)
        return result.stdout.strip()

    def run_scanner(self, *args, payload=None):
        return subprocess.run([sys.executable, '-B', str(self.scanner), *args],
                              cwd=self.root, env=self.env, text=True, capture_output=True,
                              input=json.dumps(payload) if payload is not None else None)

    def expect(self, result, code, stdout=None, stderr=None):
        self.assertEqual(result.returncode, code, (result.stdout, result.stderr))
        if stdout is not None:
            self.assertIn(stdout, result.stdout)
        if stderr is not None:
            self.assertIn(stderr, result.stderr)

    def hook(self, path, tool, text, deny):
        result = self.run_scanner(payload={'hook_event_name': 'PreToolUse', 'tool_name': tool,
                                          'tool_input': {'file_path': str(path), 'old_string': 'old',
                                                         'new_string': text, 'content': text}})
        self.expect(result, 2 if deny else 0)
        if deny:
            output = json.loads(result.stdout)['hookSpecificOutput']
            self.assertEqual(output['hookEventName'], 'PreToolUse')
            self.assertEqual(output['permissionDecision'], 'deny')
            self.assertIn('comment-hygiene:', output['permissionDecisionReason'])
            self.assertIn('comment-hygiene:', result.stderr)
        else:
            self.assertEqual((result.stdout, result.stderr), ('', ''))

    def write(self, path, content):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding='utf-8')
        return target

    def test_in_scope(self):
        self.check_utf8_source_path()
        self.write('.gitignore', 'ignored/\n')
        for ext in EXTENSIONS:
            prefix = '#' if ext in ('py', 'sh', 'yml', 'yaml', 'toml') else '//'
            bad, clean = prefix + ' item 7\n', prefix + ' Cache keys include the schema version.\n'
            for state in ('tracked', 'untracked', 'new', 'ignored'):
                path = f'{state}/source.{ext}'
                if state in ('tracked', 'untracked'):
                    self.write(path, bad)
                if state == 'tracked':
                    self.git('add', '--', path)
                    self.assertEqual(self.git('ls-files', '--', path), path)
                for spelling in (path, self.root / path):
                    for tool in ('Edit', 'Write'):
                        with self.subTest(ext=ext, state=state, tool=tool, path=str(spelling)):
                            self.hook(spelling, tool, bad, True)
                            self.hook(spelling, tool, clean, False)
                result = self.run_scanner('--scan', path)
                self.expect(result, 1 if state == 'tracked' else 0)
                if state == 'tracked':
                    self.assertIn(path + ':1: plan label:', result.stdout)
        for text in ('// Case a: detail', '// see src/example.rs:42', '// ZX-314',
                     '// Copilot', '// item 7', '// probes the cache'):
            for tool in ('Edit', 'Write'):
                self.hook('fixtures/source.rs', tool, text, True)
        self.write('untracked/source.rs', '// item 7\n')
        self.git('add', '--', 'untracked/source.rs')
        self.expect(self.run_scanner('--scan', 'untracked/source.rs'), 1, 'plan label')

    def assert_tracked(self, path):
        result = subprocess.run(['git', 'ls-files', '-z', '--', path], cwd=self.root,
                                env=self.env, capture_output=True, check=True)
        self.assertEqual(result.stdout, path.encode('utf-8') + b'\0')

    def check_utf8_source_path(self):
        paths = creatable(('source/naïve.rs', 'sourcé/ordinary.rs', 'source/double"quote.rs',
                           'source/back\\slash.rs', 'source/interior space.rs',
                           'source/ leading.rs'))
        self.write('source/ordinary.rs', '// Cache keys include the schema version.\n')
        self.git('add', '--', 'source/ordinary.rs')
        for quote_path in ('true', 'false'):
            self.git('config', 'core.quotePath', quote_path)
            for path in paths:
                with self.subTest(path=path, quote_path=quote_path):
                    self.write(path, '// item 7\n')
                    self.git('add', '--', path)
                    self.assert_tracked(path)
                    for spelling in (path, self.root / path):
                        for tool in ('Edit', 'Write'):
                            self.hook(spelling, tool, '// item 7\n', True)
                            self.hook(spelling, tool, '// Cache keys include the schema version.\n', False)
                        self.expect(self.run_scanner('--scan', str(spelling)), 1,
                                    path + ':1: plan label:')
                    self.expect(self.run_scanner('--scan'), 1, path + ':1: plan label:')
                    self.expect(self.run_scanner('--scan', 'source/ordinary.rs', path), 1,
                                path + ':1: plan label:')
                    self.write(path, '// Cache keys include the schema version.\n')
                    for selection in ((path,), (str(self.root / path),), ()):
                        self.expect(self.run_scanner('--scan', *selection), 0)

    def test_skipped_paths(self):
        self.scanner = self.write('.claude/hooks/comment-hygiene.py', SCANNER.read_text(encoding='utf-8'))
        skipped = ('.claude/hooks/comment-hygiene.py', 'tests/data/example.rs',
                   'nested/tests/data/example.py', 'operator notes=examples.md',
                   'tests/data/naïve.rs', 'operator naïve.md')
        controls = creatable(('tests/database/example.rs', 'tests/other/data/example.rs',
                              'fixtures/source.rs', 'mytests/data/example.rs',
                              'tests/datax/example.rs', 'fixtures/double"quote.rs'))
        for quote_path in ('true', 'false'):
            self.git('config', 'core.quotePath', quote_path)
            for path in (*skipped, *controls):
                if path != '.claude/hooks/comment-hygiene.py':
                    self.write(path, '# item 7\n' if path.endswith('.py') else '// item 7\n')
                self.git('add', '--', path)
                self.assert_tracked(path)
                for spelling in (path, self.root / path):
                    for tool in ('Edit', 'Write'):
                        self.hook(spelling, tool, '# item 7\n// item 7\n', path in controls)
                    result = self.run_scanner('--scan', str(spelling))
                    self.expect(result, 1 if path in controls else 0)
                    if path in controls:
                        self.assertIn('plan label', result.stdout)
                    else:
                        self.assertEqual((result.stdout, result.stderr), ('', ''))

    def commit(self, message, parents=()):
        tree = self.git('mktree', data='')
        args = ['commit-tree', tree]
        for parent in parents:
            args += ['-p', parent]
        return self.git(*args, data=message + '\n')

    def test_signoff(self):
        strict = PROFILE == 'devscout-rs'
        diagnostic = ('missing a conventional Signed-off-by trailer' if strict
                      else 'missing Signed-off-by trailer')
        messages = [('valid', 'Signed-off-by: Example Contributor <contributor@example.invalid>', 0),
                    ('missing', '', 1), ('bare', 'Signed-off-by:', 1),
                    ('empty', 'Signed-off-by:   ', 1),
                    ('name', 'Signed-off-by: someone', 1 if strict else 0),
                    ('address', 'Signed-off-by: Name <bad>', 1 if strict else 0),
                    ('placement', 'Signed-off-by: Name <name@example.invalid>\n\nLater prose.',
                     1 if strict else 0)]
        for label, trailer, expected in messages:
            root = self.commit('Change ' + label + '\n\n' + trailer)
            child = self.commit('Change ' + label + '\n\n' + trailer, (root,))
            for selection in (root, root + '..' + child):
                with self.subTest(message=label, selection=selection):
                    result = self.run_scanner('--require-signoff', selection)
                    self.expect(result, expected, diagnostic if expected else '')
                    self.assertEqual(result.stderr, '')
                    if not expected:
                        self.assertEqual(result.stdout, '')
        first = self.commit('Root\n\nSigned-off-by: Name <name@example.invalid>')
        left = self.commit('Left\n\nSigned-off-by: Name <name@example.invalid>', (first,))
        right = self.commit('Right\n\nSigned-off-by: Name <name@example.invalid>', (first,))
        merge = self.commit('Merge', (left, right))
        self.expect(self.run_scanner('--require-signoff', first + '..' + merge), 1 if strict else 0)
        self.expect(self.run_scanner('--require-signoff', first + '..' + first), 1 if strict else 0,
                    stderr='selects no commits' if strict else '')
        self.git('update-ref', 'refs/heads/fixture', first)
        self.git('symbolic-ref', 'HEAD', 'refs/heads/fixture')
        for selection in ('', '   ', 'missing-ref'):
            result = self.run_scanner('--require-signoff', selection)
            self.expect(result, 1)
            if strict:
                self.assertIn('needs a non-empty range' if not selection.strip() else 'git log failed', result.stderr)
            else:
                self.assertIn('git log failed', result.stderr)
        self.expect(self.run_scanner('--require-signoff'), 2, stderr='usage:')
        self.check_synthetic_parents(strict, diagnostic)

    def check_synthetic_parents(self, strict, diagnostic):
        module = runpy.run_path(str(self.scanner))
        sha = 'a' * 40
        parents = ('', 'b' * 40, 'b' * 40 + ' ' + 'c' * 40,
                   'b' * 64 + ' ' + 'c' * 64, 'not-a-parent another',
                   'b' * 40 + ' invalid', 'b' * 40 + '  ' + 'c' * 40)
        for value in parents:
            record = sha + '\0' + ('' if strict else value + '\0') + 'Change\n\x02'
            stdout, stderr = io.StringIO(), io.StringIO()
            with patch.object(module['subprocess'], 'run', return_value=subprocess.CompletedProcess([], 0, record, '')):
                with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
                    code = module['require_signoff_mode']('fixture-range')
            expected = 0 if not strict and value in (parents[2], parents[3]) else 1
            self.assertEqual(code, expected, value)
            self.assertEqual(stderr.getvalue(), '')
            self.assertEqual(stdout.getvalue(), '' if expected == 0 else sha[:12] + ': ' + diagnostic + '\n')


def main():
    global SCANNER, PROFILE
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--scanner', required=True, type=Path)
    parser.add_argument('--case', required=True, choices=('in-scope', 'skipped-paths', 'signoff'))
    parser.add_argument('--profile', choices=('devscout-rs', 'flowtrace-cli'))
    args = parser.parse_args()
    if args.case == 'signoff' and args.profile is None:
        parser.error('signoff requires --profile')
    SCANNER, PROFILE = args.scanner.resolve(), args.profile
    suite = unittest.TestSuite([Contract('test_' + args.case.replace('-', '_'))])
    return 0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1


if __name__ == '__main__':
    sys.exit(main())
