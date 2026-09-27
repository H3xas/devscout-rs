import copy
import io
import json
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

from card import card
from card import __main__ as cli

SOURCES = [{"id": "here", "title": "Results here", "path": "../results/here.md"},
           {"id": "prev", "title": "Earlier run", "path": "../results/prev.md"}]


def line(lid, value=None, status="measured", source="here", **extra):
    out = {"id": lid, "status": status}
    if status == "not_measured":
        out["value"] = None
        out["reason"] = extra.pop("reason", "not run at this tree")
    else:
        out["value"] = value
        out["source"] = source
    out.update(extra)
    return out


def full_lines(overrides=None):
    """Every registered line, measured with a plain value unless overridden."""
    overrides = overrides or {}
    values = {
        "graph.precise_precision": 0.993,
        "graph.precise_fp_wrong": 170,
        "graph.precise_fp_external": 0,
        "graph.precise_structural": 0,
        "reach.default_precise_ext_recall": 0.571,
        "reach.enriched_precise_ext_recall": 0.921,
        "answers.text_grading": {"devscout": {"correct": 4, "partial": 4, "wrong": 0}},
        "answers.oracle_grading": {"devscout": {"correct": 5, "partial": 3, "wrong": 0}},
        "outcome.coverage": {"index": 0.75, "none": 0.5},
        "outcome.cost": {"index": 1200000, "none": 1500000},
        "breadth.dotnet_target_rows": 12,
        "breadth.languages": "C#",
    }
    out = []
    for lid in card.LINE_IDS:
        if lid in overrides:
            if overrides[lid] is None:
                continue
            out.append(overrides[lid])
        else:
            out.append(line(lid, values[lid]))
    return out


def make(version, lines=None, prior=None, date="2026-09-28"):
    return {"schema": "progress-card/1", "version": version, "date": date,
            "tree": {"ref": f"v{version}", "commit": "0" * 40},
            "sources": copy.deepcopy(SOURCES),
            "lines": lines if lines is not None else full_lines(),
            "prior": prior or []}


class CardTestCase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, c):
        (self.dir / f"{c['version']}.json").write_text(json.dumps(c, indent=1))

    def row(self, text, label):
        for ln in text.splitlines():
            if ln.startswith(f"| {label} |"):
                return [c.strip() for c in ln.strip("|").split("|")]
        self.fail(f"no row for {label}:\n{text}")


