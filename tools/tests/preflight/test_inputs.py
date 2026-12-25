from concurrent.futures import ThreadPoolExecutor
import importlib.util
from pathlib import Path
from unittest.mock import patch

from support import RepositoryTest, TOOLS
from preflight_input import Refusal, Runner, Snapshot, tracked, nul_fields


class InputTests(RepositoryTest):
    def snapshot(self, base, suffix="one"):
        work = self.root / suffix
        work.mkdir()
        return Snapshot(Runner(), self.repo, work, base)

    def test_whitespace_staged_additions_and_linked_worktree(self):
        self.write("source.rs", "fn first() {}")
        base = self.commit()
        linked = self.root / "linked worktree"
        self.git("worktree", "add", "-qb", "linked", str(linked))
        original = self.repo
        self.repo = linked
        for name in ("space name.py", "tab\tname.sh", "line\nname.ts"):
            self.write(name, "value")
        self.git("add", "-A")
        snapshot = self.snapshot(base)
        self.assertEqual(len(snapshot.entries), 4)
        self.assertFalse((snapshot.candidate / ".git").exists())
        self.assertEqual((snapshot.candidate / "line\nname.ts").read_text(), "value")
        self.repo = original

    def test_untracked_source_is_excluded_and_missing_tracked_input_refuses(self):
        self.write("source.rs", "fn first() {}")
        base = self.commit()
        self.write("untracked.rs", "broken")
        self.assertNotIn("untracked.rs", self.snapshot(base).entries)
        (self.repo / "source.rs").unlink()
        with self.assertRaisesRegex(Refusal, "missing"):
            self.snapshot(base, "missing")

    def test_enumeration_failure_and_bad_framing_refuse(self):
        with patch("preflight_input.git", side_effect=Refusal("enumeration failed")):
            with self.assertRaisesRegex(Refusal, "enumeration failed"):
                tracked(Runner(), self.repo)
        with self.assertRaisesRegex(Refusal, "NUL"):
            nul_fields(b"missing terminator", "fixture")

    def test_read_failure_and_unmerged_stage_refuse(self):
        self.write("source.rs", "fn first() {}")
        base = self.commit()
        with patch.object(Path, "read_bytes", side_effect=PermissionError("fixture read failure")):
            with self.assertRaisesRegex(Refusal, "read failure"):
                self.snapshot(base)
        with patch("preflight_input.git", return_value=b"100644 " + b"0" * 40 + b" 2\tsource.rs\0"):
            with self.assertRaisesRegex(Refusal, "unmerged"):
                tracked(Runner(), self.repo)

    def test_observed_mutation_refuses(self):
        self.write("source.rs", "fn first() {}")
        base = self.commit()
        snapshot = self.snapshot(base)
        self.write("source.rs", "fn second() {}")
        with self.assertRaisesRegex(Refusal, "changed.*retry"):
            snapshot.assert_stable()

    def test_source_classifier_scope_and_read_decode_failures(self):
        hook = self.repo / ".claude/hooks/comment-hygiene.py"
        hook.parent.mkdir(parents=True)
        hook.write_bytes((TOOLS.parent / ".claude/hooks/comment-hygiene.py").read_bytes())
        spec = importlib.util.spec_from_file_location("strict_adapter", TOOLS / "check-comment-hygiene.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        names = []
        for ext in ("rs", "cs", "ts", "tsx", "js", "py", "sh", "yml", "yaml", "toml"):
            names.append("source." + ext)
            self.write(names[-1], "// clean" if ext in ("rs", "cs", "ts", "tsx", "js") else "# clean")
        self.assertEqual(module.scan(self.repo, names), 0)
        for name in names:
            with self.subTest(name=name):
                path = self.repo / name
                old = path.read_bytes()
                path.write_bytes(b"\xff")
                with self.assertRaisesRegex(Refusal, "comment scan"):
                    module.scan(self.repo, names)
                path.write_bytes(old)
        with patch.object(Path, "read_text", side_effect=PermissionError("fixture scan failure")):
            with self.assertRaises(Exception):
                module.scan(self.repo, names)


if __name__ == "__main__":
    import unittest
    unittest.main()
