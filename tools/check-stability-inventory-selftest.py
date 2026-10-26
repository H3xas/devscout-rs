import importlib.util
import os
import shutil
import subprocess
import sys
import test_temp
import unittest
from pathlib import Path


CHECKER = Path(__file__).with_name("check-stability-inventory.py")
spec = importlib.util.spec_from_file_location("inventory", CHECKER)
inventory = importlib.util.module_from_spec(spec)
spec.loader.exec_module(inventory)

HELP = """devscout -- synthetic inventory fixture.

usage: devscout <command> [args]

index
  init [scope ...]           register root
                             [--no-hooks] [--no-map]
  clear --all                clear cache
  clear --older-than <days>  clear older rows
  clear --session <id>       clear session

query
  find <query> [--resources] search the manifest
  refs <symbol>              show references
  compiler-facts run|import|status  optional facts
  batch < lines.jsonl        answer lines

plumbing
  noop                       exit successfully

  -C <dir>                   choose directory
  -h, --help                 show help
  -V, --version              show version

docs: https://example.com/project/tree/v0.1.0/docs
"""
ROWS = {
    "Stable": ["init", "clear", "find", "refs"],
    "Preview": ["compiler-facts"],
    "Experimental": ["batch"],
    "Internal": ["noop"],
}


def page():
    return "\n".join(
        "## " + tier + "\n\nPolicy prose.\n\n| Surface | Kind | Note |\n"
        "| --- | --- | --- |\n" + "\n".join(
            "| `" + verb + "` | verb | Existing promise. |" for verb in verbs
        ) + "\n" for tier, verbs in ROWS.items()
    )


class Parsers(test_temp.TestCase):
    def test_complete_inventory_and_repeated_usage(self):
        self.assertEqual(inventory.compare(HELP, page()), [])
        self.assertEqual(inventory.parse_help(HELP), {v for rows in ROWS.values() for v in rows})

    def test_new_verb_and_removed_row(self):
        help_body = HELP.replace("query\n", "query\n  z-new [--mode X] describe new surface\n  a-new  describe another surface\n")
        self.assertEqual(inventory.compare(help_body, page()), ["a-new", "z-new"])
        self.assertEqual(inventory.compare(HELP, page().replace(
            "| `refs` | verb | Existing promise. |\n", "")), ["refs"])

    def test_decoys_and_wrong_kind_cannot_supply_verb(self):
        base = page().replace("| `refs` | verb | Existing promise. |", "| `refs` | output | Mentions `refs`. |")
        for decoy in ["Prose mentions `refs`.",
                      "```md\n## Stable\n| `refs` | verb | decoy |\n```",
                      "~~~\n| `refs` | verb | decoy |\n~~~",
                      "<!--\n## Stable\n| `refs` | verb | decoy |\n-->"]:
            with self.subTest(decoy=decoy):
                self.assertEqual(inventory.compare(HELP, decoy + "\n" + base), ["refs"])

    def test_table_inline_code_and_escaped_pipes(self):
        text = page().replace("Existing promise.", r"`a|b` and a\|b and ``x`|y``.")
        self.assertEqual(inventory.compare(HELP, text), [])
        self.assertEqual(inventory.compare(HELP, text.replace("| --- |", "| :---: |")), [])

    def test_malformed_inventory_refuses_before_comparison(self):
        malformed = [
            "", page().replace("## Stable", "## Unknown"),
            page() + "\n## Stable\n", page().replace("## Preview", "## Preview\n## Unrelated"),
            page().replace("| Surface | Kind | Note |", "| Name | Kind | Note |", 1),
            page().replace("| Surface | Kind | Note |\n", "", 1),
            page().replace("| --- | --- | --- |\n", "", 1),
            page().replace("| --- | --- | --- |", "| -- | --- | --- |", 1),
            page().replace("| `init` | verb | Existing promise. |", "| `init` | verb | note | extra |"),
            page().replace("| `init` | verb | Existing promise. |", "`init` | verb | missing leading pipe |"),
            page().replace("| `refs` | verb | Existing promise. |", "`refs` | verb | missing leading pipe |"),
            page().replace("| `init` | verb |", "| | verb |"),
            page().replace("| `init` | verb |", "| `init` | unknown |"),
            page().replace("| `init` | verb |", "| `init` | |"),
            page().replace("| `init` | verb |", "| init | verb |"),
            page().replace("| `init` | verb |", "| `init`, `other` | verb |"),
            page().replace("| `init` | verb |", "| `init` suffix | verb |"),
            page().replace("| `init` | verb |", "| `Init` | verb |"),
            page().replace("| `init` | verb |", "| `init | verb |"),
            page().replace("## Preview", "| Surface | Kind | Note |\n\n## Preview"),
            page().replace("| `noop` | verb | Existing promise. |", ""),
            page().replace("| `refs` |", "| `init` |"),
            page().replace("| `noop` |", "| `init` |"),
            page() + "\n<!-- never closed", page() + "\n```md\nnever closed",
        ]
        for text in malformed:
            with self.subTest(text=text):
                with self.assertRaises(inventory.Refusal):
                    inventory.compare(HELP, text)

    def test_malformed_help_refuses(self):
        malformed = [
            "", HELP.rstrip(), HELP[:HELP.index("docs:")],
            HELP.replace("index\n", "new-group\n"),
            HELP.replace("plumbing\n  noop                       exit successfully", "plumbing"),
            HELP.replace("  refs <symbol>              show references", "  refs <symbol>"),
            HELP.replace("  refs <symbol>", "  Refs <symbol>"),
            HELP.replace("  refs <symbol>", "  refs [--bad"),
            HELP.replace("  refs <symbol>", "  refs ]broken"),
            HELP.replace("  refs <symbol>", "  refs <broken"),
            HELP.replace("query\n", "query\n    [--orphan]\n"),
            HELP.replace("[--no-hooks] [--no-map]", "unrecognized continuation"),
            HELP.replace("[--no-hooks] [--no-map]", "[bogus continuation]"),
            HELP.replace("  -h, --help", "  --??"),
            HELP.replace("query\n", "query\nquery\n"),
            HELP.replace("  batch < lines.jsonl", "  batch <"),
        ]
        for text in malformed:
            with self.subTest(text=text):
                with self.assertRaises(inventory.Refusal):
                    inventory.parse_help(text)


