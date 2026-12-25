import importlib.util
import io
import json
import os
import re
import subprocess
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
BENCH = ROOT / "bench"
sys.path.insert(0, str(BENCH))

import benchmark_publication as publication
from card import __main__ as card_cli
from grid import __main__ as grid_cli
from lanes import __main__ as lanes_cli
from test_temp import TemporaryDirectory, TestCase

MAILBOX = "devscout@rafalczabaj.com"
DAY = "2026-01-01"
COLS = "| Peer | Project | Licence | Shape |\n| --- | --- | --- | --- |\n"
PEER_ROWS = COLS + "|`serena`|owner/serena|MIT|symbol server|\n"
BODY = "# Comparison\n\n| Tool | Score |\n| --- | --- |\n| serena | 4/6 |\n"
DISPUTE = "> **Disputed:** The sample claim is under review.\n> The disputed value is the score.\n\n"
CODE = "benchmark-contact-input-unreadable"


def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


checker = load_module("contact_checker", ROOT / "tools/check-benchmark-contact.py")


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def json_file(path, data):
    return write(path, json.dumps(data))


def without_contact(text):
    return re.sub(r"^Benchmark contact:.*\n\n", "", text, flags=re.M)


class ContactGateTests(TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(TemporaryDirectory())).resolve()
        self.git_env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
        self.enterContext(patch.dict(os.environ, self.git_env, clear=True))
        self.git("init", "-q")
        self.roster = self.publish("peers.md", "# Peers\n\n" + PEER_ROWS)
        self.publish("contact.md", "# Contact\n")
        self.report = self.publish("results/2026-08.md", BODY)
        self.git("add", ".")

    def git(self, *args):
        return subprocess.check_output(["git", "-C", str(self.root), *args], env=self.git_env)

    def publish(self, name, body):
        path = self.root / "docs/benchmarks" / name
        results = name.startswith(("results/", "progress/"))
        return write(path, publication.add_missing(path, body, DAY, results=results))

    def assert_problem(self, path, detail):
        problems = "\n".join(checker.check(self.root))
        self.assertIn(str(path.relative_to(self.root)), problems)
        self.assertIn(detail, problems)

    def test_benchmark_contact_ac_1_rejects_placeholder_in_public_prose(self):
        cases = {"README.md": "Please write to someone@example.org.\n",
                 "llms.txt": "TBD benchmark contact\n",
                 "docs/other.MD": "See maintainer@host.example for more.\n"}
        for name, text in cases.items():
            write(self.root / name, text)
        self.git("add", ".")
        problems = checker.check(self.root)
        for name in cases:
            self.assertIn(f"{name}: placeholder email address or benchmark contact", problems)
        write(self.root / "README.md", "TODO improve https://example.com/ later.\n")
        write(self.root / "llms.txt", f"Mail the project at {MAILBOX}.\n")
        write(self.root / "docs/other.MD", "An example URL appears in the guide.\n")
        self.assertEqual(checker.check(self.root), [])

    def test_benchmark_contact_ac_1_rejects_wrong_display_or_mailto(self):
        text = self.report.read_text()
        for old in (f"[{MAILBOX}]", f"mailto:{MAILBOX}"):
            with self.subTest(old=old):
                write(self.report, text.replace(old, old.replace(MAILBOX, "other@invalid.test")))
                self.assert_problem(self.report, "invalid Benchmark contact")

    def test_benchmark_contact_ac_2_policy_links_and_security_channel(self):
        policy = ROOT / "docs/benchmarks/contact.md"
        text = policy.read_text()
        self.assertIn(f"[{MAILBOX}](mailto:{MAILBOX})", text)
        for name in ("docs/README.md", "llms.txt", "SECURITY.md", "GOVERNANCE.md"):
            path = ROOT / name
            links = re.findall(r"\]\(([^):]*contact\.md)\)", path.read_text())
            self.assertIn(policy, [(path.parent / link).resolve(strict=True) for link in links])
        self.assertEqual((policy.parent / "../../SECURITY.md").resolve(strict=True), ROOT / "SECURITY.md")
        self.assertIn("](../../SECURITY.md)", text)
        self.assertIn("GitHub's private reporting flow", (ROOT / "SECURITY.md").read_text())
        self.assertIn("https://docs.github.com/en/site-policy/content-removal-policies/dmca-takedown-policy", text)

    def test_benchmark_contact_ac_3_request_and_response_terms(self):
        text = (ROOT / "docs/benchmarks/contact.md").read_text()
        self.assertIn("maintainer or rights holder", text)
        for field in ("tool name", "result page URL", "disputed claim", "evidence", "reply address"):
            self.assertIn(field, text)
        self.assertRegex(text, r"(?s)acknowledges the request within .*5 business days.*Disputed:.*same 5 business days")
        self.assertRegex(text, r"(?s)valid takedown request,\s+the next docs change removes the disputed result")
        self.assertIn("corrections and removals in a dated Corrections entry", text)

    def test_benchmark_contact_ac_4_metadata_migration_preserves_comparison(self):
        text = self.report.read_text()
        self.assertIn(f"- {DAY} — metadata:", text)
        self.assertEqual(text.replace(publication.contact_line(self.report) + "\n\n", "")
                         .split("\n## Corrections\n", 1)[0], BODY)
        self.assertEqual(publication.add_missing(self.report, text, DAY), text)
        for name in ("peers.md", "results/2026-08.md"):
            path = ROOT / "docs/benchmarks" / name
            self.assertIn(publication.contact_line(path), path.read_text())

    def test_benchmark_contact_ac_5_detects_missing_contact_and_history(self):
        for path in (self.report, self.roster):
            text = path.read_text()
            write(path, without_contact(text))
            self.assert_problem(path, "missing visible Benchmark contact")
            write(path, text)
        text = self.report.read_text()
        write(self.report, text.split("## Corrections", 1)[0])
        self.assert_problem(self.report, "missing dated Corrections")

    def test_benchmark_contact_ac_5_checks_nested_pages_and_new_roster_aliases(self):
        text = self.roster.read_text().replace(PEER_ROWS, PEER_ROWS + "|`zeta`|new/project-beta|MIT|search|\n")
        write(self.roster, text)
        later = write(self.root / "docs/benchmarks/with spaces/new/comparison.md", "# Comparison\n\n`project-beta`\n")
        unaffected = write(later.with_name("notes.md"), "# Notes\n\nA zippered coat.\n")
        self.git("add", ".")
        self.assert_problem(later, "missing visible Benchmark contact")
        self.assertFalse(any(unaffected.name in line for line in checker.check(self.root)))
        self.publish("with spaces/new/comparison.md", later.read_text())
        self.assertEqual(checker.check(self.root), [])

    def test_benchmark_contact_rejects_missing_contact_on_nested_ripwire_comparison(self):
        write(self.roster, self.roster.read_text().replace(
            PEER_ROWS, PEER_ROWS + "|`ripwire`|redhat-et/ripwire|Apache-2.0|local code map|\n"))
        page = write(self.root / "docs/benchmarks/peers/local/compare.md",
                     "# Local comparison\n\nRipwire returns use sites.\n")
        self.git("add", ".")
        self.assert_problem(page, "missing visible Benchmark contact")
        self.publish("peers/local/compare.md", page.read_text())
        self.assertEqual(checker.check(self.root), [])

    def test_benchmark_contact_ac_5_checks_alias_tokens_and_ignores_email_links(self):
        pattern = checker.tool_pattern(checker.peer_names(PEER_ROWS))
        self.assertEqual(checker.matching_tools(pattern, f"large and divergent; {MAILBOX}"), set())
        for name in ("rg", "ripgrep", "ast-grep", "astgrep", "serena", "repomap", "aider",
                     "codeindex", "code-index-mcp", "vector", "claude-context", "crg",
                     "code-review-graph", "devscout", "Roslyn", "rust-analyzer", "TypeScript"):
            with self.subTest(name=name):
                self.assertIn(name.casefold(), checker.matching_tools(pattern, f"We ran `{name}`."))

    def test_benchmark_contact_ac_5_refuses_hidden_late_and_broken_contacts(self):
        text = self.report.read_text()
        contact = publication.contact_line(self.report)
        for hidden in (f"<!--\n{contact}\n-->", f"```md\n{contact}\n```", f"    {contact}",
                       f'<div hidden>\n\n{contact}\n\n</div>', f"> {contact}"):
            with self.subTest(hidden=hidden):
                write(self.report, text.replace(contact, hidden))
                self.assert_problem(self.report, "missing visible Benchmark contact")
        write(self.report, text.replace("../contact.md", "../../contact.md"))
        self.assert_problem(self.report, "invalid Benchmark contact address or policy link")
        late = without_contact(text).replace("## Corrections", contact + "\n\n## Corrections")
        write(self.report, late)
        self.assert_problem(self.report, "must precede the first comparison table")

    def test_benchmark_contact_ac_5_refuses_malformed_inventory_roster_and_declarations(self):
        for invalid in (b"", b"truncated", b"\xff\0", b"same.md\0same.md\0"):
            with patch.object(checker.subprocess, "check_output", return_value=invalid):
                with self.assertRaisesRegex(publication.PublicationError, CODE):
                    checker.check(self.root)
        with patch.object(checker.subprocess, "check_output", side_effect=subprocess.CalledProcessError(1, ["git"])):
            with self.assertRaisesRegex(publication.PublicationError, CODE):
                checker.check(self.root)
        roster = self.roster.read_text()
        for bad in (PEER_ROWS.replace("owner/serena", ""), PEER_ROWS + PEER_ROWS.splitlines()[-1] + "\n"):
            write(self.roster, roster.replace(PEER_ROWS, bad))
            with self.assertRaisesRegex(publication.PublicationError, f"{CODE}.*peers.md"):
                checker.check(self.root)
        write(self.roster, roster)
        text = self.report.read_text()
        for invalid in (text.replace(DAY, "2026-02-31"), text + "\n## Corrections\n",
                        text + "\n<!--", text + "\n```md\n", text + "\n<div>\n",
                        text + "\n" + publication.contact_line(self.report) + "\n"):
            write(self.report, invalid)
            self.assert_problem(self.report, CODE)
        for invalid in (b"\xff", None):
            if invalid is None:
                self.report.unlink()
            else:
                self.report.write_bytes(invalid)
            with self.assertRaisesRegex(publication.PublicationError, f"{CODE}.*2026-08.md"):
                checker.check(self.root)

    def test_benchmark_contact_ac_5_accepts_withdrawal_with_dated_history(self):
        write(self.report, "# Withdrawn comparison\n\n" + publication.contact_line(self.report)
              + "\n\n## Corrections\n\n- 2026-01-02 — removed: Withdrew the comparison.\n")
        self.assertEqual(checker.check(self.root), [])


