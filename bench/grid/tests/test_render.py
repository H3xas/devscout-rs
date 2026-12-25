import copy
import unittest

import markers
from grid import gridfile, render

TASKS = ["L1", "L2", "R1", "R2", "I1", "I2", "E1", "E2"]
KIND = {"L": "locate", "R": "references", "I": "impact", "E": "e2e-retrieval"}
ARMS = ["devscout", "rg", "astgrep"]


def graded(task, arm, grade="correct", bytes_=100, warm=10.0, calls=1, reach=True, prec=1.0):
    kind = KIND[task[0]]
    text = {"grade": grade, "recall": None if kind in ("locate", "e2e-retrieval") else 1.0,
            "precision": None if kind in ("locate", "e2e-retrieval") else prec, "files": 1}
    oracle = dict(text) if kind in ("references", "impact") else None
    return {"task": task, "arm": arm, "kind": kind, "state": "graded", "text": text, "oracle": oracle,
            "files": ["a.cs"], "rows": 1, "reach": reach, "payload_bytes": bytes_, "tokens": (bytes_ + 3) // 4,
            "cold_ms": warm, "warm_ms": warm, "warm_samples_ms": [warm] * 5, "tool_calls": calls,
            "stream_sha256": "0" * 64, "captured_at": "2026-01-01T00:00:00Z", "calls": []}


def grid():
    cells = []
    for t in TASKS:
        cells.append(graded(t, "devscout", bytes_=200, warm=20.0))
        cells.append(graded(t, "rg", bytes_=100, warm=10.0, calls=4 if t[0] == "I" else 1,
                            grade="partial" if t == "E1" else "correct"))
        if t[0] == "R":
            cells.append(graded(t, "astgrep", bytes_=300, warm=30.0))
        else:
            cells.append({"task": t, "arm": "astgrep", "kind": KIND[t[0]], "state": "not_attempted",
                          "reason": "no symbol table", "quote": "no symbol table or cross-file graph", "calls": []})
    return {"schema": gridfile.SCHEMA, "arms": ARMS, "task_order": TASKS, "cells": cells,
            "environment": {"block": [("Date", "2026-01-01")], "setup": [],
                            "arms": {a: {"state": "run", "url": "u", "version": "1"} for a in ARMS}}}


def reg():
    return {"predictions": {"cells": {"R1.devscout": {"text": "correct", "oracle": "correct"},
                                      "L1.astgrep": {"text": "not_attempted"},
                                      "E1.rg": {"text": "correct"}}},
            "cells": [{"task": "L1", "arm": "rg", "state": "run",
                       "calls": [{"kind": "argv", "argv": ["{rg}", "-n", "a|b", "{C}"]}]},
                      {"task": "L1", "arm": "astgrep", "state": "not_attempted", "quote": "q"}]}


class GridValidationTests(unittest.TestCase):
    def test_complete_grid_validates(self):
        self.assertTrue(gridfile.validate(grid(), ARMS, TASKS))

    def test_missing_cell_rejected(self):
        g = grid()
        g["cells"].pop()
        with self.assertRaises(gridfile.GridError):
            gridfile.validate(g, ARMS, TASKS)

    def test_not_run_without_reason_and_not_attempted_without_quote_rejected(self):
        g = grid()
        g["cells"][2] = dict(g["cells"][2], reason="")
        with self.assertRaises(gridfile.GridError):
            gridfile.validate(g, ARMS, TASKS)
        g = grid()
        g["cells"][2] = dict(g["cells"][2], quote=None)
        with self.assertRaises(gridfile.GridError):
            gridfile.validate(g, ARMS, TASKS)

    def test_graded_reference_cell_needs_both_grades(self):
        g = grid()
        r1 = next(c for c in g["cells"] if c["task"] == "R1" and c["arm"] == "rg")
        r1["oracle"] = None
        with self.assertRaises(gridfile.GridError):
            gridfile.validate(g, ARMS, TASKS)

    def test_graded_cell_missing_field_rejected(self):
        g = grid()
        del g["cells"][0]["warm_ms"]
        with self.assertRaises(gridfile.GridError):
            gridfile.validate(g, ARMS, TASKS)

    def test_run_arm_needs_url_and_version(self):
        g = grid()
        g["environment"]["arms"]["rg"]["version"] = ""
        with self.assertRaises(gridfile.GridError):
            gridfile.validate(g, ARMS, TASKS)

    def test_totals_keep_excluded_states_out_of_denominators(self):
        t = gridfile.totals(grid(), ARMS)
        self.assertEqual(t["astgrep"], {"correct": 2, "partial": 0, "wrong": 0, "not_attempted": 6,
                                        "not_run": 0, "graded": 2})
        self.assertEqual(t["rg"]["partial"], 1)


