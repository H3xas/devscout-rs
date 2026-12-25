import json
import unittest

from lanes import usage


def ev(**kw):
    return json.dumps(kw)


def assistant(mid, blocks, inp=10, cr=100, cc=5, out=7):
    return ev(type="assistant", message={
        "id": mid, "role": "assistant", "content": blocks,
        "usage": {"input_tokens": inp, "cache_read_input_tokens": cr,
                  "cache_creation_input_tokens": cc, "output_tokens": out}})


INIT = ev(type="system", subtype="init", model="model-x", tools=["Read", "Bash"],
          mcp_servers=[], claude_code_version="2.1.283", permissionMode="dontAsk",
          cwd="/lane", session_id="s")


class UsageTests(unittest.TestCase):
    def test_init_is_extracted(self):
        r = usage.parse([INIT])
        self.assertEqual(r["init"], {"model": "model-x", "tools": ["Read", "Bash"], "mcp_servers": [],
                                     "cli_version": "2.1.283", "permission_mode": "dontAsk"})

    def test_split_response_counts_once_with_first_usage(self):
        lines = [INIT,
                 assistant("m1", [{"type": "text", "text": "hi"}], inp=3, cr=50, cc=2, out=4),
                 assistant("m1", [{"type": "tool_use", "id": "t1", "name": "Read", "input": {}}],
                           inp=999, cr=999, cc=999, out=999),
                 assistant("m2", [{"type": "tool_use", "id": "t2", "name": "Bash", "input": {}}],
                           inp=1, cr=60, cc=0, out=9)]
        r = usage.parse(lines)
        self.assertEqual(len(r["turns"]), 2)
        self.assertEqual(r["turns"][0], {"id": "m1", "input": 3, "cache_read": 50, "cache_creation": 2,
                                         "context": 55, "output": 4})
        self.assertEqual(r["context_total"], 55 + 61)
        self.assertEqual(r["output_total"], 13)

    def test_tool_uses_counted_by_block_id(self):
        block = {"type": "tool_use", "id": "t1", "name": "Read", "input": {}}
        lines = [assistant("m1", [block]), assistant("m1", [block]),
                 assistant("m2", [{"type": "tool_use", "id": "t2", "name": "Read", "input": {}},
                                  {"type": "tool_use", "id": "t3", "name": "Grep", "input": {}}])]
        self.assertEqual(usage.parse(lines)["tool_uses"], {"Read": 2, "Grep": 1})

    def test_result_and_final_text(self):
        lines = [INIT, assistant("m1", [{"type": "text", "text": "done"}]),
                 ev(type="result", subtype="success", result="final answer", num_turns=1,
                    stop_reason="end_turn")]
        r = usage.parse(lines)
        self.assertEqual(r["result"]["subtype"], "success")
        self.assertEqual(r["final_text"], "final answer")
        self.assertFalse(r["truncated"])

    def test_final_text_falls_back_to_last_assistant_text(self):
        r = usage.parse([assistant("m1", [{"type": "text", "text": "a"}]),
                         assistant("m2", [{"type": "text", "text": "b"}])])
        self.assertEqual(r["final_text"], "b")
        self.assertIsNone(r["result"])

    def test_truncated_last_line_and_noise(self):
        lines = ["warning: something", INIT, assistant("m1", []), '{"type": "assistant", "mess']
        r = usage.parse(lines)
        self.assertTrue(r["truncated"])
        self.assertEqual(r["noise_lines"], 1)
        self.assertEqual(len(r["turns"]), 1)

    def test_blank_lines_ignored(self):
        r = usage.parse(["", INIT, "   "])
        self.assertEqual(r["noise_lines"], 0)
        self.assertFalse(r["truncated"])

    def test_missing_usage_fields_count_zero(self):
        line = ev(type="assistant", message={"id": "m1", "content": [], "usage": {"input_tokens": 4}})
        self.assertEqual(usage.parse([line])["turns"][0]["context"], 4)

    def test_incremental_parser_matches_batch(self):
        lines = [INIT, assistant("m1", []), assistant("m1", []), assistant("m2", [])]
        inc = usage.Parser()
        for l in lines:
            inc.feed(l)
        self.assertEqual(inc.summary(), usage.parse(lines))
        self.assertEqual(inc.turn_count, 2)

    def test_bytes_lines_accepted(self):
        self.assertEqual(len(usage.parse([assistant("m1", []).encode()])["turns"]), 1)


class PlanLimitTests(unittest.TestCase):
    def limited(self, text, **over):
        event = dict({"type": "result", "subtype": "success", "is_error": True, "terminal_reason": "api_error",
                      "result": text}, **over)
        return usage.parse([json.dumps(event)])["spend_limit"]

    def test_subscription_limits_pause_like_an_account_limit(self):
        for text in ("You've hit your session limit · resets 3pm", "You've hit your limit", "You've hit your usage limit",
                     "You’ve hit your weekly limit · resets Monday", "You've hit your monthly spend limit",
                     "You've reached your weekly usage limit", "You're out of extra usage", "You're out of usage credits."):
            with self.subTest(text=text):
                self.assertTrue(self.limited(text))
                self.assertFalse(self.limited(text, is_error=False))
                self.assertFalse(self.limited(text, terminal_reason="completed"))
        for text in ("API Error: 529 Overloaded", "Server is temporarily limiting requests (not your usage limit)",
                     "Request timed out"):
            with self.subTest(text=text):
                self.assertFalse(self.limited(text))

    def test_rejected_limit_event_names_the_cause_of_an_error_result(self):
        def parse(status, **over):
            return usage.parse([json.dumps({"type": "rate_limit_event", "rate_limit_info": {"status": status}}),
                                json.dumps(dict({"type": "result", "is_error": True, "result": "refused"}, **over))])
        self.assertTrue(parse("rejected")["spend_limit"])
        self.assertFalse(parse("allowed")["spend_limit"])
        self.assertFalse(parse("rejected", is_error=False)["spend_limit"])


if __name__ == "__main__":
    unittest.main()
