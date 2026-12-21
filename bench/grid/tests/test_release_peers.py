import copy
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import peer_release
from grid import __main__ as grid
from grid import arms, capture, gridfile, mcp, parse, peer_calls, tasks

BENCH = Path(__file__).resolve().parents[2]


def registration():
    old = peer_release.read(BENCH / "results/2026-09-28-0.8.0/registration.json")
    reg = copy.deepcopy(old)
    reg.pop("carried_grades", None)
    reg.update(schema=gridfile.RELEASE_REGISTRATION, round="fixture",
               skeleton="fixture.md", skeleton_sha256="e" * 64, oracle_sha256="c" * 64,
               tree={"ref": peer_release.RELEASE_REF, "commit": "a" * 40,
                     "inputs": {name: "b" * 40 for name in peer_release.BUILD_INPUTS},
                     "binary_sha256": "c" * 64, "build_receipt_sha256": "d" * 64})
    reg["arms"]["devscout"]["version"] = peer_release.RELEASE_VERSION
    reg["arms"].update(copy.deepcopy(peer_calls.ARM_METADATA))
    reg["arm_order"] += list(peer_calls.CALLS)
    reg["cells"] += [{"task": task, "arm": arm, "state": "run", "calls": copy.deepcopy(calls)}
                     for arm, cells in peer_calls.CALLS.items() for task, calls in cells.items()]
    reg["predictions"]["cells"] = {}
    for c in reg["cells"]:
        kind = tasks.TASKS[c["task"]]["kind"]
        state = "wrong" if c["state"] == "run" else c["state"]
        reg["predictions"]["cells"][f"{c['task']}.{c['arm']}"] = {
            "text": state, "oracle": state if kind in gridfile.ORACLE_KINDS else None}
    return old, reg


class RegistrationTests(unittest.TestCase):
    def test_only_the_registered_nine_by_eight_and_unchanged_control_are_accepted(self):
        old, reg = registration()
        gridfile.validate_registration(reg, old)
        for edit in (
            lambda r: r["cells"].append(r["cells"][0]),
            lambda r: r["cells"].pop(),
            lambda r: r["predictions"]["cells"].pop("I2.ripwire"),
            lambda r: r["arms"]["crg"].update(wheel_sha256="a" * 64),
            lambda r: r["extra_cells"][0]["calls"].clear(),
            lambda r: next(c for c in r["cells"] if c["state"] == "not_attempted").pop("reason"),
            lambda r: next(c for c in r["cells"] if c["arm"] == "ripwire")["calls"][0]["argv"].append("--json"),
        ):
            with self.subTest(edit=edit):
                changed = copy.deepcopy(reg)
                edit(changed)
                with self.assertRaises(gridfile.GridError):
                    gridfile.validate_registration(changed, old)

    def test_release_plan_renders_all_cells_from_inert_registration(self):
        old, reg = registration()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            for name, body in (("2026-09-28-0.8.0", old), ("fixture", reg)):
                directory = root / "bench" / "results" / name
                directory.mkdir(parents=True)
                (directory / "registration.json").write_text(json.dumps(body))
            with patch.object(grid, "REPO", root), patch("builtins.print") as output:
                self.assertEqual(grid.main(["plan", "--round", "fixture"]), 0)
            rows = output.call_args.args[0].splitlines()
            self.assertEqual(len(rows), 74)
            self.assertTrue(any("file(all," in row and "I2.ripwire" in row for row in rows))

    def test_corrected_ripwire_selectors_remain_single_tokens(self):
        root = "/tmp/corpus with spaces"
        subst = {"root": root, "ripwire": "/tmp/path with spaces/ripwire"}
        l2 = arms.expand(peer_calls.CALLS["ripwire"]["L2"][0]["argv"], subst)
        i1 = arms.expand(peer_calls.CALLS["ripwire"]["I1"][0]["argv"], subst)
        self.assertEqual(l2[1:], [root, r"--regex=override TimeSpan\? Delay", "--grep-in=any"])
        self.assertEqual(i1[1:], [
            root, '--graph-query=callers(file(all,"^src/MassTransit/JobService/JobService/IJobService[.]cs$"),2)'])
        self.assertEqual([x["arguments"]["pattern"] for x in peer_calls.CALLS["crg"]["R1"]],
                         ["callers_of", "inheritors_of"])


