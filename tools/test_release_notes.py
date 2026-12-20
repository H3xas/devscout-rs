import concurrent.futures
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest


TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
TAG = "v12.34.56"
NOTES = Path("release-notes/12.34.56.md")
CHANGELOG = f"https://github.com/H3xas/devscout-rs/blob/{TAG}/CHANGELOG.md"
BODY = f"""## What's new

A shorter résumé and an example.

## Upgrading

No upgrade steps are required.

## Known limits

No known limits.

## Full changelog

[Changes in 12.34.56]({CHANGELOG})
"""
PENDING = "RELEASE_BENCHMARK_PENDING"

GH_STUB = r'''import json
import os
from pathlib import Path
import sys
import tempfile
import time

root = Path(os.environ["GH_TEST_ROOT"])
state = root / "release.json"
mode = os.environ.get("GH_TEST_MODE")
operation = sys.argv[2]
payload = {}
if "--notes-file" in sys.argv:
    notes_path = sys.argv[sys.argv.index("--notes-file") + 1]
    payload["body"] = Path(notes_path).read_bytes().hex()

with (root / "calls.jsonl").open("a") as log:
    log.write(json.dumps({"args": sys.argv[1:], **payload}) + "\n")

if mode == "offline":
    sys.exit("GitHub unavailable")
if operation == "view":
    exists = state.exists()
    if mode == "race":
        marker = root / ("view-" + os.environ["GH_TEST_WORKER"])
        if not marker.exists():
            marker.touch()
            deadline = time.monotonic() + 5
            while len(list(root.glob("view-*"))) < 2:
                if time.monotonic() > deadline:
                    sys.exit("competing lookup never arrived")
                time.sleep(0.01)
    if not exists:
        sys.exit("release missing")
    sys.exit(0)

if mode == f"{operation}-fails":
    sys.exit(f"{operation} refused")
if operation == "create":
    release = {"title": "New release", "body": payload["body"]}
elif operation == "edit":
    release = json.loads(state.read_text())
    release["body"] = payload["body"]
else:
    sys.exit(f"unexpected operation {operation}")

with tempfile.NamedTemporaryFile(mode="w", dir=root, delete=False) as file:
    json.dump(release, file)
temporary = Path(file.name)
try:
    if operation == "create":
        try:
            os.link(temporary, state)
        except FileExistsError:
            sys.exit("release already exists")
    else:
        temporary.replace(state)
finally:
    temporary.unlink(missing_ok=True)
'''


class ReleaseNotesTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.notes = self.root / NOTES
        self.notes.parent.mkdir()

    def check(self, *args):
        return subprocess.run(
            [sys.executable, TOOLS / "check-release-notes.py", *args],
            cwd=self.root, capture_output=True, text=True, timeout=10,
        )

    def assert_refused(self, result, tag, path, detail):
        self.assertEqual(result.returncode, 1, result)
        self.assertEqual(result.stdout, "")
        for snippet in (repr(tag), str(path), detail):
            self.assertIn(snippet, result.stderr)

    def test_selects_future_version_and_preserves_bytes(self):
        body = BODY.replace("\n", "\r\n").encode()
        self.notes.write_bytes(body)
        (self.notes.parent / "0.11.0.md").write_text(PENDING, encoding="utf-8")
        result = self.check(TAG)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, f"{NOTES}\n")
        self.assertEqual(self.notes.read_bytes(), body)

    def test_rejects_malformed_tag_and_arguments(self):
        for tag in (
            "", "12.34.56", "v12.34", "v012.34.56", "v12.34.56-rc.1",
            "v12.34.56+build", "v１２.34.56", "v12.34.56\nother",
            " v12.34.56", "--help", "v12.34.56/../0.11.0",
        ):
            with self.subTest(tag=tag):
                self.assert_refused(
                    self.check(tag), tag, "release-notes/X.Y.Z.md", "one stable tag"
                )
        self.assert_refused(self.check(), "", "release-notes/X.Y.Z.md", "one stable tag")
        self.assert_refused(self.check(TAG, "unexpected"), TAG, NOTES, "one stable tag")

    def test_refuses_missing_nonregular_and_invalid_utf8_notes(self):
        self.assert_refused(self.check(TAG), TAG, NOTES, "readable, regular")
        self.notes.mkdir()
        self.assert_refused(self.check(TAG), TAG, NOTES, "readable, regular")
        self.notes.rmdir()
        self.notes.write_bytes(b"\xff")
        self.assert_refused(self.check(TAG), TAG, NOTES, "invalid start byte")
        self.notes.unlink()
        elsewhere = self.root / "other.md"
        elsewhere.write_text(BODY, encoding="utf-8")
        self.notes.symlink_to(elsewhere)
        self.assert_refused(self.check(TAG), TAG, NOTES, "readable, regular")

    def test_refuses_unreadable_notes(self):
        self.notes.write_text(BODY, encoding="utf-8")
        self.notes.chmod(0)
        if os.access(self.notes, os.R_OK):
            self.skipTest("current user can read a file without read permissions")
        self.assert_refused(self.check(TAG), TAG, NOTES, "Permission denied")

    def test_requires_visible_content_and_ordered_unique_headings(self):
        original = "A shorter résumé and an example."
        for body, reason in [
            (" \n\t\n", "headings in order"),
            (f"<!--\n{BODY}-->\n", "headings in order"),
            (BODY.replace(original, "<!-- hidden -->"), "needs visible content"),
            (BODY.replace(original, "### A heading"), "needs visible content"),
            (BODY.replace(original, "A heading\n========="), "needs visible content"),
            (BODY.replace(original, "- &nbsp;"), "needs visible content"),
            (BODY.replace(original, "[](https://example.com)"), "needs visible content"),
            (BODY.replace(original, "<script>hidden</script>"), "in place of raw HTML"),
            (f"<![CDATA[\n{BODY}]]>\n", "in place of raw HTML"),
            (BODY.replace(original, "[ref]:\n    https://example.com"), "link definitions"),
            (BODY.replace("## Upgrading", "## What's new"), "duplicate heading"),
            (BODY.replace("## Upgrading", "### Upgrading"), "headings in order"),
            (BODY.replace("## Upgrading", "<!-- ## Upgrading -->"), "headings in order"),
            (BODY.replace("## Upgrading", "~~~md\n## Upgrading\n~~~"), "headings in order"),
            (BODY.replace("## Upgrading", "## Known limits").replace(
                "## Known limits\n\nNo known limits.", "## Upgrading\n\nNo known limits."
            ), "headings in order"),
            (BODY + "<!-- unclosed", "malformed HTML comment"),
            (BODY + "~~~\n", "unclosed code fence"),
        ]:
            with self.subTest(reason=reason, body=body):
                self.notes.write_text(body, encoding="utf-8")
                self.assert_refused(self.check(TAG), TAG, NOTES, reason)

    def test_requires_visible_tagged_changelog_link(self):
        link = f"[Changes in 12.34.56]({CHANGELOG})"
        for decoy in (
            link.replace(TAG, "main"), link.replace("devscout-rs", "other"),
            f"<!-- {link} -->", f"~~~md\n{link}\n~~~", f"\x60{link}\x60",
            f"![Changes]({CHANGELOG})", f"\\{link}", f"    {link}",
            f"[&nbsp;]({CHANGELOG})",
        ):
            with self.subTest(decoy=decoy):
                self.notes.write_text(BODY.replace(link, f"Details.\n\n{decoy}"), encoding="utf-8")
                self.assert_refused(self.check(TAG), TAG, NOTES, "must link to")

    def test_benchmark_sentence_gates_the_draft(self):
        draft = (REPO / "release-notes/0.11.0.md").read_text(encoding="utf-8")
        notes = self.notes.parent / "0.11.0.md"
        notes.write_text(draft, encoding="utf-8")
        if PENDING in draft:
            self.assert_refused(self.check("v0.11.0"), "v0.11.0", "release-notes/0.11.0.md", PENDING)
            pending_line, = (line for line in draft.splitlines() if PENDING in line)
            notes.write_text(
                draft.replace(pending_line, "- Fixture benchmark sentence."), encoding="utf-8"
            )
        result = self.check("v0.11.0")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "release-notes/0.11.0.md\n")

    def test_refuses_sentinel_even_inside_a_comment(self):
        self.notes.write_text(BODY + f"\n<!-- {PENDING} -->\n", encoding="utf-8")
        self.assert_refused(self.check(TAG), TAG, NOTES, PENDING)


class SyncReleaseNotesTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        tools = self.root / "tools"
        tools.mkdir()
        shutil.copyfile(TOOLS / "check-release-notes.py", tools / "check-release-notes.py")
        self.notes = self.root / NOTES
        self.notes.parent.mkdir()
        self.body = BODY.replace("\n", "\r\n").encode()
        self.notes.write_bytes(self.body)
        self.state = self.root / "release.json"
        self.log = self.root / "calls.jsonl"
        self.output = self.root / "github-output"
        self.env = os.environ | {
            "PATH": f"{self.root}{os.pathsep}{os.environ['PATH']}",
            "GH_TEST_ROOT": str(self.root),
            "GITHUB_OUTPUT": str(self.output),
            "GITHUB_REF_NAME": TAG,
        }
        for key in ("GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN"):
            self.env.pop(key, None)
        stub = self.root / "gh"
        stub.write_text(f"#!/usr/bin/env python3\n{GH_STUB}", encoding="utf-8")
        stub.chmod(0o755)
        self.view = ["release", "view", "--", TAG]
        self.create = ["release", "create", "--verify-tag", "--notes-file", str(NOTES), "--", TAG]
        self.edit = ["release", "edit", "--notes-file", str(NOTES), "--", TAG]

    def sync(self, mode="", worker="", notes=NOTES):
        return subprocess.run(
            ["bash", TOOLS / "sync-release-notes.sh", TAG, notes],
            cwd=self.root, env=self.env | {"GH_TEST_MODE": mode, "GH_TEST_WORKER": worker},
            capture_output=True, text=True, timeout=10,
        )

    def preflight(self, ref_type):
        workflow = (REPO / ".github/workflows/release.yml").read_text(encoding="utf-8")
        job = workflow.split("  release-preflight:\n", 1)[1].split("\n  build-release:", 1)[0]
        script = textwrap.dedent(job.split("        run: |\n", 1)[1])
        return subprocess.run(
            ["bash", "-c", script],
            cwd=self.root, env=self.env | {"GITHUB_REF_TYPE": ref_type},
            capture_output=True, text=True, timeout=10,
        )

    def calls(self):
        calls = [json.loads(line) for line in self.log.read_text().splitlines()]
        for call in calls:
            if call["args"][1] in ("create", "edit"):
                self.assertEqual(bytes.fromhex(call["body"]), self.body)
        return [call["args"] for call in calls]

    def release(self):
        return json.loads(self.state.read_text())

    def seed_release(self):
        self.state.write_text(json.dumps({
            "title": "Existing title", "draft": False, "body": b"old".hex(),
        }))

    def test_preflight_hands_the_exact_path_to_create(self):
        preflight = self.preflight("tag")
        self.assertEqual(preflight.returncode, 0, preflight.stderr)
        self.assertEqual(self.output.read_text(), f"path={NOTES}\n")
        _, path = self.output.read_text().strip().split("=", 1)
        result = self.sync(notes=path)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.calls(), [self.view, self.create])
        self.assertEqual(self.release()["body"], self.body.hex())

    def test_preflight_does_not_expose_a_path_for_branch_or_refused_notes(self):
        refusal = self.preflight("branch")
        self.assertNotEqual(refusal.returncode, 0)
        self.assertIn(f"tag ref: {TAG}", refusal.stderr)
        self.assertFalse(self.output.exists())
        self.assertFalse(self.log.exists())

        self.notes.write_text(BODY + PENDING, encoding="utf-8")
        refusal = self.preflight("tag")
        self.assertNotEqual(refusal.returncode, 0)
        self.assertIn(PENDING, refusal.stderr)
        self.assertFalse(self.output.exists())
        self.assertFalse(self.log.exists())

    def test_rerun_reconciles_stale_body_and_keeps_release_metadata(self):
        self.seed_release()
        expected = self.release() | {"body": self.body.hex()}
        for _ in range(2):
            result = self.sync()
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(self.release(), expected)
        self.assertEqual(self.calls(), [self.view, self.edit, self.view, self.edit])

    def test_two_creators_converge_before_either_upload(self):
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            jobs = [pool.submit(self.sync, "race", worker) for worker in ("build", "sbom")]
            for job in jobs:
                result = job.result()
                self.assertEqual(result.returncode, 0, result.stderr)
        self.assertCountEqual(
            self.calls(), [self.view, self.view, self.create, self.create, self.view, self.edit],
        )
        self.assertEqual(self.release()["body"], self.body.hex())

    def test_failed_create_requires_a_successful_fresh_lookup(self):
        result = self.sync("create-fails")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("create refused", result.stderr)
        self.assertEqual(self.calls(), [self.view, self.create, self.view])
        self.assertFalse(self.state.exists())

    def test_unavailable_access_fails_without_editing(self):
        self.seed_release()
        original = self.release()
        result = self.sync("offline")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("GitHub unavailable", result.stderr)
        self.assertEqual(self.calls(), [self.view, self.create, self.view])
        self.assertEqual(self.release(), original)

    def test_failed_edit_propagates_without_falling_back_to_create(self):
        self.seed_release()
        original = self.release()
        result = self.sync("edit-fails")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("edit refused", result.stderr)
        self.assertEqual(self.calls(), [self.view, self.edit])
        self.assertEqual(self.release(), original)


if __name__ == "__main__":
    unittest.main()
