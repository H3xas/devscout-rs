import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, call

from grid import arms, capture, mcp, parse

HERE = Path(__file__).parent
RG = shutil.which("rg") or "/opt/homebrew/bin/rg"


def git(repo, *args):
    env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.invalid",
               GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.invalid",
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True,
                          text=True, env=env).stdout.strip()


class ExpandTests(unittest.TestCase):
    def test_placeholders_expand_and_fold_back(self):
        subst = {"rg": "/opt/x/rg", "C": "bench/corpora/csharp", "root": "/tmp/b/arms/rg/bench/corpora/csharp"}
        spec = ["{rg}", "-n", "urn:message:", "{C}", "{unknown}"]
        argv = arms.expand(spec, subst)
        self.assertEqual(argv, ["/opt/x/rg", "-n", "urn:message:", "bench/corpora/csharp", "{unknown}"])
        self.assertEqual(arms.unexpand(argv, subst)[0], "{rg}")
        self.assertEqual(arms.unexpand({"path": "/tmp/b/arms/rg/bench/corpora/csharp/src"}, subst),
                         {"path": "{root}/src"})

    def test_isolated_env_points_every_proxy_at_a_closed_port(self):
        with tempfile.TemporaryDirectory() as tmp:
            env = arms.base_env(tmp, {"SCOUT_REGISTRY": "x"}, ["/opt/tools"])
        for k in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "https_proxy"):
            self.assertEqual(env[k], arms.DEAD_PROXY)
        self.assertTrue(env["HOME"].startswith(tmp))
        self.assertTrue(env["TMPDIR"].startswith(tmp))
        self.assertTrue(env["PATH"].startswith("/opt/tools"))
        self.assertEqual(env["SCOUT_REGISTRY"], "x")


@unittest.skipUnless(os.path.exists(RG), "ripgrep not installed")
class CliArmTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        c = Path(self.tmp.name) / arms.C / "src"
        c.mkdir(parents=True)
        (c / "Seed.cs").write_text("namespace N;\npublic class Seed { }\n")
        (c / "A.cs").write_text("public class A { Seed s; }\n")
        (c / "B.cs").write_text("internal sealed class B { A a; }\n")
        (c / "Z.cs").write_text("class Z { }\n")
        self.cli = arms.CliArm(self.tmp.name, dict(os.environ), {"rg": RG, "C": arms.C})

    def tearDown(self):
        self.tmp.cleanup()

    def test_registered_argv_runs_verbatim_and_is_logged_with_placeholders(self):
        res = self.cli.execute([{"kind": "argv", "argv": ["{rg}", "-l", "-w", "-g", "*.cs", "Seed", "{C}"]}])
        self.assertEqual(res["log"][0]["argv"], ["{rg}", "-l", "-w", "-g", "*.cs", "Seed", "{C}"])
        self.assertEqual(res["calls"], 1)
        self.assertEqual(res["payload_bytes"], len(res["stdout"]))
        self.assertIn(b"src/A.cs", res["stdout"])

    def test_rg_impact_chain_is_four_calls_with_separators(self):
        res = self.cli.execute([{"kind": "rg-impact-chain", "seed": "src/Seed.cs"}])
        self.assertEqual(res["calls"], 4)
        self.assertEqual(res["stdout"].count(arms.SEP), 3)
        first, second = res["log"][0]["argv"], res["log"][1]["argv"]
        self.assertEqual(first[:3], ["{rg}", "-n", "-e"])
        self.assertEqual(first[-1], f"{arms.C}/src/Seed.cs")
        self.assertEqual(second, ["{rg}", "-l", "-w", "-g", "*.cs", "-e", "Seed", arms.C])
        fs, rows, reach = parse.rg("impact", res["stdout"].decode())
        self.assertIn("src/B.cs", fs)
        self.assertFalse(reach)


class SerenaChainTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.client = mcp.Client([sys.executable, str(HERE / "fake_serena.py")], env=None, cwd=self.tmp.name,
                                 stderr_path=Path(self.tmp.name) / "err", timeout=10)
        self.client.initialize()
        self.arm = arms.McpArm(self.client, {"root": "/abs/root"})

    def tearDown(self):
        self.client.close()
        self.tmp.cleanup()

    def test_impact_chain_call_sequence_and_answer(self):
        res = self.arm.execute([{"kind": "serena-impact-chain", "seed": "src/Seed.cs"}])
        seq = [(c["tool"], c["arguments"].get("name_path") or c["arguments"].get("relative_path")) for c in res["log"]]
        self.assertEqual(seq, [
            ("get_symbols_overview", "src/Seed.cs"), ("find_referencing_symbols", "N/Seed"),
            ("get_symbols_overview", "src/A.cs"), ("find_referencing_symbols", "N/A"),
            ("find_referencing_symbols", "N/IA"), ("get_symbols_overview", "src/B.cs"),
            ("find_referencing_symbols", "N/B")])
        self.assertFalse(any(c.get("is_error") for c in res["log"]))
        fs, rows, reach = parse.serena("impact", res["answer"])
        self.assertEqual(fs, {"src/A.cs", "src/B.cs", "src/Seed.cs", "src/C.cs"})
        self.assertEqual(res["calls"], 7)

    def test_refs_chain_uses_only_type_declarations_of_the_exact_name(self):
        res = self.arm.execute([{"kind": "serena-refs-chain", "symbol": "Seed"}])
        self.assertEqual([c["tool"] for c in res["log"]], ["find_symbol", "find_referencing_symbols"])
        self.assertEqual(res["log"][1]["arguments"], {"name_path": "N/Seed", "relative_path": "src/Seed.cs"})
        self.assertFalse(res["log"][1]["is_error"])

    def test_payload_counts_every_call_text(self):
        res = self.arm.execute([{"kind": "serena-refs-chain", "symbol": "Seed"}])
        self.assertEqual(res["payload_bytes"], sum(len(t.encode()) for c in [res] for t in
                                                   res["stdout"].decode().split("----\n")))

    def test_mcp_arguments_expand_root_and_log_placeholder(self):
        res = self.arm.execute([{"kind": "mcp", "tool": "find_file", "arguments": {"relative_path": "{root}"}}])
        self.assertEqual(res["log"][0]["arguments"], {"relative_path": "{root}"})


class CloneAndGateTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.src = Path(self.tmp.name) / "hist"
        self.src.mkdir()
        git(self.src, "init", "-q")
        (self.src / "a.cs").write_text("class A {}\n")
        git(self.src, "add", ".")
        git(self.src, "commit", "-q", "-m", "one")
        self.first = git(self.src, "rev-parse", "HEAD")
        (self.src / "a.cs").write_text("class A { int x; }\n")
        git(self.src, "commit", "-qam", "two")

    def tearDown(self):
        self.tmp.cleanup()

    def test_clone_is_single_commit_detached_with_no_remote(self):
        d = capture.prepare_clone(self.src, self.first, Path(self.tmp.name) / "c")
        self.assertEqual(git(d, "remote"), "")
        self.assertEqual(git(d, "rev-parse", "HEAD"), self.first)
        self.assertEqual(git(d, "rev-list", "--count", "HEAD"), "1")
        self.assertEqual((d / "a.cs").read_text(), "class A {}\n")

    def test_run_refuses_uncommitted_or_modified_registration(self):
        repo = Path(self.tmp.name) / "repo"
        repo.mkdir()
        git(repo, "init", "-q")
        reg = repo / "reg.json"
        reg.write_text(json.dumps({"round": "r"}))
        with self.assertRaises(capture.CaptureError):
            capture.require_registration(repo, "reg.json")
        git(repo, "add", ".")
        git(repo, "commit", "-q", "-m", "reg")
        self.assertIn("epoch", capture.require_registration(repo, "reg.json"))
        reg.write_text(json.dumps({"round": "r", "edited": True}))
        with self.assertRaises(capture.CaptureError):
            capture.require_registration(repo, "reg.json")