class ReleaseBuildTests(unittest.TestCase):
    def test_build_and_registration_binding_refuse_tampering(self):
        import gitutil

        with tempfile.TemporaryDirectory() as temp:
            repo = Path(temp).resolve()

            def git(*args):
                return subprocess.run(["git", "-C", repo, *args], check=True,
                                      text=True, capture_output=True).stdout.strip()

            git("init", "-q")
            git("config", "user.email", "fixture@example.org")
            git("config", "user.name", "Benchmark Fixture")
            (repo / "src").mkdir()
            (repo / "src" / "main.rs").write_text("fn main() {}\n")
            for name in ("Cargo.toml", "Cargo.lock", "build.rs", "registration.json"):
                (repo / name).write_text("{}\n")
            git("add", ".")
            git("commit", "-qm", "Prepare fixture")
            commit = git("rev-parse", "HEAD")
            git("update-ref", peer_release.RELEASE_REF, commit)
            inputs = {name: git("rev-parse", f"{commit}:{name}") for name in peer_release.BUILD_INPUTS}
            executable = repo / "devscout"
            executable.write_text("#!/bin/sh\nprintf 'devscout 0.11.0\\n'\n")
            executable.chmod(0o700)
            binary_sha = peer_release.digest(executable)
            receipt = repo / "build.json"
            receipt.write_text(json.dumps({"schema": "agent-outcome-build/1", "commit": commit,
                                           "inputs": inputs, "version": "0.11.0",
                                           "sha256": binary_sha, "binary": str(executable)}))
            tree = {"ref": peer_release.RELEASE_REF, "commit": commit, "inputs": inputs,
                    "binary_sha256": binary_sha, "build_receipt_sha256": peer_release.digest(receipt)}
            self.assertEqual(peer_release.verify_build(repo, tree, receipt, executable), executable)
            registered = repo / "registration.json"
            info = peer_release.committed_registration(repo, registered)
            self.assertEqual(info["commit"], commit)
            registered.write_text('{"different": true}')
            with self.assertRaises(gitutil.NotCommitted):
                peer_release.committed_registration(repo, registered, info["sha256"])
            executable.write_text("#!/bin/sh\nexit 0\n")
            with self.assertRaisesRegex(peer_release.ReleaseError, "executable digest"):
                peer_release.verify_build(repo, tree, receipt)
            receipt.write_text("{}")
            with self.assertRaisesRegex(peer_release.ReleaseError, "receipt digest"):
                peer_release.verify_build(repo, tree, receipt)


class PeerParserTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def ripwire(self, task, xml, rc=0):
        calls = peer_calls.CALLS["ripwire"][task]
        return gridfile.parse_cell("ripwire", tasks.TASKS[task]["kind"], xml, None, root=self.root,
                                   calls=calls, log=[{"argv": calls[0]["argv"], "rc": rc}])

    def test_uses_empty_requires_exit_one_exact_selector_and_no_rows(self):
        answer = '<uses schema="ripwire.uses/v1" of="MessageUrn" found="0"/>'
        result = self.ripwire("R1", answer, 1)
        self.assertEqual(result.grades(), (set(), 0, False))
        self.assertEqual(result.observations, {"selector not found"})
        for xml, rc in ((answer, 0), (answer, 2), ("", 1), ('<uses schema="ripwire.uses/v1"/>', 1),
                        (answer.replace("MessageUrn", "Other"), 1),
                        (answer.replace("/>", '><u p="A.cs:1" role="call"/></uses>'), 1)):
            with self.assertRaises(parse.PeerAnswerError):
                self.ripwire("R1", xml, rc)

    def test_xml_reads_only_ordinary_rows_and_preserves_caps(self):
        xml = ('<ctx schema="ripwire.for/v1"><sigs><d p="A.cs" l="7">void Find()</d></sigs>'
               '<tail capped="1"><t p="Pointer.cs"/></tail><bodies><b p="Body.cs">text</b></bodies></ctx>')
        result = self.ripwire("E1", xml)
        self.assertEqual(result.grades(), ({"A.cs"}, 1, True))
        self.assertEqual(result.locations, [{"file": "A.cs", "line": 7, "reason": "void Find()"}])
        self.assertEqual(result.observations, {"truncated"})
        query = ('<query schema="ripwire.graph-query/v1" counts_floor="1" graph_ambiguous="1">'
                 '<s p="Calls.cs:17" n="Run" t="method"/></query>')
        impact = self.ripwire("I1", query)
        self.assertEqual(impact.grades(), ({"Calls.cs"}, 1, False))
        self.assertEqual(impact.observations, {"counts are a floor", "graph ambiguity"})

    def test_explicit_empty_is_graded_instead_of_marked_unavailable(self):
        calls = peer_calls.CALLS["ripwire"]["R1"]
        cell = {"task": "R1", "arm": "ripwire", "state": "run", "calls": calls}
        result = gridfile.build_cell(
            cell, tasks.TASKS["R1"],
            {"stream_sha256": "0" * 64, "payload_bytes": 64, "cold_ms": 1, "warm_ms": 1,
             "warm_samples_ms": [1] * 5, "tool_calls": 1, "captured_at": "2026-12-20T00:00:00Z"},
            '<uses schema="ripwire.uses/v1" of="MessageUrn" found="0"/>', None, {"Use.cs"},
            {"R1": {"core": ["Use.cs"], "declaring": []}}, None, root=self.root,
            log=[{"argv": calls[0]["argv"], "rc": 1}])
        self.assertEqual((result["state"], result["text"]["grade"], result["oracle"]["grade"]),
                         ("graded", "wrong", "wrong"))

    def test_bad_xml_external_entity_and_paths_are_refused(self):
        (self.root / "escape").symlink_to(self.root.parent)
        for xml in (
            '<grep><',
            '<!DOCTYPE grep SYSTEM "file:///missing"><grep schema="ripwire.grep/v1"/>',
            '<grep schema="ripwire.grep/v1"><f p="../Outside.cs"><hit l="1"/></f></grep>',
            '<grep schema="ripwire.grep/v1"><f p="escape/Outside.cs"><hit l="1"/></f></grep>',
        ):
            with self.assertRaises(parse.PeerAnswerError):
                self.ripwire("L1", xml)

    def test_crg_ambiguity_is_evidence_without_candidate_rows(self):
        calls = peer_calls.CALLS["crg"]["R1"]
        results = [(calls[0]["tool"], json.dumps(
            {"status": "ambiguous", "candidates": [{"file_path": "Candidate.cs"}]})),
            (calls[1]["tool"], json.dumps({"status": "ok", "pattern": "inheritors_of", "target": "MessageUrn",
                                          "results_omitted": 1,
                                          "results": [{"file_path": "{root}/Inherited.cs", "line_start": 8,
                                                       "qualified_name": "Inherited"}],
                                          "edges": [{"source": "Inherited", "kind": "INHERITS"}]}))]
        result = gridfile.parse_cell("crg", "references", "", results, root=self.root, calls=calls)
        self.assertEqual(result.grades(), ({"Inherited.cs"}, 1, True))
        self.assertEqual(result.observations, {"ambiguous target", "truncated"})
        for second in ("{", '{"status":"error"}', '{"status":"ok","results":{}}'):
            with self.assertRaises(parse.PeerAnswerError):
                gridfile.parse_cell("crg", "references", "", [results[0], (calls[1]["tool"], second)],
                                    root=self.root, calls=calls)

    def test_mcp_error_failures_are_detected_before_grading(self):
        b = capture.Bench.__new__(capture.Bench)
        row = b.answer_error({"task": "R1", "arm": "crg"},
                             {"log": [{"is_error": True}], "answer": []})
        self.assertEqual(row, "MCP tool reported an error")


