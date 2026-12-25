import json
import tempfile
import unittest
from pathlib import Path

from lanes import integrity, runtime, seal


def capture(*calls):
    lines = []
    for command, denied in calls:
        key = f"tool-{len(lines)}"
        result = integrity.guard_refusal(key, command) if denied else ""
        lines.extend(({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Bash", "id": key, "input": {"command": command}}]}},
            {"type": "user", "message": {"content": [
                {"type": "tool_result", "tool_use_id": key, "content": result, "is_error": denied}]}}))
    return list(map(json.dumps, lines))


class OfflineGrammarTests(unittest.TestCase):
    def hits(self, command, *, denied=False, unique=lambda _: False):
        return list(integrity.hits(capture((command, denied)), "/work", "/profile",
                                   release_policy=True, replay=unique))

    def test_literal_loops_keep_guard_denials_and_classify_only_path_operands(self):
        for command in ('for f in src/A.cs "src/B C.cs"; do echo "== $f"; cat -n "$f"; done',
                        'for f in A B; do echo "== $f"; cat src/$f.cs; done; devscout find job handle cancel'):
            with self.subTest(command=command):
                hit, = self.hits(command, denied=True)
                self.assertTrue(hit.denied)
                self.assertFalse(hit.outside)
                with self.assertRaisesRegex(integrity.IntegrityError, "unsupported shell command 'for'"):
                    list(integrity.hits(capture((command, True)), "/work", release_policy=True))
        hit, = self.hits('for f in src/A.cs ../other.cs; do cat "$f"; done', denied=True)
        self.assertTrue(hit.denied and hit.outside)

    def test_unsupported_loop_forms_remain_unresolved(self):
        loops = (
            'for f in "$files"; do cat "$f"; done', 'for f in *.cs; do cat "$f"; done',
            'for f in $(rg --files .); do cat "$f"; done',
            'for f in A; do for g in B; do cat "$g"; done; done',
            'for f in A; do f=B; cat "$f"; done', 'for f in A; do "$f" src/B.cs; done',
            'for f in A; do cat src/B.cs >"$f"; done', 'for f in A; do test -f "$f"; done',
            'for f in A; do rg "$f" "$f"; done', 'for f in -n; do cat "$f"; done',
            'for f in A; do cat "${f\'\'}"; done',
        )
        for command in loops:
            with self.subTest(command=command), self.assertRaises(integrity.IntegrityError):
                self.hits(command, denied=True)

    def test_git_bare_operand_requires_unique_path_and_denied_cd_keeps_its_context(self):
        git = "git diff --stat && git diff src/A.cs"
        hit, = self.hits(git, denied=True, unique=lambda path: path == "src/A.cs")
        self.assertTrue(hit.denied)
        self.assertFalse(hit.outside)
        for command in (git, "git diff --unregistered src/A.cs", 'git diff "$file"', "git diff ../outside"):
            with self.subTest(command=command), self.assertRaises(integrity.IntegrityError):
                self.hits(command, denied=True)
        events = capture(("cd .. && git diff -- src/A.cs", True), ("cat src/A.cs", False))
        first, second = integrity.hits(events, "/work", release_policy=True, replay=lambda _: False)
        self.assertTrue(first.denied and first.outside)
        self.assertFalse(second.outside)


if __name__ == "__main__":
    unittest.main()
