import tempfile
import unittest
from pathlib import Path

from lanes import prompts

TICKET = """# G1

- Upstream: MassTransit/MassTransit issue #1, fixed by {fix}
- Base: {base}

## Ticket

Retries stop after a restart.
""".format(fix="a" * 40, base="b" * 40)


class PromptTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        p = self.dir / "prompts"
        p.mkdir()
        (p / "template.md").write_text("You fix tickets.\n\n## Tools\n\n{{TOOLS}}\n\n## Ticket\n\n{{TICKET}}\n")
        (p / "tools-index.md").write_text("Use `devscout find` and `devscout refs`.\nRead files.")
        (p / "tools-none.md").write_text("Use Grep and Glob.\nRead files.")
        (p / "void.md").write_text("Name the files to change.\n\n{{TICKET}}\n")
        (self.dir / "G1-ticket.md").write_text(TICKET)

    def tearDown(self):
        self.tmp.cleanup()

    def read(self, name):
        return (self.dir / "prompts" / name).read_text()

    def test_render_writes_three_prompts_per_ticket(self):
        written = prompts.render(self.dir, ["G1"])
        self.assertEqual(sorted(Path(w).name for w in written), ["G1-index.md", "G1-none.md", "G1-void.md"])

    def test_arms_differ_only_inside_the_tool_section(self):
        prompts.render(self.dir, ["G1"])
        idx, non = self.read("G1-index.md"), self.read("G1-none.md")
        t_idx, t_non = self.read("tools-index.md"), self.read("tools-none.md")
        start = idx.index(t_idx)
        self.assertEqual(idx[:start], non[:start])
        self.assertEqual(idx[start + len(t_idx):], non[start + len(t_non):])
        self.assertEqual(non[start:start + len(t_non)], t_non)
        self.assertIn("Retries stop after a restart.", idx)
        self.assertNotIn("issue #1", idx)
        self.assertNotIn("a" * 40, idx)

    def test_void_prompt_has_ticket_and_no_tool_section(self):
        prompts.render(self.dir, ["G1"])
        void = self.read("G1-void.md")
        self.assertIn("Retries stop after a restart.", void)
        self.assertNotIn("devscout", void)
        self.assertNotIn("Grep", void)

    def test_render_is_deterministic(self):
        prompts.render(self.dir, ["G1"])
        first = self.read("G1-index.md")
        prompts.render(self.dir, ["G1"])
        self.assertEqual(first, self.read("G1-index.md"))
        self.assertTrue(first.endswith("\n"))

    def test_unknown_placeholder_is_an_error(self):
        (self.dir / "prompts/template.md").write_text("{{TOOLS}} {{TICKET}} {{MODEL}}\n")
        with self.assertRaises(prompts.PromptError):
            prompts.render(self.dir, ["G1"])

    def test_missing_placeholder_is_an_error(self):
        (self.dir / "prompts/template.md").write_text("{{TICKET}} only\n")
        with self.assertRaises(prompts.PromptError):
            prompts.render(self.dir, ["G1"])

    def test_placeholder_smuggled_through_a_tool_section_is_an_error(self):
        (self.dir / "prompts/tools-none.md").write_text("Grep {{TICKET}}\n")
        with self.assertRaises(prompts.PromptError):
            prompts.render(self.dir, ["G1"])


if __name__ == "__main__":
    unittest.main()