class PublicationCommandTests(TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(TemporaryDirectory())).resolve()
        self.doc = self.root / "docs/benchmarks/results/nested/comparison.md"
        self.policy = write(self.root / "docs/benchmarks/contact.md", "# Contact\n")
        self.doc.parent.mkdir(parents=True)

    def cli(self, module, *args):
        output = io.StringIO()
        with redirect_stdout(output), redirect_stderr(output):
            code = module.main(list(args))
        return code, output.getvalue()

    def script(self, name, *args):
        result = subprocess.run([sys.executable, "-B", str(BENCH / name), *map(str, args)],
                                text=True, capture_output=True)
        return result.returncode, result.stdout + result.stderr

    def expect(self, command, status=0, detail=""):
        code, output = command()
        self.assertEqual(code == 0, status == 0, output)
        self.assertIn(detail, output)

    def exercise_report(self, render, check, *, doc=None, exclusive=False, protected=()):
        doc = doc or self.doc
        self.expect(render)
        original = doc.read_text()
        link = os.path.relpath(self.policy, doc.parent)
        contact = (f"Benchmark contact: [{MAILBOX}](mailto:{MAILBOX}) · "
                   f"[Corrections and takedown policy]({link}).")
        self.assertIn(contact, original)
        self.assertLess(original.index(contact), original.index("| ---"))
        self.assertIn(f"- {DAY} — metadata:", original)
        for path in protected:
            self.assertTrue(path.is_file())
        corrected = original.replace("## Corrections", DISPUTE + "## Corrections")
        corrected += "- 2026-01-02 — disputed: Reviewing the sample claim.\n"
        corrected += "- 2026-01-03 — corrected: Clarified the claim outside the table.\n"
        write(doc, corrected)
        self.expect(check)
        self.assertEqual(doc.read_text(), corrected)
        self.expect(render, bool(exclusive), "already exists" if exclusive else "")
        self.assertEqual(doc.read_text(), corrected)
        snapshot = {path: path.read_bytes() for path in protected}
        for invalid in (without_contact(corrected), corrected.replace(MAILBOX, "wrong@invalid.test"),
                        corrected.split("## Corrections", 1)[0]):
            write(doc, invalid)
            self.expect(check, 1)
            self.assertEqual(doc.read_text(), invalid)
        malformed = corrected.replace("2026-01-02", "2026-02-30")
        write(doc, malformed)
        self.expect(render, 1, "already exists" if exclusive else CODE)
        self.assertEqual(doc.read_text(), malformed)
        edited = corrected.replace("| ---", "| :---", 1)
        self.assertNotEqual(edited, corrected)
        write(doc, edited)
        self.expect(render, 1, "already exists" if exclusive else "manual correction")
        self.assertEqual(doc.read_text(), edited)
        for body in (edited, "# Withdrawn\n\n" + contact + "\n\n## Corrections\n\n"):
            withdrawn = body + "- 2026-01-04 — removed: Withdrew the sample result.\n"
            write(doc, withdrawn)
            self.expect(render, 1, "already exists" if exclusive else "withdrawn")
            self.expect(check, 1, "withdrawn")
            self.assertEqual(doc.read_text(), withdrawn)
            for path, content in snapshot.items():
                self.assertEqual(path.read_bytes(), content)

    def test_benchmark_contact_ac_6_typescript_resolution(self):
        fixture = load_module("resolution_fixture", BENCH / "test_ts_resolution_envelope_report.py")
        score = json_file(self.root / "score.json", fixture.ReportTests().score("head"))
        argv = (DAY, "base", "head", self.doc, score)
        self.exercise_report(lambda: self.script("ts_resolution_report.py", *argv),
                             lambda: self.script("ts_resolution_report.py", *argv, "--check"))

    def test_benchmark_contact_ac_6_typescript_envelope(self):
        fixture = load_module("envelope_fixture", BENCH / "test_ts_resolution_envelope_report.py")
        score = json_file(self.root / "score.json", fixture.ReportTests().score("head"))
        synthetic = json_file(self.root / "synthetic.json",
                              {"arm": "head", "rows": 2, "matching": 2, "mismatches": []})
        argv = (DAY, "base", "head", self.doc, score, "--synthetic", synthetic)
        self.exercise_report(lambda: self.script("ts_resolution_envelope_report.py", *argv),
                             lambda: self.script("ts_resolution_envelope_report.py", *argv, "--check"),
                             exclusive=True)

    def test_benchmark_contact_ac_6_typescript_parity(self):
        fixture = load_module("parity_fixture", BENCH / "test_ts_parity_report.py")
        bench, before, after = fixture.scored_bench(self.root)
        argv = (bench, json_file(self.root / "before.json", before),
                json_file(self.root / "after.json", after), self.doc, DAY, fixture.BASE, fixture.HEAD)
        self.exercise_report(lambda: self.script("ts_parity_report.py", *argv),
                             lambda: self.script("ts_parity_report.py", *argv, "--check"))

    def test_benchmark_contact_ac_6_grid_and_headline_share_metadata(self):
        gf = load_module("grid_fixture", BENCH / "grid/tests/test_render.py")
        lf = load_module("headline_fixture", BENCH / "lanes/tests/test_headline.py")
        round_id = lanes_cli.seal.ORIGINAL_ROUND
        round_dir = self.root / "bench/results" / round_id
        json_file(round_dir / "registration.json", {**gf.reg(), "registered": DAY})
        json_file(round_dir / "grid.json", gf.grid())
        seal = self.root / lanes_cli.seal.round_path(round_id)
        json_file(seal / lanes_cli.PREREG,
                  lf.prereg(round=round_id, attempts_max=3))
        for ticket, truth in lf.TRUTH.items():
            entry = dict.fromkeys(lanes_cli.tickets.TRUTH_KEYS)
            entry.update(schema=lanes_cli.tickets.TRUTH_SCHEMA, id=ticket,
                         fix="0" * 40, base="1" * 40, **truth)
            json_file(seal / f"{ticket}-truth.json", entry)
        records, verdicts = lf.fixture()
        for row in records:
            entry = dict.fromkeys(lanes_cli.record.REQUIRED)
            entry.update(row, attempts=[{"outcome": "completed"}])
            json_file(round_dir / "lanes" / f"{row['lane']}.json", entry)
        json_file(round_dir / "judge.json", {"verdicts": verdicts})
        marker_names = (*lanes_cli.headline.SECTIONS, "grid-registered", "grid-cells", "where-peers-win")
        write(self.doc, "# Comparison\n\n" + "\n".join(
            f"<!-- generated:{name} -->\n<!-- /generated -->\n" for name in marker_names))
        params = ("--round", round_id, "--doc", str(self.doc))
        with patch.object(grid_cli, "REPO", self.root), patch.object(lanes_cli, "REPO", self.root), \
                patch.object(lanes_cli, "SEAL_DIR", seal):
            self.expect(lambda: self.cli(grid_cli, "render", *params))
            self.exercise_report(lambda: self.cli(lanes_cli, "headline", *params),
                                 lambda: self.cli(lanes_cli, "headline", *params, "--check"),
                                 protected=(round_dir / "headline.json",))
            withdrawn = self.doc.read_text()
            self.expect(lambda: self.cli(grid_cli, "render", *params), 1, "withdrawn")
            self.expect(lambda: self.cli(grid_cli, "check", *params), 1, "withdrawn")
            self.assertEqual(self.doc.read_text(), withdrawn)
            # Restore the fixture skeleton after the simulated takedown.
            write(self.doc, "# Comparison\n\n" + "\n".join(
                f"<!-- generated:{name} -->\n<!-- /generated -->\n" for name in marker_names))
            self.exercise_report(lambda: self.cli(grid_cli, "render", *params),
                                 lambda: self.cli(grid_cli, "check", *params))

    def test_benchmark_contact_ac_6_replacement_failure_retains_complete_report(self):
        write(self.doc, BODY)
        with patch.object(publication.os, "replace", side_effect=OSError("interrupted publication")):
            with self.assertRaisesRegex(OSError, "interrupted publication"):
                publication.write_text(self.doc, "replacement")
        self.assertEqual(self.doc.read_text(), BODY)
        self.assertEqual(list(self.doc.parent.iterdir()), [self.doc])
        publication.write_text(self.doc, "replacement")
        self.assertEqual(self.doc.read_text(), "replacement")

    def test_benchmark_contact_ac_6_card_batch_preflights_every_document(self):
        fixture = load_module("card_fixture", BENCH / "card/tests/test_card.py")
        directory = self.root / "docs/benchmarks/progress"
        json_file(directory / "0.8.0.json", fixture.make("0.8.0", date=DAY))
        argv = ("--dir", str(directory))
        doc = directory / "0.8.0.md"
        self.exercise_report(lambda: self.cli(card_cli, "render", *argv),
                             lambda: self.cli(card_cli, "check", *argv), doc=doc)
        json_file(directory / "0.7.0.json", fixture.make("0.7.0", date=DAY))
        self.expect(lambda: self.cli(card_cli, "render", *argv), 1, "withdrawn")
        self.assertFalse((directory / "0.7.0.md").exists())


if __name__ == "__main__":
    unittest.main()
