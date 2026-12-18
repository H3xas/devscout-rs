import copy
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import markers
from lanes import headline
from lanes import __main__ as cli

MODEL = "model-under-test"
TOOLS = {"index": ["Bash", "Read", "Edit", "Write"], "none": ["Bash", "Grep", "Glob", "Read", "Edit", "Write"],
         "void": []}


def prereg(**over):
    order = []
    for g in ("G1", "G2"):
        for r in range(1, 6):
            order += [f"{g}-index-{r}", f"{g}-none-{r}"]
        order.append(f"{g}-void")
    p = {"schema": "agent-outcome-prereg/1", "tree": {"ref": "v0.8.0", "commit": "c" * 40},
         "model": MODEL, "effort": "xhigh", "cli_version": "9.9.9",
         "tickets": ["G1", "G2"], "arms": ["index", "none"], "runs_per_arm": 5, "void_runs": 1,
         "arm_tools": {a: {"tools": t, "allowed": []} for a, t in TOOLS.items()},
         "void_threshold": 0.5, "lane_order": order, "predictions": []}
    p.update(over)
    return p


TRUTH = {
    "G1": {"files": ["a.cs", "b.cs", "c.cs", "d.cs"], "hunks": {"a.cs": [[1, 1]], "b.cs": [[5, 2]]},
           "graph_only": ["c.cs", "d.cs"]},
    "G2": {"files": ["p.cs", "q.cs", "r.cs", "s.cs"], "hunks": {"p.cs": [[1, 1]]}, "graph_only": ["s.cs"]},
}