class ReadyCallsTests(unittest.TestCase):
    def setUp(self):
        self.bench = capture.Bench.__new__(capture.Bench)
        self.bench.reg = {"arms": {"vector": {"ready": [
            {"kind": "mcp", "tool": "index_codebase", "arguments": {"path": "{root}"}},
            {"kind": "poll", "tool": "get_indexing_status", "arguments": {"path": "{root}"},
             "done": "fully indexed", "failed": "indexing failed"},
        ]}}}
        self.client = Mock()
        self.ctx = arms.McpArm(self.client, {"root": "/fixture/corpus"})

    def test_existing_vector_index_still_requires_status_check(self):
        self.client.call.side_effect = [
            SimpleNamespace(is_error=True, ms=1, texts=[
                "Codebase '/fixture/corpus' is already indexed. Use force=true to re-index."]),
            SimpleNamespace(is_error=False, ms=1, texts=["The codebase is fully indexed."]),
        ]
        self.bench.ready_calls("vector", self.ctx)
        self.assertEqual(self.client.call.call_args_list, [
            call("index_codebase", {"path": "/fixture/corpus"}),
            call("get_indexing_status", {"path": "/fixture/corpus"}),
        ])

    def test_vector_rejects_error_for_another_index(self):
        self.client.call.return_value = SimpleNamespace(is_error=True, ms=1, texts=[
            "Codebase '/fixture/other' is already indexed. Use force=true to re-index."])
        with self.assertRaisesRegex(capture.CaptureError, "index_codebase failed"):
            self.bench.ready_calls("vector", self.ctx)
        self.client.call.assert_called_once_with("index_codebase", {"path": "/fixture/corpus"})

    def test_vector_setup_ignores_completion_from_an_earlier_process(self):
        complete = b"[BACKGROUND-INDEX] Indexing completed successfully! Files: 8, Chunks: 16\n"
        with tempfile.TemporaryDirectory() as tmp:
            stderr = Path(tmp) / "vector.stderr"
            stderr.write_bytes(complete + b"[BACKGROUND-INDEX] Progress: Processing files (1/8)...\n")
            with self.assertRaisesRegex(capture.CaptureError, "background indexing timed out"):
                capture.wait_for_vector_index(stderr, len(complete), {"timeout_s": 0})

    def test_vector_setup_accepts_background_completion_from_current_process(self):
        with tempfile.TemporaryDirectory() as tmp:
            stderr = Path(tmp) / "vector.stderr"
            old_output = b"old output\n"
            stderr.write_bytes(old_output + b"[BACKGROUND-INDEX] Indexing completed successfully! Files: 8, Chunks: 16\n")
            capture.wait_for_vector_index(stderr, len(old_output), {"timeout_s": 0})


class OverviewTests(unittest.TestCase):
    def test_types_under_namespaces_only_type_kinds(self):
        text = json.dumps({"Namespace": [{"N": {"Class": ["A"], "Enum": ["E"], "Method": ["m"]}}],
                           "Class": ["Top"]})
        self.assertEqual(arms.overview_types(text), ["N/A", "N/E", "Top"])

    def test_non_json_overview_yields_nothing(self):
        self.assertEqual(arms.overview_types("Error executing tool"), [])


if __name__ == "__main__":
    unittest.main()


class FakeCtx:
    def __init__(self, text):
        self.text = text

    def execute(self, calls):
        return {"stdout": self.text, "stderr": b"", "ms": 1.0, "calls": 1, "log": [], "payload_bytes": len(self.text),
                "answer": None}


class StreamStorageTests(unittest.TestCase):
    def test_two_arms_of_one_task_keep_separate_streams(self):
        with tempfile.TemporaryDirectory() as tmp:
            b = capture.Bench.__new__(capture.Bench)
            b.out = Path(tmp)
            b.measure(FakeCtx(b"first arm\n"), {"task": "E1", "arm": "devscout", "calls": []})
            b.measure(FakeCtx(b"second arm\n"), {"task": "E1", "arm": "rg", "calls": []})
            self.assertEqual(capture.stream_path(b.out, "E1", "devscout", "stdout").read_bytes(), b"first arm\n")
            self.assertEqual(capture.stream_path(b.out, "E1", "rg", "stdout").read_bytes(), b"second arm\n")
            self.assertEqual(capture.stream_path(b.out, "R1n", "devscout", "calls.json").name, "R1n.devscout.calls.json")
