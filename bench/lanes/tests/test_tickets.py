import json
import tempfile
import unittest
from pathlib import Path

from lanes import tickets

TICKET = """# G1

- Upstream: MassTransit/MassTransit issue #1234, fixed by aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
- Base: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb

## Ticket

Messages sent after a restart are lost.

They never reach the consumer.

"""


def truth(**over):
    t = {"schema": "agent-outcome-truth/1", "id": "G1", "repo": "MassTransit/MassTransit",
         "issue": 1234, "fix": "a" * 40, "base": "b" * 40,
         "files": ["src/A.cs", "src/B.cs"], "hunks": {"src/A.cs": [[3, 1]], "src/B.cs": [[5, 0]]},
         "graph_only": ["src/B.cs"], "best_term": "restart", "best_term_recall": 0.5,
         "excluded_test_files": []}
    t.update(over)
    return t


class TicketTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, name, text):
        p = self.dir / name
        p.write_text(text)
        return p

    def test_ticket_text_is_only_the_ticket_section(self):
        p = self.write("G1-ticket.md", TICKET)
        self.assertEqual(tickets.ticket_text(p),
                         "Messages sent after a restart are lost.\n\nThey never reach the consumer.")

    def test_ticket_metadata(self):
        meta = tickets.ticket_meta(self.write("G1-ticket.md", TICKET))
        self.assertEqual(meta, {"id": "G1", "repo": "MassTransit/MassTransit", "issue": 1234,
                                "fix": "a" * 40, "base": "b" * 40})

    def test_missing_ticket_section_is_an_error(self):
        p = self.write("G1-ticket.md", "# G1\n\nno section\n")
        with self.assertRaises(tickets.TicketError):
            tickets.ticket_text(p)

    def test_empty_ticket_section_is_an_error(self):
        p = self.write("G1-ticket.md", "# G1\n\n## Ticket\n\n\n")
        with self.assertRaises(tickets.TicketError):
            tickets.ticket_text(p)

    def test_section_stops_at_next_heading(self):
        p = self.write("G1-ticket.md", TICKET + "## Notes\n\nhidden\n")
        self.assertNotIn("hidden", tickets.ticket_text(p))

    def test_load_truth_accepts_a_valid_file(self):
        p = self.write("G1-truth.json", json.dumps(truth()))
        self.assertEqual(tickets.load_truth(p)["id"], "G1")

    def test_load_truth_rejects_bad_files(self):
        bad = [
            truth(schema="other/1"),
            {k: v for k, v in truth().items() if k != "fix"},
            truth(files=["src/B.cs", "src/A.cs"]),
            truth(files=["src/A.cs", "src/A.cs"], hunks={"src/A.cs": [[1, 1]]}, graph_only=[]),
            truth(hunks={"src/A.cs": [[3, 1]], "src/C.cs": [[1, 1]]}),
            truth(graph_only=["src/C.cs"]),
            truth(fix="short"),
            truth(files=[]),
        ]
        for i, t in enumerate(bad):
            p = self.write(f"bad{i}.json", json.dumps(t))
            with self.subTest(i=i), self.assertRaises(tickets.TicketError):
                tickets.load_truth(p)


if __name__ == "__main__":
    unittest.main()