class Processes(test_temp.TestCase):
    def setUp(self):
        self.temp = test_temp.TemporaryDirectory(prefix="inventory tests ")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.tools = self.root / "tools"
        self.tools.mkdir()
        self.checker = self.tools / CHECKER.name
        shutil.copyfile(CHECKER, self.checker)
        self.page = self.root / inventory.PAGE
        self.page.parent.mkdir(parents=True)
        self.page.write_text(page(), encoding="utf-8")
        home = self.root / "home"
        home.mkdir()
        self.env = dict(os.environ, HOME=str(home), SCOUT_REGISTRY=str(home / "registry.json"),
                        SCOUT_CONTENT_DB=str(home / "content.db"))
        self.env.pop("SCOUT_EXPERIMENTAL", None)
        self.binary = self.root / "fake binary"
        self.fake("sys.stdout.write(" + repr(HELP) + ")")

    def fake(self, code):
        self.binary.write_text("#!" + sys.executable + "\nimport sys, time\n"
                               "assert sys.argv[1:] == ['--help']\n" + code + "\n", encoding="utf-8")
        self.binary.chmod(0o755)

    def run_checker(self, args=None):
        return subprocess.run([sys.executable, str(self.checker), *(
            ["--binary", "./fake binary"] if args is None else args)], cwd=self.root,
            env=self.env, capture_output=True, timeout=15)

    def assert_status(self, result, status):
        self.assertEqual(result.returncode, status, (result.stdout, result.stderr))
        if status:
            self.assertNotIn(b"advertised verbs covered", result.stdout + result.stderr)
            self.assertTrue(result.stderr)
        if status == 2:
            self.assertIn(b"stability inventory refused:", result.stderr)
            self.assertNotIn(b"Traceback", result.stderr)
            self.assertNotIn(b"missing verb", result.stderr)

    def test_relative_binary_with_spaces_and_repo_relative_page(self):
        self.assert_status(self.run_checker(), 0)
        self.fake("sys.stdout.write(" + repr(HELP.replace("query\n", "query\n  new-verb [--value V] describe new surface\n")) + ")")
        result = self.run_checker()
        self.assert_status(result, 1)
        self.assertIn(b"docs/reference/stability.md: missing verb new-verb", result.stderr)

    def test_malformed_arguments(self):
        for args in [[], ["--binary"], ["--binary", ""], ["--bin", "x"],
                     ["--unknown"], ["--self-test", "--self-test"],
                     ["--self-test", "--binary", "x"], ["--binary", "--self-test"],
                     ["--binary", str(self.binary), "--binary", str(self.binary)],
                     ["--binary", str(self.binary), "extra"]]:
            with self.subTest(args=args):
                self.assert_status(self.run_checker(args), 2)

    def test_failed_missing_unexecutable_and_invalid_utf8_binary(self):
        self.fake("sys.stderr.write('reason'); sys.exit(7)")
        self.assert_status(self.run_checker(), 2)
        self.fake("sys.stdout.buffer.write(b'\\xff')")
        self.assert_status(self.run_checker(), 2)
        self.binary.chmod(0o644)
        self.assert_status(self.run_checker(), 2)
        self.binary.unlink()
        self.assert_status(self.run_checker(), 2)

    def test_invalid_unreadable_or_covered_but_malformed_page(self):
        for content in [b"\xff", page().replace("| `noop` |", "| `init` |").encode(), b""]:
            self.page.write_bytes(content)
            self.assert_status(self.run_checker(), 2)
        self.page.unlink()
        self.assert_status(self.run_checker(), 2)
        self.page.mkdir()
        self.assert_status(self.run_checker(), 2)

    def test_process_truncated_help_refuses(self):
        self.fake("sys.stdout.write(" + repr(HELP.split("docs:")[0]) + ")")
        self.assert_status(self.run_checker(), 2)

    def test_timeout_never_uses_partial_help(self):
        self.fake("sys.stdout.write(" + repr(HELP) + "); sys.stdout.flush(); time.sleep(30)")
        with self.assertRaises(inventory.Refusal):
            inventory.read_help(self.binary, timeout=0.02)
        result = self.run_checker()
        self.assert_status(result, 2)
        self.assertIn(b"timed out", result.stderr)

    def test_selftest_failure_propagates(self):
        runner = self.tools / "check-stability-inventory-selftest.py"
        runner.write_text("import sys\nsys.exit(1)\n", encoding="utf-8")
        self.assert_status(self.run_checker(["--self-test"]), 2)


if __name__ == "__main__":
    unittest.main(verbosity=2)