def record(lane, touched, context, turns=10, state="completed", hunks=None, void_answer=None):
    g, arm = lane.split("-")[0], lane.split("-")[1]
    r = {"schema": "lane-record/1", "lane": lane, "ticket": g, "arm": arm,
         "run": None if arm == "void" else int(lane.split("-")[2]),
         "state": state, "stop_reason": "end_turn" if state == "completed" else "cap:turns",
         "init": {"model": MODEL, "tools": list(reversed(TOOLS[arm])), "mcp_servers": []},
         "turns": turns, "usage": [{"context": context // turns}] * turns,
         "context_total": context, "touched_files": touched, "hunks": hunks or {},
         "integrity": {"outside_paths": 0}}
    if void_answer is not None:
        r["void_answer"] = void_answer
    return r


def fixture():
    recs, verdicts = [], {}
    for r in range(1, 6):
        recs.append(record(f"G1-index-{r}", ["a.cs", "b.cs", "c.cs"], 1000 * r,
                           hunks={"a.cs": [[1, 1]], "b.cs": [[6, 1]]}))
        recs.append(record(f"G1-none-{r}", ["a.cs"], 2000 * r))
        recs.append(record(f"G2-index-{r}", ["p.cs", "q.cs"], 500))
        recs.append(record(f"G2-none-{r}", ["p.cs"], 700))
        verdicts[f"G1-index-{r}"] = {"verdict": "correct"}
        verdicts[f"G1-none-{r}"] = {"verdict": "partial" if r < 3 else "wrong"}
        verdicts[f"G2-index-{r}"] = {"verdict": "partial"}
        verdicts[f"G2-none-{r}"] = {"verdict": "wrong"}
    recs.append(record("G1-void", [], 0, turns=1, void_answer=["x.cs"]))
    recs.append(record("G2-void", [], 0, turns=1, void_answer=["p.cs", "q.cs"]))
    return recs, verdicts


class BuildTests(unittest.TestCase):
    def test_per_ticket_coverage_and_paired_differences(self):
        recs, verdicts = fixture()
        h = headline.build(prereg(), TRUTH, recs, verdicts)
        t = h["tickets"]["G1"]["arms"]
        self.assertEqual(t["index"]["file_coverage"]["median"], 0.75)
        self.assertEqual(t["none"]["file_coverage"]["median"], 0.25)
        self.assertEqual(t["index"]["hunk_coverage"]["median"], 1.0)
        self.assertEqual(t["index"]["graph_only_coverage"]["median"], 0.5)
        self.assertEqual(t["index"]["context_total"]["median"], 3000)
        self.assertEqual(h["tickets"]["G1"]["paired"]["file_coverage"], 0.5)
        self.assertEqual(h["tickets"]["G1"]["paired"]["context_total"], -3000)

    def test_void_reaching_threshold_excludes_the_ticket(self):
        recs, verdicts = fixture()
        h = headline.build(prereg(), TRUTH, recs, verdicts)
        self.assertEqual(h["void"]["G2"]["coverage"], 0.5)
        self.assertTrue(h["void"]["G2"]["excluded"])
        self.assertFalse(h["void"]["G1"]["excluded"])
        self.assertEqual(h["included_tickets"], ["G1"])
        self.assertEqual(h["arms"]["index"]["runs"], 5)
        self.assertEqual(h["arms"]["index"]["judge"], {"correct": 5, "partial": 0, "wrong": 0})

    def test_stopped_lanes_are_counted_and_graded(self):
        recs, verdicts = fixture()
        for r in recs:
            if r["lane"] == "G1-none-4":
                r["state"] = "stopped"
                r["stop_reason"] = "cap:context"
        h = headline.build(prereg(), TRUTH, recs, verdicts)
        self.assertEqual(h["arms"]["none"]["stopped"], 1)
        self.assertEqual(h["tickets"]["G1"]["arms"]["none"]["stopped"], 1)
        self.assertEqual(h["arms"]["none"]["runs"], 5)
        self.assertEqual(sum(h["arms"]["none"]["judge"].values()), 5)
        self.assertEqual(h["tickets"]["G1"]["arms"]["none"]["file_coverage"]["n"], 5)

    def test_grid_arm_is_refused(self):
        recs, verdicts = fixture()
        recs[0] = dict(recs[0], arm="rg")
        with self.assertRaises(headline.HeadlineError):
            headline.build(prereg(), TRUTH, recs, verdicts)
        with self.assertRaises(headline.HeadlineError):
            headline.build(prereg(arms=["index", "serena"]), TRUTH, fixture()[0], verdicts)

    def test_init_mismatch_is_refused(self):
        for field, value in (("model", "other"), ("tools", ["Bash", "WebFetch"]),
                             ("mcp_servers", [{"name": "x", "status": "connected"}])):
            recs, verdicts = fixture()
            recs[1] = copy.deepcopy(recs[1])
            recs[1]["init"][field] = value
            with self.subTest(field=field), self.assertRaises(headline.HeadlineError):
                headline.build(prereg(), TRUTH, recs, verdicts)

    def test_missing_lane_or_verdict_is_refused(self):
        recs, verdicts = fixture()
        with self.assertRaises(headline.HeadlineError):
            headline.build(prereg(), TRUTH, recs[1:], verdicts)
        del verdicts["G1-index-1"]
        with self.assertRaises(headline.HeadlineError):
            headline.build(prereg(), TRUTH, fixture()[0], verdicts)

    def test_integrity_breach_is_excluded_and_reported(self):
        recs, verdicts = fixture()
        recs[0]["integrity"] = {"outside_paths": 2}
        h = headline.build(prereg(), TRUTH, recs, verdicts)
        self.assertEqual(h["integrity_breaches"], ["G1-index-1"])
        self.assertEqual(h["tickets"]["G1"]["arms"]["index"]["file_coverage"]["n"], 4)

    def test_classifier_flags_are_counted_by_arm_without_entering_aggregates(self):
        recs, verdicts = fixture()
        for r in recs:
            if r["lane"] in ("G1-index-1", "G1-none-2", "G2-void"):
                r["integrity"] = {"outside_paths": 1, "classifier_error": True}
                verdicts.pop(r["lane"], None)
        h = headline.build(prereg(), TRUTH, recs, verdicts)
        self.assertEqual(h["classifier_flags_by_arm"], {"index": 1, "none": 1, "void": 1})
        self.assertEqual(h["integrity_breaches"], ["G1-index-1", "G1-none-2", "G2-void"])
        self.assertIsNone(h["void"]["G2"]["coverage"])
        self.assertFalse(h["void"]["G2"]["excluded"])
        self.assertEqual(h["tickets"]["G1"]["arms"]["index"]["file_coverage"]["n"], 4)

    def test_classifier_rule_prints_the_count_per_arm_even_when_it_is_zero(self):
        recs, verdicts = fixture()
        line = "Lanes left out after a classifier error, by arm: `index` 0, `none` 0, `void` 0."
        ruled = headline.build(prereg(classifier_rule="exclude"), TRUTH, recs, verdicts)
        self.assertIn(line, headline.render_sections(ruled)["agent-outcome-void"])
        earlier = headline.build(prereg(), TRUTH, recs, verdicts)
        self.assertNotIn("classifier_flags_by_arm", earlier)
        self.assertNotIn("classifier", headline.render_sections(earlier)["agent-outcome-void"])


def pred(pid, predicate):
    return {"id": pid, "text": pid, "predicate": predicate}


class PredictionTests(unittest.TestCase):
    def verdicts(self, predictions):
        recs, verdicts = fixture()
        h = headline.build(prereg(predictions=predictions), TRUTH, recs, verdicts)
        return {p["id"]: p["verdict"] for p in h["predictions"]}

    def cmp(self, metric, op, margin, mode="abs", scope="each_ticket", n=None):
        p = {"metric": metric, "stat": "median", "scope": scope,
             "compare": {"arm_a": "index", "arm_b": "none", "op": op, "margin": margin, "mode": mode}}
        if n is not None:
            p["n"] = n
        return p

    def test_comparative_ops(self):
        v = self.verdicts([
            pred("gt-hold", self.cmp("file_coverage", ">", 0.4)),
            pred("gt-miss", self.cmp("file_coverage", ">", 0.5)),
            pred("ge-hold", self.cmp("file_coverage", ">=", 0.5)),
            pred("lt-ratio-hold", self.cmp("context_total", "<", 0.8, mode="ratio")),
            pred("le-ratio-hold", self.cmp("context_total", "<=", 0.5, mode="ratio")),
            pred("lt-ratio-miss", self.cmp("context_total", "<", 0.5, mode="ratio")),
            pred("n-hold", self.cmp("judge_correct_or_partial", ">=", 1, scope="at_least_n_tickets", n=1)),
            pred("n-miss", self.cmp("judge_correct_or_partial", ">=", 1, scope="at_least_n_tickets", n=2)),
        ])
        self.assertEqual(v, {"gt-hold": "HOLD", "gt-miss": "MISS", "ge-hold": "HOLD",
                             "lt-ratio-hold": "HOLD", "le-ratio-hold": "HOLD", "lt-ratio-miss": "MISS",
                             "n-hold": "HOLD", "n-miss": "MISS"})

    def test_absolute_form(self):
        v = self.verdicts([
            pred("a1", {"metric": "file_coverage", "arm": "index", "op": ">=", "value": 0.75}),
            pred("a2", {"metric": "file_coverage", "arm": "none", "op": ">", "value": 0.25}),
            pred("a3", {"metric": "turns", "arm": "none", "ticket": "G1", "op": "<=", "value": 10}),
            pred("a4", {"metric": "judge_correct_or_partial", "arm": "none", "op": "<", "value": 2}),
            pred("a5", {"metric": "context_total", "arm": "index", "op": "<", "value": 3000}),
        ])
        self.assertEqual(v, {"a1": "HOLD", "a2": "MISS", "a3": "HOLD", "a4": "MISS", "a5": "MISS"})

    def test_ratio_over_zero_is_serializable(self):
        recs, verdicts = fixture()
        for r in range(1, 6):
            verdicts[f"G1-none-{r}"] = {"verdict": "wrong"}
        p = prereg(predictions=[pred("r", self.cmp("judge_correct_or_partial", ">", 1, mode="ratio"))])
        h = headline.build(p, TRUTH, recs, verdicts)
        self.assertEqual(h["predictions"][0]["verdict"], "HOLD")
        self.assertIn('"inf"', headline.dumps(h))

    def test_bad_predicate_is_an_error(self):
        recs, verdicts = fixture()
        with self.assertRaises(headline.HeadlineError):
            headline.build(prereg(predictions=[pred("x", {"metric": "bytes", "arm": "index", "op": "<",
                                                          "value": 1})]), TRUTH, recs, verdicts)


class CommandTests(unittest.TestCase):
    def test_headline_renders_and_checks_completed_round(self):
        registration = prereg(attempts_max=3)
        records, verdicts = fixture()
        by_lane = {row["lane"]: dict(row, attempts=[{"outcome": "completed"}]) for row in records}
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            round_id = "2026-09-28-0.8.0"
            results = root / "bench" / "results" / round_id
            results.mkdir(parents=True)
            (results / "judge.json").write_text(json.dumps({"verdicts": verdicts}), encoding="utf-8")
            doc = root / "results.md"
            doc.write_text("".join(f"<!-- generated:{name} -->\n<!-- /generated -->\n"
                                   for name in headline.SECTIONS), encoding="utf-8")
            args = ["headline", "--round", round_id, "--doc", str(doc)]
            with patch.object(cli, "REPO", root), patch.object(cli, "prereg", return_value=registration), \
                    patch.object(cli, "truths", return_value=TRUTH), \
                    patch.object(cli.record, "load_round", return_value=by_lane):
                self.assertEqual(cli.main(args), 0)
                self.assertEqual(cli.main([*args, "--check"]), 0)
            score = cli.load_json(results / "headline.json")
            self.assertEqual(score["arms"]["index"]["runs"], 5)


class RenderTests(unittest.TestCase):
    def setUp(self):
        recs, verdicts = fixture()
        p = prereg(predictions=[pred("H1", {"metric": "file_coverage", "arm": "index", "op": ">=",
                                            "value": 0.5})])
        self.h = headline.build(p, TRUTH, recs, verdicts)

    def test_sections_and_determinism(self):
        s = headline.render_sections(self.h)
        self.assertEqual(sorted(s), sorted(headline.SECTIONS))
        self.assertEqual(s, headline.render_sections(copy.deepcopy(self.h)))

    def test_no_byte_proxy_and_no_grid_arm_in_tables(self):
        for body in headline.render_sections(self.h).values():
            self.assertNotRegex(body.lower(), r"bytes|proxy|ceil")
            for arm in ("rg", "serena", "astgrep", "codeindex", "repomap", "vector"):
                self.assertNotRegex(body, rf"\b{arm}\b")

    def test_check_passes_then_fails_on_hand_edit(self):
        doc = "".join(f"<!-- generated:{n} -->\n<!-- /generated -->\n" for n in headline.SECTIONS)
        doc = markers.replace(doc, headline.render_sections(self.h))
        self.assertEqual(headline.check(doc, self.h), [])
        edited = doc.replace("HOLD", "MISS", 1)
        self.assertTrue(headline.check(edited, self.h))


if __name__ == "__main__":
    unittest.main()
