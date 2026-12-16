import functools
import unittest
from pathlib import Path

from lanes import driver, judge, seal
from lanes.tests.round_repo import CLI, ROUND, RoundRepo

PROMPT = "Grade each candidate as correct, partial or wrong.\n"


def lanes_for(g):
    return [f"{g}-{arm}-{r}" for arm in ("index", "none") for r in range(1, 6)]


def fixture():
    tickets = {g: {"text": f"Symptom of {g}.", "fix_diff": f"--- a/src/{g}.cs\n+++ b/src/{g}.cs\n@@ -1 +1 @@\n-a\n+b\n"}
               for g in ("G1", "G2")}
    diffs = {lane: f"--- a/src/X.cs\n+++ b/src/X.cs\n@@ -1 +1 @@\n-a\n+{lane[-1]}\n"
             for g in ("G1", "G2") for lane in lanes_for(g)}
    diffs["G1-index-3"] = ""
    return tickets, diffs


class PacketTests(unittest.TestCase):
    def setUp(self):
        tickets, diffs = fixture()
        self.packets, self.keys = judge.build_packets(tickets, diffs, PROMPT, "seed-1")

    def test_labels_are_opaque_and_complete(self):
        self.assertEqual(sorted(self.keys["G1"]), [f"L{i:02d}" for i in range(1, 11)])
        self.assertEqual(sorted(self.keys["G1"].values()), sorted(lanes_for("G1")))

    def test_packet_names_no_arm_and_no_lane(self):
        for g, text in self.packets.items():
            self.assertNotRegex(text, r"\b(index|none)\b")
            self.assertNotRegex(text, r"G\d-")
            self.assertNotIn("seed-1", text)

    def test_key_is_not_in_the_packet(self):
        text = self.packets["G1"]
        for label in self.keys["G1"]:
            self.assertEqual(text.count(f"## Candidate {label}\n"), 1)
        self.assertNotIn("key", text.lower())

    def test_empty_diff_is_marked(self):
        label = [l for l, lane in self.keys["G1"].items() if lane == "G1-index-3"][0]
        self.assertRegex(self.packets["G1"], rf"## Candidate {label}\n\n\(empty diff\)")

    def test_shuffle_is_deterministic_and_per_ticket(self):
        tickets, diffs = fixture()
        again, keys2 = judge.build_packets(tickets, diffs, PROMPT, "seed-1")
        self.assertEqual(keys2, self.keys)
        self.assertEqual(again, self.packets)
        order = lambda k, g: [k[g][l].split("-", 1)[1] for l in sorted(k[g])]
        self.assertNotEqual(order(self.keys, "G1"), order(self.keys, "G2"))
        _, other = judge.build_packets(tickets, diffs, PROMPT, "seed-2")
        self.assertNotEqual(order(other, "G1"), order(self.keys, "G1"))

    def test_fence_outgrows_backticks_in_a_diff(self):
        tickets, diffs = fixture()
        diffs["G1-none-1"] = "+ ```` code\n"
        packets, _ = judge.build_packets(tickets, diffs, PROMPT, "seed-1")
        self.assertIn("`````diff\n+ ```` code\n`````", packets["G1"])

    def test_void_lanes_are_not_judged(self):
        tickets, diffs = fixture()
        diffs["G1-void"] = "whatever"
        _, keys = judge.build_packets(tickets, diffs, PROMPT, "seed-1")
        self.assertNotIn("G1-void", keys["G1"].values())


class ValidateTests(unittest.TestCase):
    LABELS = ["L01", "L02", "L03"]

    def test_valid_output(self):
        out = "Preamble.\nL02: partial — misses the second site\n- L01: correct - same fix\nL03: wrong — unrelated\n"
        verdicts, problems = judge.validate(out, self.LABELS)
        self.assertEqual(problems, [])
        self.assertEqual(verdicts["L01"], {"verdict": "correct", "reason": "same fix"})
        self.assertEqual(verdicts["L02"]["verdict"], "partial")

    def test_problems(self):
        cases = {
            "missing": "L01: correct — a\nL02: wrong — b\n",
            "duplicate": "L01: correct — a\nL01: wrong — a\nL02: wrong — b\nL03: wrong — c\n",
            "unknown": "L01: correct — a\nL02: wrong — b\nL03: wrong — c\nL09: wrong — d\n",
            "verdict": "L01: correct — a\nL02: good — b\nL03: wrong — c\n",
            "reason": "L01: correct — \nL02: wrong — b\nL03: wrong — c\n",
        }
        for name, out in cases.items():
            with self.subTest(name=name):
                _, problems = judge.validate(out, self.LABELS)
                self.assertTrue(problems)