class DeltaTests(CardTestCase):
    def test_delta_skips_a_release_that_did_not_measure_the_line(self):
        self.write(make("0.8.0", full_lines({"graph.precise_precision": line("graph.precise_precision", 0.990)})))
        self.write(make("0.9.0", full_lines({"graph.precise_precision": line(
            "graph.precise_precision", status="not_measured", reason="release run skipped it")})))
        self.write(make("1.0.0", full_lines({"graph.precise_precision": line("graph.precise_precision", 0.995)})))
        cards = card.load_dir(self.dir)
        text = card.render(cards, "1.0.0")
        cells = self.row(text, card.LINES["graph.precise_precision"]["label"])
        self.assertEqual(cells[2], "+0.005")
        self.assertEqual(cells[3], "0.8.0")
        mid = card.render(cards, "0.9.0")
        self.assertIn("release run skipped it", mid.split("## Not measured")[1])

    def test_no_earlier_measurement(self):
        self.write(make("0.8.0"))
        text = card.render(card.load_dir(self.dir), "0.8.0")
        cells = self.row(text, card.LINES["graph.precise_fp_wrong"]["label"])
        self.assertEqual(cells[2], "—")
        self.assertEqual(cells[3], "no earlier measurement")

    def test_prior_entries_supply_the_earlier_release(self):
        c = make("0.8.0", prior=[{"version": "0.7.0", "source": "prev",
                                  "values": {"graph.precise_fp_wrong": 288}}])
        self.write(c)
        text = card.render(card.load_dir(self.dir), "0.8.0")
        cells = self.row(text, card.LINES["graph.precise_fp_wrong"]["label"])
        self.assertEqual(cells[2], "-118")
        self.assertEqual(cells[3], "0.7.0")

    def test_most_recent_earlier_release_wins(self):
        c = make("0.8.0", prior=[{"version": "0.6.0", "source": "prev", "values": {"graph.precise_fp_wrong": 300}},
                                 {"version": "0.7.0", "source": "prev", "values": {"graph.precise_fp_wrong": 288}}])
        self.write(c)
        cells = self.row(card.render(card.load_dir(self.dir), "0.8.0"),
                         card.LINES["graph.precise_fp_wrong"]["label"])
        self.assertEqual(cells[3], "0.7.0")

    def test_semver_order_is_numeric(self):
        self.write(make("0.9.0", full_lines({"breadth.dotnet_target_rows": line("breadth.dotnet_target_rows", 12)})))
        self.write(make("0.10.0", full_lines({"breadth.dotnet_target_rows": line("breadth.dotnet_target_rows", 20)})))
        cards = card.load_dir(self.dir)
        self.assertEqual([c["version"] for c in cards], ["0.9.0", "0.10.0"])
        cells = self.row(card.render(cards, "0.10.0"), card.LINES["breadth.dotnet_target_rows"]["label"])
        self.assertEqual((cells[2], cells[3]), ("+8", "0.9.0"))

    def test_object_values_get_per_key_deltas(self):
        self.write(make("0.8.0"))
        self.write(make("0.9.0", full_lines({"answers.text_grading": line(
            "answers.text_grading", {"devscout": {"correct": 5, "partial": 3, "wrong": 0}})})))
        cells = self.row(card.render(card.load_dir(self.dir), "0.9.0"),
                         card.LINES["answers.text_grading"]["label"])
        self.assertIn("devscout.correct +1", cells[2])
        self.assertIn("devscout.partial -1", cells[2])
        self.assertIn("devscout.wrong +0", cells[2])

    def test_string_values_report_change(self):
        self.write(make("0.8.0"))
        self.write(make("0.9.0", full_lines({"breadth.languages": line("breadth.languages", "C#, Rust")})))
        cells = self.row(card.render(card.load_dir(self.dir), "0.9.0"), card.LINES["breadth.languages"]["label"])
        self.assertEqual(cells[2], "changed from C#")

    def test_reach_lines_state_the_decision_rule(self):
        self.write(make("0.8.0"))
        text = card.render(card.load_dir(self.dir), "0.8.0")
        self.assertIn("0.571 (below 0.70)", self.row(text, card.LINES["reach.default_precise_ext_recall"]["label"])[1])
        self.assertIn("0.921 (meets 0.70)", self.row(text, card.LINES["reach.enriched_precise_ext_recall"]["label"])[1])

    def test_prediction_and_source_are_cited(self):
        l = line("graph.precise_precision", 0.993, status="carried", source="prev",
                 prediction={"text": "0.993", "source": "prev", "verdict": "HOLD"})
        self.write(make("0.8.0", full_lines({"graph.precise_precision": l})))
        cells = self.row(card.render(card.load_dir(self.dir), "0.8.0"), card.LINES["graph.precise_precision"]["label"])
        self.assertIn("HOLD", cells[4])
        self.assertIn("Earlier run", cells[4])
        self.assertIn("carried", cells[5])
        self.assertIn("Earlier run", cells[5])


