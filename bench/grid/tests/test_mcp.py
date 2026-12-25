import json
import sys
import tempfile
import unittest
from pathlib import Path

from grid import mcp

FAKE = str(Path(__file__).with_name("fake_mcp_server.py"))


def client(tmp, *modes, timeout=5.0):
    return mcp.Client([sys.executable, FAKE, *modes], env=None, cwd=tmp,
                      stderr_path=Path(tmp) / "server.stderr", timeout=timeout)


class McpClientTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()

    def tearDown(self):
        self.tmp.cleanup()

    def test_initialize_then_initialized_then_list_and_call(self):
        c = client(self.tmp.name)
        try:
            info = c.initialize()
            self.assertEqual(info["serverInfo"]["name"], "fake")
            tools = c.list_tools()
            self.assertEqual([t["name"] for t in tools], ["echo"])
            res = c.call("echo", {"text": "abc"})
        finally:
            c.close()
        self.assertEqual(res.texts, ["abc", "é"])
        self.assertEqual(res.payload_bytes, 3 + 2)
        self.assertFalse(res.is_error)
        self.assertGreaterEqual(res.ms, 0.0)
        sent = [json.loads(e["line"]) for e in c.transcript if e["dir"] == "send"]
        self.assertEqual([m.get("method") for m in sent],
                         ["initialize", "notifications/initialized", "tools/list", "tools/call"])
        self.assertNotIn("id", sent[1])
        ids = [m["id"] for m in sent if "id" in m]
        self.assertEqual(ids, sorted(ids))
        self.assertEqual(len(set(ids)), len(ids))

    def test_transcript_keeps_every_received_line_including_noise(self):
        c = client(self.tmp.name, "noise")
        try:
            c.initialize()
            res = c.call("echo", {"text": "x"})
        finally:
            c.close()
        recv = [e["line"] for e in c.transcript if e["dir"] == "recv"]
        self.assertIn("not json at all", recv)
        self.assertTrue(any("notifications/message" in line for line in recv))
        self.assertEqual(res.texts[0], "x")

    def test_json_rpc_error_is_a_recorded_outcome(self):
        c = client(self.tmp.name)
        try:
            c.initialize()
            with self.assertRaises(mcp.McpError) as ctx:
                c.call("nope", {})
        finally:
            c.close()
        self.assertEqual(ctx.exception.code, -32602)

    def test_tool_error_flag_is_kept(self):
        c = client(self.tmp.name)
        try:
            c.initialize()
            res = c.call("fail", {})
        finally:
            c.close()
        self.assertTrue(res.is_error)
        self.assertEqual(res.texts, ["tool failed"])

    def test_timeout_raises_and_never_retries(self):
        c = client(self.tmp.name, "slow", timeout=0.5)
        try:
            c.initialize()
            with self.assertRaises(mcp.McpTimeout):
                c.call("echo", {"text": "late"})
        finally:
            c.close()
        calls = [e for e in c.transcript if e["dir"] == "send" and '"tools/call"' in e["line"]]
        self.assertEqual(len(calls), 1)

    def test_server_request_is_answered_with_method_not_found(self):
        c = client(self.tmp.name, "askroots")
        try:
            c.initialize()
            res = c.call("echo", {"text": "ok"})
        finally:
            c.close()
        self.assertEqual(res.texts[0], "ok")
        err = (Path(self.tmp.name) / "server.stderr").read_text()
        self.assertIn("-32601", err)

    def test_server_exit_is_an_error_not_a_hang(self):
        c = client(self.tmp.name, "die", timeout=5.0)
        try:
            c.initialize()
            with self.assertRaises(mcp.McpClosed):
                c.call("echo", {"text": "x"})
        finally:
            c.close()

    def test_stderr_drained_to_file(self):
        c = client(self.tmp.name)
        try:
            c.initialize()
        finally:
            c.close()
        self.assertIn("fake server starting", (Path(self.tmp.name) / "server.stderr").read_text())

    def test_transcript_written_as_jsonl(self):
        c = client(self.tmp.name)
        try:
            c.initialize()
            c.call("echo", {"text": "t"})
        finally:
            c.close()
        out = Path(self.tmp.name) / "t.jsonl"
        c.write_transcript(out)
        rows = [json.loads(line) for line in out.read_text().splitlines()]
        self.assertEqual(len(rows), len(c.transcript))
        self.assertEqual({"dir", "t", "line"}, set(rows[0]))


if __name__ == "__main__":
    unittest.main()