class WherePeersWinTests(unittest.TestCase):
    def test_leading_arm_per_band_and_metric(self):
        text = render.where_peers_win(grid())
        lines = text.splitlines()
        self.assertEqual(len(lines), 4)
        locate = lines[0]
        self.assertIn("payload bytes rg", locate)
        self.assertIn("warm wall time rg", locate)
        self.assertIn("not attempted: astgrep", locate)
        self.assertIn("correctness by text grade tie, every graded arm (devscout, rg)", locate)

    def test_impact_tool_calls_led_by_the_single_call_arm(self):
        impact = render.where_peers_win(grid()).splitlines()[2]
        self.assertIn("tool calls devscout", impact)

    def test_excluded_arm_never_leads_even_with_best_numbers(self):
        g = grid()
        for c in g["cells"]:
            if c["arm"] == "astgrep" and c["task"] == "R2":
                c.update({"state": "not_run", "reason": "server exited"})
        refs = render.where_peers_win(g).splitlines()[1]
        self.assertIn("not run: astgrep", refs)
        self.assertNotIn("bytes astgrep", refs)

    def test_e2e_correctness_leader(self):
        e2e = render.where_peers_win(grid()).splitlines()[3]
        self.assertIn("correctness by text grade devscout", e2e)


class CheckTests(unittest.TestCase):
    DOC = ("# Results\n\n<!-- generated:where-peers-win -->\n<!-- /generated -->\n\n"
           "<!-- generated:grid-cells -->\n<!-- /generated -->\n")

    def test_check_passes_on_regenerated_and_fails_on_hand_edit_and_missing_marker(self):
        bodies = {k: v for k, v in render.sections(grid(), reg()).items() if k in ("where-peers-win", "grid-cells")}
        doc = markers.replace(self.DOC, bodies)
        self.assertEqual(markers.check(doc, bodies), [])
        edited = doc.replace("payload bytes rg", "payload bytes devscout", 1)
        self.assertEqual(len(markers.check(edited, bodies)), 1)
        trimmed = doc.replace("<!-- generated:grid-cells -->", "")
        self.assertTrue(markers.check(trimmed, bodies))

    def test_render_is_deterministic(self):
        self.assertEqual(render.sections(grid(), reg()), render.sections(copy.deepcopy(grid()), reg()))

    def test_release_setup_describes_mean_break_even_and_preserves_legacy_output(self):
        g = grid()
        g["environment"]["setup"] = [
            {"arm": "devscout", "step": "index", "time": "1.200 s", "bytes": "123",
             "break_even": "never here (slower than rg per task)"},
            {"arm": "rg", "step": "none", "time": "—", "break_even": "n/a"},
        ]
        legacy = render.setup_table(g)
        self.assertIn("| Break-even |", legacy)
        self.assertIn("1.200 s | 123 | never here (slower than rg per task) |", legacy)
        g["release"] = {}
        current = render.setup_table(g)
        self.assertIn("| Break-even (average across shared tasks) |", current)
        self.assertIn("1.200 s | 123 | No break-even at the observed mean |", current)
        self.assertIn("| `rg` | none | — | — | n/a |", current)

    def test_predictions_hold_and_miss(self):
        text = render.predictions(grid(), reg())
        self.assertIn("| R1.devscout | correct / correct | correct / correct | **HOLD** |", text)
        self.assertIn("| E1.rg | correct | partial | **MISS** |", text)
        self.assertIn("| L1.astgrep | not_attempted | not_attempted | **HOLD** |", text)

    def test_registered_table_escapes_pipes(self):
        text = render.registered(reg())
        self.assertIn("a\\|b", text)
        self.assertIn("not attempted: q", text)


if __name__ == "__main__":
    unittest.main()