class UnblindTests(unittest.TestCase):
    def test_unblind_maps_labels_to_lanes(self):
        keys = {"G1": {"L01": "G1-none-2", "L02": "G1-index-1"}}
        verdicts = {"G1": {"L01": {"verdict": "wrong", "reason": "r1"},
                           "L02": {"verdict": "correct", "reason": "r2"}}}
        out = judge.unblind(keys, verdicts, {"G1": 2})
        self.assertEqual(out["G1-index-1"], {"verdict": "correct", "reason": "r2", "label": "L02", "attempt": 2})
        self.assertEqual(out["G1-none-2"]["verdict"], "wrong")

    def test_unblind_refuses_a_missing_verdict(self):
        with self.assertRaises(judge.JudgeError):
            judge.unblind({"G1": {"L01": "G1-none-2"}}, {"G1": {}}, {"G1": 1})

    def test_arm_hints_count_tool_names_in_diffs(self):
        self.assertEqual(judge.arm_hints("+// found with devscout refs\n+x\n"), 1)
        self.assertEqual(judge.arm_hints("+plain\n"), 0)


class JudgeRequestTests(unittest.TestCase):
    VALID = "L01: correct — a\nL02: wrong — b\n"

    def test_judge_request_packet_ends_with_the_reply_block_and_keeps_its_bytes(self):
        tickets, diffs = fixture()
        old, keys = judge.build_packets(tickets, diffs, PROMPT, "seed-1")
        new, same = judge.build_packets(tickets, diffs, PROMPT, "seed-1", reply="## Reply\n\nOne line each.\n")
        self.assertEqual(keys, same)
        for ticket, text in old.items():
            self.assertEqual(new[ticket], text + "\n## Reply\n\nOne line each.\n")

    def test_judge_request_output_with_tool_call_markup_is_invalid(self):
        for markup in ('<invoke name="Bash">', "</invoke>", '<parameter name="command">ls</parameter>',
                       "<function_calls>", "<tool_call>", "<tool_use>", '<' + 'antml:invoke name="Read">'):
            for text in (markup + "\n" + self.VALID, self.VALID + markup, self.VALID.replace("— a", f"— {markup}")):
                with self.subTest(text=text):
                    self.assertTrue(judge.validate(text, ["L01", "L02"])[1])
                    self.assertTrue(judge.has_markup(text))
        for text in ("drops the List<Parameter> overload", "Foo<Invoke> stays", "uses IPipe<T>.Send", "a <param name='x'> doc"):
            with self.subTest(text=text):
                self.assertEqual(judge.validate(self.VALID.replace("— a", f"— {text}"), ["L01", "L02"])[1], [])

    def test_judge_request_launch_needs_both_texts_and_a_lane_neither(self):
        r = RoundRepo(runs=1)
        self.addCleanup(r.close)
        started = []

        def runner(argv, env, cwd, prompt, *rest):
            started.append((argv, prompt))
            return {"returncode": 0, "stop": None}

        b = driver.Batch(repo=r.repo, round_id=ROUND, bench_root=r.bench_root, history=r.history, truth={},
                         prereg=r.registration(), runner=runner, claude=str(r.bin / "claude"),
                         devscout=r.bin / "devscout", base_env=r.environment())
        reply = "\n## Reply\n\nReply with one line per label.\n"
        work, out = r.base / "work", r.base / "attempt"
        work.mkdir()
        out.mkdir()
        prepare = functools.partial(driver._prepare_session, b, "void", r.base / "session", work, model="model-under-test",
                                    effort="xhigh")
        launch = functools.partial(driver._session, b, cwd=work, attempt_dir=out, caps=b.prereg["caps"])
        good = b.judge_texts.system
        cases = (
            (good, "packet" + reply, True, True), (None, "packet" + reply, True, False), (good, "packet", True, False),
            ("other", "packet" + reply, True, False), (None, "packet", True, False), (None, "lane prompt", False, True),
            (good, "lane prompt", False, False), (None, "lane prompt" + reply, False, False),
        )
        for system, prompt, as_judge, accepted in cases:
            with self.subTest(system=system, prompt=prompt, judge=as_judge):
                started.clear()
                argv, env = prepare(system=system)
                if accepted:
                    launch(argv, env, prompt=prompt, judge=as_judge)
                    self.assertEqual(len(started), 1)
                    self.assertEqual("--system-prompt" in started[0][0], as_judge)
                else:
                    with self.assertRaisesRegex(driver.DriverError, "before launch"):
                        launch(argv, env, prompt=prompt, judge=as_judge)
                    self.assertEqual(started, [])

    def test_judge_request_of_an_earlier_round_is_unchanged(self):
        repo = Path(seal.__file__).resolve().parents[2]
        for round_id in ("2026-12-16-0.8.0", "2026-12-17-0.8.0"):
            registered = seal.read_json(repo / seal.round_path(round_id) / "preregistration.json")
            self.assertIsNone(judge.load_texts(repo / seal.round_path(round_id), registered["judge"]))
            argv = driver.session_argv(registered, "void", "/s/settings.json", claude="/x/" + CLI)
            self.assertNotIn("--system-prompt", argv)


if __name__ == "__main__":
    unittest.main()
