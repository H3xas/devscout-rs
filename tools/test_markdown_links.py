import contextlib
import importlib.util
import io
import os
from pathlib import Path
import shutil
import subprocess
import sys
import test_temp
import unittest
from unittest.mock import patch


TOOLS = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location('markdown_links', TOOLS / 'check-markdown-links.py')
CHECKER = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = CHECKER
SPEC.loader.exec_module(CHECKER)


def isolated_env():
    result = subprocess.run(['git', 'rev-parse', '--local-env-vars'],
                            capture_output=True, check=True, text=True)
    env = os.environ.copy()
    for name in result.stdout.splitlines():
        env.pop(name, None)
    return env


class MarkdownLinks(test_temp.TestCase):
    def setUp(self):
        self.temp = test_temp.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.env = isolated_env()
        self.git('init', '-q')
        (self.root / 'tools').mkdir()
        for name in ('check-markdown-links.py', 'check-docs-hygiene.sh'):
            shutil.copyfile(TOOLS / name, self.root / 'tools' / name)

    def git(self, *args):
        return subprocess.run(['git', *args], cwd=self.root, env=self.env,
                              check=True, capture_output=True)

    def put(self, name, text='', tracked=True):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding='utf-8')
        if tracked:
            self.git('add', '--', name)
        return path

    def run_check(self, *args, gate=False, env=None):
        command = ['sh', 'tools/check-docs-hygiene.sh'] if gate else [
            sys.executable, 'tools/check-markdown-links.py', *args]
        return subprocess.run(command, cwd=self.root, env=env or self.env,
                              text=True, capture_output=True)

    def expect(self, status, *needles, gate=False):
        result = self.run_check(gate=gate)
        output = result.stdout + result.stderr
        self.assertEqual(status, result.returncode, output)
        for needle in needles:
            self.assertIn(needle, output)
        if status:
            self.assertNotIn('relative links OK', output)
            self.assertNotIn('no tracker ids or acceptance-check labels', output)
        return output

    def test_ac_2_source_relative_and_tracked_membership(self):
        self.put('asset.bin')
        self.put('nested/data/file.txt')
        self.put('README.MD', '[a](./asset.bin) [b](nested/data/)')
        page = self.put('nested/page.mD', '[a](../asset.bin) [b](data/file.txt)')
        self.put('ignored.md', '[x](absent)', tracked=False)
        self.expect(0, '2 Markdown files')
        page.write_text('[b](leftover.txt)')
        self.put('nested/leftover.txt', tracked=False)
        self.expect(1, 'nested/page.mD:1:', 'leftover.txt')
        self.put('.gitignore', 'ignored/\n')
        self.put('ignored/leftover.txt', tracked=False)
        page.write_text('[b](../ignored/)')
        self.expect(1, '../ignored/')

    def test_ac_2_names_encoding_suffixes_and_working_content(self):
        for name in ('-dash.bin', 'new\nline.bin', 'dir with space/é#.bin',
                     'question?.txt', 'percent%20.txt'):
            self.put(name)
        self.put('-source\n.MD', '[a](-dash.bin) [b](new%0Aline.bin)\n'
                 '[c](dir%20with%20space/%C3%A9%23.bin?raw=1#part)\n'
                 '[d](question%3F.txt) [e](percent%2520.txt)')
        self.expect(0)
        self.put('root.md', '[a](dir with space/é#.bin)')
        self.expect(2, 'cannot check relative link')
        (self.root / 'root.md').write_text('[a](<dir with space/é%23.bin>)')
        self.expect(0)

    def test_ac_2_missing_case_escape_and_untracked_directory(self):
        self.put('Exact.txt')
        page = self.put('page.md', '[a](exact.txt)')
        self.expect(1, 'exact.txt')
        page.write_text('[a](../outside.txt)')
        self.expect(1, '../outside.txt')
        page.write_text('[a](empty/)')
        self.put('empty/untracked', tracked=False)
        self.expect(1, 'empty/')
        page.write_text('[a](Exact.txt)')
        (self.root / 'Exact.txt').unlink()
        self.expect(1, 'Exact.txt')

    def test_ac_3_rendered_forms_pair_with_missing_targets(self):
        self.put('target.txt')
        forms = [
            '[link](target.txt)',
            '[![image](target.txt)](target.txt)',
            '> > [label][ref]\n> >\n> > [ref]: target.txt', '![image](target.txt "title")',
            '[`code` label](target.txt)', '[outer [inner] label](target.txt)',
            '[multi\nline](\n target.txt\n "multi\nline title"\n)',
            '[link](<target.txt> (optional title))',
            '[label][forward]\n\n[forward]: target.txt "title"',
            '[Label][]\n\n[label]:\n target.txt\n "title"',
            '[ShOrT]\n\n[short]: <target.txt>',
            '[a][ FOLDED\n LABEL ]\n\n[folded label]: target.txt',
            '[x](target.txt \'title\')',
            '> [x](target.txt)\n\n- [x](target.txt)',
        ]
        page = self.put('page.md')
        for form in forms:
            with self.subTest(form=form):
                page.write_text(form)
                self.expect(0)
                page.write_text(form.replace('target.txt', 'absent.txt'))
                self.expect(1, 'page.md:', 'absent.txt')

    def test_ac_3_escaped_balanced_and_entity_destinations(self):
        for name in ('a(b(c)).txt', 'a)b.txt', 'a&b.txt', 'a b.txt'):
            self.put(name)
        self.put('page.md', '[a](a(b(c)).txt) [b](a\\)b.txt) '
                 '[c](a&amp;b.txt) [d](<a b.txt>)')
        self.expect(0)
        (self.root / 'a(b(c)).txt').unlink()
        self.expect(1, 'a(b(c)).txt')

    def test_ac_3_literal_boundaries_and_exclusions(self):
        self.put('page.md', '''`this['save'](item)`
`` [x](absent) ` inside ``
`multiline
[x](absent)`

````markdown
[x](absent)
```
[x](absent)
````

~~~
[x](absent)
~~~

    [x](absent)

> ```
> [x](absent)
> ```

- item

      [x](absent)

<!-- [x](absent)
[def]: absent
-->
\\[x](absent) !\\[x](absent)
[undefined] [^footnote]

[^footnote]: literal note
[x](https://example.invalid/nope) ![x](//example.invalid/a)
[x](mailto:someone@example.invalid) [x](#section) [x](/site/path)
''')
        self.expect(0)

    def test_ac_3_inline_labels_references_and_continuation(self):
        self.put('target')
        self.put('page.md', '- item\n    [x](target)\n\n'
                 '[x `code [x](absent)`](target)\n'
                 '[ref]: target\n[REF]: absent\n\n[ref]\n')
        self.expect(1, 'absent')
        (self.root / 'page.md').write_text('- item\n    [x](absent)')
        self.expect(1, 'absent')

    def test_ac_3_line_endings_do_not_hide_links_after_fences(self):
        page = self.put('page.md')
        for newline in ('\r\n', '\r'):
            with self.subTest(newline=newline):
                page.write_bytes(newline.join(('```', '[x](ignored)', '```',
                                               '[x](absent)')).encode())
                self.expect(1, 'page.md:4:', 'absent')

    def test_ac_3_comments_cannot_change_code_boundaries(self):
        page = self.put('page.md')
        for literal in ('<!--\n```\n-->', '```\n<!--\n```',
                        '`<!--`', '<!--\n    ```\n-->'):
            with self.subTest(literal=literal):
                page.write_text(literal + '\n\n[x](absent)')
                self.expect(1, 'absent')

    def test_ac_3_entity_decoding_does_not_reinterpret_escaped_punctuation(self):
        for name in ('a&amp;b', 'a&notit;b', 'a&b'):
            self.put(name)
        self.put('page.md', r'[x](a\&amp;b) [y](a&notit;b) [z](a&amp;b)')
        self.expect(0)
        (self.root / 'a&amp;b').unlink()
        self.expect(1, r'a\&amp;b')

    def test_ac_3_nested_image_destination_is_checked(self):
        self.put('target')
        self.put('page.md', '[![image](absent)](target)')
        self.expect(1, 'absent')

    def test_ac_3_escaped_image_punctuation_still_has_a_link(self):
        self.put('page.md', r'\![x](absent)')
        self.expect(1, 'absent')

    def test_ac_4_traversed_symlink_and_submodule_refuse(self):
        self.put('target')
        page = self.put('page.md', '[x](alias/../target)')
        (self.root / 'alias').symlink_to('.')
        self.expect(2, 'cannot check relative link')
        page.write_text('[x](module/file)')
        self.put('module/file', tracked=False)
        oid = self.git('hash-object', '-w', '--stdin').stdout.decode().strip()
        self.git('update-index', '--add', '--cacheinfo', '160000,' + oid + ',module')
        self.expect(2, 'cannot check relative link')

    def test_ac_4_nonzero_git_enumeration_and_directory_replacement(self):
        self.put('page.md')
        with patch.object(CHECKER.subprocess, 'run', side_effect=
                          subprocess.CalledProcessError(128, ['git'], stderr=b'no repository')):
            with self.assertRaises(CHECKER.CheckError):
                CHECKER.scan(self.root)
        source = self.root / 'page.md'
        source.unlink()
        source.mkdir()
        self.expect(2, 'cannot check relative link')

    def test_ac_4_status_diagnostics_and_invalid_invocation(self):
        self.put('page.md', 'first\n\n`literal`\n[x](absent)')
        self.expect(1, 'page.md:4:', 'absent')
        result = self.run_check('--unknown')
        self.assertEqual(2, result.returncode)
        self.assertIn('cannot check relative link', result.stderr)
        self.assertNotIn('relative links OK', result.stdout)

    def test_ac_4_malformed_recognized_declarations(self):
        page = self.put('page.md')
        for text in ('[x](bad%2)', '[x](bad%GG)', '[x](bad%FF)',
                     '[x](bad%00)', '[x](<unterminated)', '[x](unterminated',
                     '[x](a "unterminated)', '[x](a trailing words)',
                     '[x]: <unterminated', '[x]:', '[x](a(b)', '[x](a\\'):
            with self.subTest(text=text):
                page.write_text(text)
                self.expect(2, 'cannot check relative link', 'page.md:1:')

    def test_ac_4_source_failures_and_precedence(self):
        self.put('a.md', '[x](absent)')
        source = self.put('z.md')
        source.write_bytes(b'\xff')
        self.expect(2, 'cannot check relative link', 'z.md')
        source.unlink()
        self.expect(2, 'cannot check relative link', 'z.md')
        source.write_text('text')
        with patch.object(Path, 'read_bytes', side_effect=PermissionError('denied')):
            with self.assertRaises(CHECKER.CheckError):
                CHECKER.scan(self.root)

    def test_ac_4_git_and_parser_failures(self):
        self.put('page.md')
        with patch.object(CHECKER.subprocess, 'run', side_effect=OSError('unavailable')):
            with self.assertRaises(CHECKER.CheckError):
                CHECKER.scan(self.root)
        for output in (b'100644 abc 0\tpage.md', b'garbage\0',
                       b'100644 abc 1\tpage.md\0'):
            with self.subTest(output=output):
                with self.assertRaises(CHECKER.CheckError):
                    CHECKER.parse_inventory(output)
        with patch.object(CHECKER, 'read_links', side_effect=RuntimeError('parser failed')):
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                self.assertEqual(2, CHECKER.main([], root=self.root))
            self.assertIn('cannot check relative link', err.getvalue())
            self.assertIn('parser failed', err.getvalue())

    def test_ac_4_unsupported_sources_and_destinations(self):
        self.put('target')
        page = self.put('page.md', '[x](link)')
        (self.root / 'link').symlink_to('target')
        self.git('add', 'link')
        self.expect(2, 'cannot check relative link')
        page.write_text('[x](dir/file)')
        (self.root / 'dir').symlink_to('.')
        self.expect(2, 'cannot check relative link')
        page.unlink()
        page.symlink_to('target')
        self.expect(2, 'cannot check relative link')

    def test_ac_5_whole_gate_transitions(self):
        page = self.put('page.md', 'clean')
        self.put('target')
        self.expect(0, gate=True)
        self.put('untracked.md', '[x](absent)', tracked=False)
        self.expect(0, gate=True)
        page.write_text('[x](absent)')
        self.expect(1, 'absent', gate=True)
        page.write_text('[x](target)')
        self.expect(0, gate=True)
        page.write_text('[x](bad%GG)')
        self.expect(1, 'cannot check relative link', gate=True)

    def test_ac_5_isolation_under_inherited_git_variables(self):
        self.put('page.md', 'clean')
        before = {p.relative_to(self.root): p.read_bytes()
                  for p in self.root.rglob('*') if p.is_file()}
        env = self.env | {'GIT_DIR': str(self.root / '.git'),
                          'GIT_INDEX_FILE': str(self.root / '.git/index'),
                          'GIT_WORK_TREE': str(self.root),
                          'GIT_OBJECT_DIRECTORY': str(self.root / '.git/objects')}
        child = subprocess.run([sys.executable, str(TOOLS / 'test_markdown_links.py'),
                                'MarkdownLinks.test_ac_5_whole_gate_transitions'],
                               env=env, capture_output=True, text=True)
        self.assertEqual(0, child.returncode, child.stdout + child.stderr)
        after = {p.relative_to(self.root): p.read_bytes()
                 for p in self.root.rglob('*') if p.is_file()}
        self.assertEqual(before, after)

    def test_ac_4_inherited_git_settings_cannot_change_scan_root(self):
        self.put('page.md', '[x](absent)')
        decoy = self.root / 'decoy'
        decoy.mkdir()
        subprocess.run(['git', 'init', '-q'], cwd=decoy, env=self.env, check=True)
        env = self.env | {'GIT_DIR': str(decoy / '.git'),
                          'GIT_INDEX_FILE': str(decoy / '.git/index'),
                          'GIT_WORK_TREE': str(decoy)}
        result = self.run_check(env=env)
        self.assertEqual(1, result.returncode, result.stdout + result.stderr)
        self.assertIn('absent', result.stderr)

    def test_ac_5_ci_registration(self):
        from preflight import GATES
        workflow = (TOOLS.parent / '.github/workflows/ci.yml').read_text()
        self.assertIn('run: sh tools/ci-policy-preflight.sh', workflow)
        self.assertIn("branches: [main, 'release/**']", workflow)
        self.assertIn("branches: [main, 'release/**', fix/test-temp-directory-cleanup]", workflow)
        commands = {gate.name: gate.argv for gate in GATES}
        self.assertEqual(('python3', '-m', 'unittest', 'discover', '-s', 'tools', '-p',
                          'test_markdown_links.py'), commands['links-selftest'])
        self.assertEqual(('sh', 'tools/check-docs-hygiene-selftest.sh'), commands['docs-selftest'])


if __name__ == '__main__':
    unittest.main()
