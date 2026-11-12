"""Check the documented manual cleanup against an isolated temporary root."""

import os
from pathlib import Path
import re
import subprocess
import sys

import test_temp


class HistoricalCleanup(test_temp.TestCase):
    def setUp(self):
        self.root = Path(test_temp.TemporaryDirectory().name)
        document = (Path(__file__).resolve().parent.parent / "CONTRIBUTING.md").read_text()
        match = re.search(
            r"python3 - '/absolute/temporary/root' preview <<'PY'\n(.*?)\nPY", document, re.S
        )
        self.assertIsNotNone(match)
        self.program = match.group(1)

    def run_command(self, root, mode):
        return subprocess.run(
            [sys.executable, "-", str(root), mode], input=self.program,
            text=True, capture_output=True, check=False,
        )

    def test_preview_delete_and_repeat_preserve_unrelated_entries(self):
        selected = [
            self.root / "devscout-test-home-old",
            self.root / "scout-resolve-test-old",
            self.root / ("scout-transport-readme-space é\nold" if os.name != "nt"
                         else "scout-transport-readme-space é old"),
        ]
        for path in selected:
            (path / "nested").mkdir(parents=True)
            (path / "nested/data").write_text("owned")
        unrelated = self.root / "unrelated/scout-resolve-test-nested"
        unrelated.mkdir(parents=True)
        sentinel = unrelated / "sentinel"
        sentinel.write_text("keep")
        matching_file = self.root / "scout-resolve-test-file"
        matching_file.write_text("keep file")
        compact = self.root / "ds-current"
        compact.mkdir()
        preview = self.run_command(self.root, "preview")
        self.assertEqual(preview.returncode, 0, preview.stderr)
        self.assertEqual(preview.stdout.splitlines(), [
            *(repr(os.fspath(p)) for p in sorted(selected)), "preview: 3 directories",
        ])
        self.assertTrue(all((p / "nested/data").read_text() == "owned" for p in selected))
        deleted = self.run_command(self.root, "delete")
        self.assertEqual(deleted.returncode, 0, deleted.stderr)
        self.assertEqual(deleted.stdout, preview.stdout.replace("preview: 3", "delete: 3"))
        self.assertTrue(all(not p.exists() for p in selected))
        self.assertEqual(sentinel.read_text(), "keep")
        self.assertEqual(matching_file.read_text(), "keep file")
        self.assertTrue(compact.is_dir())
        repeated = self.run_command(self.root, "delete")
        self.assertEqual(repeated.returncode, 0, repeated.stderr)
        self.assertEqual(repeated.stdout, "delete: 0 directories\n")

    def test_invalid_mode_and_roots_refuse_without_deleting(self):
        selected = self.root / "scout-resolve-test-keep"
        selected.mkdir()
        ordinary = self.root / "file"
        ordinary.write_text("keep")
        for root, mode in [(self.root, "invalid"), (ordinary, "delete"),
                           (self.root / "missing", "delete"), (Path("."), "delete")]:
            with self.subTest(root=root, mode=mode):
                result = self.run_command(root, mode)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, "")
                self.assertTrue(selected.is_dir())
                self.assertEqual(ordinary.read_text(), "keep")

    def test_links_and_nested_targets_are_not_followed(self):
        if os.name == "nt":
            self.skipTest("native junction coverage belongs to the Windows cleanup suite")
        outside = self.root / "outside"
        outside.mkdir()
        sentinel = outside / "sentinel"
        sentinel.write_text("keep")
        link = self.root / "scout-resolve-test-link"
        link.symlink_to(outside, target_is_directory=True)
        selected = self.root / "scout-transport-readme-owned"
        selected.mkdir()
        (selected / "link").symlink_to(outside, target_is_directory=True)
        result = self.run_command(self.root, "delete")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, repr(os.fspath(selected)) + "\ndelete: 1 directories\n")
        self.assertTrue(link.is_symlink())
        self.assertEqual(sentinel.read_text(), "keep")
        refused = self.run_command(link, "delete")
        self.assertNotEqual(refused.returncode, 0)
        self.assertEqual(refused.stdout, "")
        self.assertEqual(sentinel.read_text(), "keep")