class FixtureAdmission:
    def __init__(self):
        self.lease = None

    def acquire(self):
        if self.lease is not None:
            raise peer_release.ReleaseError("fixture host occupied")
        self.lease = SimpleNamespace(fd=os.open(os.devnull, os.O_RDONLY))
        return self.lease

    def check(self, lease):
        if lease is not self.lease or lease is None:
            raise peer_release.ReleaseError("stale fixture host lease")

    def release(self, lease):
        if lease is self.lease:
            os.close(lease.fd)
            self.lease = None


class CaptureAttemptTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.b = capture.Bench.__new__(capture.Bench)
        self.b.release = True
        self.b.out = Path(self.temp.name)
        self.b.registration_sha256 = "a" * 64
        self.b.reg = registration()[1]
        self.binding = {"registration_sha256": "a" * 64, "build_receipt_sha256": "d" * 64}

    def test_occupied_and_stale_host_are_refused_and_resume_reacquires(self):
        provider = FixtureAdmission()
        with peer_release.host_window(provider) as running:
            self.assertEqual(peer_release.host_fds(running), (running[1].fd,))
            with self.assertRaisesRegex(peer_release.ReleaseError, "occupied"):
                provider.acquire()
        with peer_release.host_window(provider) as resumed:
            with self.assertRaisesRegex(peer_release.ReleaseError, "stale"):
                peer_release.host_fds(running)
            self.assertEqual(peer_release.host_fds(resumed), (resumed[1].fd,))
        with self.assertRaisesRegex(peer_release.ReleaseError, "requires a live"):
            peer_release.host_fds(None)

    def test_capture_binding_refuses_a_rewritten_registration_on_resume(self):
        peer_release.bind_capture(self.b.out, self.binding)
        peer_release.bind_capture(self.b.out, self.binding)
        changed = dict(self.binding, registration_sha256="b" * 64)
        with self.assertRaisesRegex(peer_release.ReleaseError, "different registration"):
            peer_release.bind_capture(self.b.out, changed)
        self.assertEqual(peer_release.read(self.b.out / "authority.json"), self.binding)

    def test_interrupted_and_resumed_attempts_have_separate_paths(self):
        interrupted, _ = self.b._attempt("run", "ripwire", self.binding)
        (interrupted.out / "raw.stdout").write_text("partial")
        resumed, receipt = self.b._attempt("run", "ripwire", self.binding)
        other, _ = self.b._attempt("run", "crg", self.binding)
        self.assertEqual(len({interrupted.out, resumed.out, other.out}), 3)
        self.assertEqual(self.b.attempts("run", "ripwire"), [])
        complete = resumed.out / "complete.json"
        peer_release.write_complete(complete, dict(receipt, ended_ns=1))
        self.assertEqual(self.b.attempts("run", "ripwire"), [resumed.out])
        self.assertEqual((interrupted.out / "raw.stdout").read_text(), "partial")
        with self.assertRaises(FileExistsError):
            peer_release.write_complete(complete, {})
        complete.write_text(json.dumps(dict(receipt, build_receipt_sha256="e" * 64, ended_ns=1)))
        with self.assertRaisesRegex(capture.CaptureError, "stale"):
            self.b.attempts("run", "ripwire")

    def test_readiness_needs_both_signatures_and_fts(self):
        result = {"status": "ok", "postprocess_level": "minimal", "signatures_updated": True,
                  "fts_rebuilt": True, "errors": []}

        def reply(log, collected, tool, args):
            self.assertEqual(tool, "build_or_update_graph_tool")
            self.assertEqual(args, {"full_rebuild": True, "postprocess": "minimal", "repo_root": "{root}"})
            return mcp.CallResult(tool, args, [json.dumps(result)], False, 0)

        with patch.object(self.b, "check_host", return_value=()):
            self.b.ready_calls("crg", SimpleNamespace(call=reply))
            result["fts_rebuilt"] = False
            with self.assertRaisesRegex(capture.CaptureError, "readiness"):
                self.b.ready_calls("crg", SimpleNamespace(call=reply))