class ValidationTests(CardTestCase):
    def test_conflicting_values_for_one_release_are_rejected(self):
        self.write(make("0.7.0", full_lines({"graph.precise_fp_wrong": line("graph.precise_fp_wrong", 170)})))
        self.write(make("0.8.0", prior=[{"version": "0.7.0", "source": "prev",
                                         "values": {"graph.precise_fp_wrong": 288}}]))
        with self.assertRaises(card.CardError) as e:
            card.load_dir(self.dir)
        self.assertIn("graph.precise_fp_wrong", str(e.exception))

    def test_equal_values_from_two_sources_are_accepted(self):
        self.write(make("0.7.0", full_lines({"graph.precise_fp_wrong": line("graph.precise_fp_wrong", 170)})))
        self.write(make("0.8.0", prior=[{"version": "0.7.0", "source": "prev",
                                         "values": {"graph.precise_fp_wrong": 170}}]))
        self.assertEqual(len(card.load_dir(self.dir)), 2)

    def test_missing_registered_line_is_rejected(self):
        self.write(make("0.8.0", full_lines({"breadth.languages": None})))
        with self.assertRaises(card.CardError) as e:
            card.load_dir(self.dir)
        self.assertIn("breadth.languages", str(e.exception))

    def test_unknown_and_duplicate_lines_are_rejected(self):
        lines = full_lines() + [line("graph.bogus", 1)]
        with self.assertRaises(card.CardError):
            card.validate(make("0.8.0", lines))
        lines = full_lines() + [line("breadth.languages", "C#")]
        with self.assertRaises(card.CardError):
            card.validate(make("0.8.0", lines))

    def test_not_measured_needs_a_reason_and_no_value(self):
        bad = {"id": "breadth.languages", "status": "not_measured", "value": None}
        with self.assertRaises(card.CardError):
            card.validate(make("0.8.0", full_lines({"breadth.languages": bad})))
        bad = {"id": "breadth.languages", "status": "not_measured", "value": "C#", "reason": "x"}
        with self.assertRaises(card.CardError):
            card.validate(make("0.8.0", full_lines({"breadth.languages": bad})))

    def test_unknown_source_and_bad_verdict_are_rejected(self):
        with self.assertRaises(card.CardError):
            card.validate(make("0.8.0", full_lines({"breadth.languages": line("breadth.languages", "C#", source="nope")})))
        l = line("breadth.languages", "C#", prediction={"text": "C#", "source": "here", "verdict": "PASS"})
        with self.assertRaises(card.CardError):
            card.validate(make("0.8.0", full_lines({"breadth.languages": l})))

    def test_prior_must_precede_the_card(self):
        c = make("0.8.0", prior=[{"version": "0.8.0", "source": "prev", "values": {"graph.precise_fp_wrong": 1}}])
        with self.assertRaises(card.CardError):
            card.validate(c)

    def test_file_name_must_match_version(self):
        (self.dir / "0.9.0.json").write_text(json.dumps(make("0.8.0")))
        with self.assertRaises(card.CardError):
            card.load_dir(self.dir)

    def test_bad_schema_and_version_are_rejected(self):
        c = make("0.8.0")
        c["schema"] = "progress-card/2"
        with self.assertRaises(card.CardError):
            card.validate(c)
        with self.assertRaises(card.CardError):
            card.validate(make("0.8"))


class CliTests(CardTestCase):
    def run_cli(self, *args):
        out, err = io.StringIO(), io.StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            code = cli.main(list(args))
        return code, out.getvalue() + err.getvalue()

    def test_check_passes_after_render_and_fails_on_edit_or_missing(self):
        self.write(make("0.8.0"))
        code, text = self.run_cli("check", "--dir", str(self.dir))
        self.assertEqual(code, 1)
        self.assertIn("0.8.0.md", text)
        self.assertEqual(self.run_cli("render", "--dir", str(self.dir))[0], 0)
        self.assertEqual(self.run_cli("check", "--dir", str(self.dir))[0], 0)
        md = self.dir / "0.8.0.md"
        md.write_text(md.read_text().replace("0.993", "0.999", 1))
        code, text = self.run_cli("check", "--dir", str(self.dir))
        self.assertEqual(code, 1)
        self.assertIn("0.8.0.md", text)

    def test_render_is_deterministic(self):
        self.write(make("0.8.0"))
        self.run_cli("render", "--dir", str(self.dir))
        first = (self.dir / "0.8.0.md").read_bytes()
        self.run_cli("render", "--dir", str(self.dir))
        self.assertEqual(first, (self.dir / "0.8.0.md").read_bytes())

    def test_validate_reports_errors(self):
        self.write(make("0.8.0", full_lines({"breadth.languages": None})))
        code, text = self.run_cli("validate", "--dir", str(self.dir))
        self.assertEqual(code, 1)
        self.assertIn("breadth.languages", text)
        self.assertEqual(self.run_cli("check", "--dir", str(self.dir))[0], 1)

    def test_empty_or_missing_directory_fails(self):
        self.assertEqual(self.run_cli("check", "--dir", str(self.dir))[0], 1)
        self.assertEqual(self.run_cli("validate", "--dir", str(self.dir))[0], 1)
        self.assertEqual(self.run_cli("check", "--dir", str(self.dir / "absent"))[0], 1)

    def test_card_markdown_without_json_fails_check(self):
        self.write(make("0.8.0"))
        self.run_cli("render", "--dir", str(self.dir))
        (self.dir / "0.7.0.md").write_text("stray\n")
        self.assertEqual(self.run_cli("check", "--dir", str(self.dir))[0], 1)


if __name__ == "__main__":
    unittest.main()
