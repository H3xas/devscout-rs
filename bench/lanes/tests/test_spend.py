import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch

import benchmark_host
from lanes import runtime, seal, spend, usage


class SpendTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name).resolve()
        self.lock_path = self.root / "host" / "lock"
        self.round = "2030-01-02-fixture"
        self.runtime = seal.round_root(self.root, self.round)
        self.binding = {"registration": "fixture"}
        self.limits = spend.Limits("12.00", "28.00", "40.00", "2.00", "4.00", 20)
        self.ledger = self.reopen(create=True)

    def reopen(self, *, create=False):
        lease = benchmark_host.acquire(path=self.lock_path)
        ledger = spend.Ledger(self.root, self.round, self.binding, spend.Authority(lease, self.limits))
        try:
            ledger.open(create=create)
        except BaseException:
            benchmark_host.release(lease)
            raise
        self.addCleanup(benchmark_host.release, lease)
        return ledger

    def reserve(self, slot, attempt=1, phase="round", cap=2):
        directory = self.runtime / "lanes" / slot / f"attempt-{attempt}"
        directory.mkdir(parents=True, exist_ok=True)
        launch = self.ledger.reserve(phase, slot, cap, directory)
        return launch, directory

    @staticmethod
    def capture(directory, price, *, limit=False):
        event = {"type": "result", "subtype": "success", "is_error": limit, "total_cost_usd": price}
        if limit:
            event.update(terminal_reason="api_error", result="You've hit your session limit",
                         usage=dict.fromkeys(usage.TOKEN_COUNTERS, 0))
        (directory / "stream.jsonl").write_text(json.dumps(event) + "\n")

    def complete(self, slot, price, attempt=1, *, phase="round", limit=False):
        launch, directory = self.reserve(slot, attempt, phase)
        self.capture(directory, price, limit=limit)
        return self.ledger.settle(launch)

    def held_proof(self):
        launch, directory = self.reserve("control", phase="proof", cap=1)
        self.capture(directory, 0.5394618000000001)
        previous = {"price": None, "account_limit": False,
                    "stream_sha256": runtime.digest(directory / "stream.jsonl")}
        with patch.object(spend, "terminal", return_value=previous):
            self.assertEqual(self.ledger.settle(launch), previous)
        return launch, directory, previous

    def test_float_prices_round_up_only_beyond_ledger_precision(self):
        self.assertEqual(self.complete("noisy", 0.5394618000000001)["price"], "0.539461800001")
        self.assertEqual(self.complete("short", 0.25)["price"], "0.25")

    def test_serial_reservation_includes_overshoot_and_exact_boundaries(self):
        self.complete("proof", 10, phase="proof")
        self.complete("first", 17)
        self.complete("second", 4.5)
        self.complete("third", 4.5)
        self.ledger.room("round", "fourth", 2)
        self.complete("fourth", 0.01)
        with self.assertRaises(spend.Exhausted):
            self.ledger.room("round", "fifth", 2)

    def test_account_limit_charge_is_separate_from_attempt_count(self):
        self.assertEqual(self.complete("work", 0, limit=True)["price"], "0")
        self.assertEqual(self.complete("work", 1.01, 2, limit=True)["price"], "1.01")
        self.complete("work", 1, 3)
        self.complete("work", 1, 4)
        with self.assertRaisesRegex(spend.Exhausted, "attempt ceiling"):
            self.ledger.room("round", "work", 2)

    def test_one_live_reservation_and_idempotent_settlement(self):
        start = threading.Barrier(2)
        outcomes = []

        def reserve(slot):
            start.wait()
            try:
                outcomes.append(self.reserve(slot))
            except seal.SealError:
                outcomes.append(None)

        threads = [threading.Thread(target=reserve, args=(slot,)) for slot in ("left", "right")]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertEqual(outcomes.count(None), 1)
        launch, directory = next(outcome for outcome in outcomes if outcome is not None)
        self.capture(directory, 1)
        first = self.ledger.settle(launch)
        self.assertEqual(first, self.ledger.settle(launch))
        with self.assertRaisesRegex(seal.SealError, "duplicate launch"):
            self.ledger.reserve("round", directory.parent.name, 2, directory)
        self.capture(directory, 2)
        with self.assertRaisesRegex(seal.SealError, "differs from the prior settlement"):
            self.ledger.settle(launch)

    def test_resume_recovers_terminal_capture_from_interrupted_owner(self):
        _, directory = self.reserve("work")
        self.capture(directory, 0.25)
        with self.assertRaisesRegex(seal.SealError, "active"):
            self.ledger.open()
        benchmark_host.release(self.ledger.authority.lease)
        ledger = self.reopen()
        self.assertEqual(next(iter(runtime.read(ledger.path)["entries"].values()))["terminal"]["price"], "0.25")

    def test_resume_settles_a_held_terminal_from_its_unchanged_stream(self):
        launch, directory, previous = self.held_proof()
        benchmark_host.release(self.ledger.authority.lease)
        ledger = self.reopen()
        expected = dict(previous, price="0.539461800001")
        self.assertEqual(runtime.read(ledger.path)["entries"][launch]["terminal"], expected)
        self.assertEqual(runtime.read(directory / "settlement.json"), expected)
        self.assertEqual(ledger.status()["proof"], {"counted": "1", "held": "0", "settled": expected["price"]})
        self.assertEqual(ledger.status()["combined_held"], "0")
        with self.assertRaisesRegex(spend.Exhausted, "attempt ceiling"):
            ledger.room("proof", "control", 1)
        ledger.room("proof", "next", 1)

    def test_resume_rejects_changed_stream_for_a_held_terminal(self):
        _, directory, previous = self.held_proof()
        self.capture(directory, 0.539461800001)
        benchmark_host.release(self.ledger.authority.lease)
        with self.assertRaisesRegex(seal.SealError, "unreconciled"):
            self.reopen()
        self.assertEqual(runtime.read(directory / "settlement.json"), previous)

    def test_resume_rejects_changed_account_limit_evidence_for_a_held_terminal(self):
        launch, directory, previous = self.held_proof()
        disputed = dict(previous, account_limit=True)
        state = runtime.read(self.ledger.path)
        state["entries"][launch]["terminal"] = disputed
        runtime.write(self.ledger.path, state)
        runtime.write(directory / "settlement.json", disputed)
        benchmark_host.release(self.ledger.authority.lease)
        with self.assertRaisesRegex(seal.SealError, "unreconciled"):
            self.reopen()
        self.assertEqual(runtime.read(directory / "settlement.json"), disputed)

    def test_resume_rejects_a_priced_witness_without_a_recorded_upgrade(self):
        _, directory, _ = self.held_proof()
        runtime.write(directory / "settlement.json", spend.terminal(directory / "stream.jsonl"))
        benchmark_host.release(self.ledger.authority.lease)
        with self.assertRaisesRegex(seal.SealError, "settlement witness differs"):
            self.reopen()

    def test_resume_finishes_an_interrupted_terminal_upgrade(self):
        launch, directory, previous = self.held_proof()
        benchmark_host.release(self.ledger.authority.lease)
        with patch.object(spend.Ledger, "_write", side_effect=OSError("interrupted ledger write")):
            with self.assertRaisesRegex(OSError, "interrupted ledger write"):
                self.reopen()
        self.assertEqual(runtime.read(self.ledger.path)["entries"][launch]["terminal"], previous)
        ledger = self.reopen()
        expected = dict(previous, price="0.539461800001")
        self.assertEqual(runtime.read(ledger.path)["entries"][launch]["terminal"], expected)
        self.assertEqual(runtime.read(directory / "settlement.json"), expected)

    def test_missing_or_malformed_price_blocks_resume_after_either_start_boundary(self):
        _, directory = self.reserve("work")
        with self.assertRaisesRegex(seal.SealError, "unreconciled"):
            self.ledger.room("round", "another", 2)
        self.capture(directory, "bad")
        benchmark_host.release(self.ledger.authority.lease)
        with self.assertRaisesRegex(seal.SealError, "unreconciled"):
            self.reopen()

    def test_reset_missing_and_changed_binding_all_refuse(self):
        self.complete("work", 1)
        saved = runtime.read(self.ledger.path)
        runtime.write(self.ledger.path, dict(saved, entries={}))
        with self.assertRaisesRegex(seal.SealError, "witnesses differ"):
            self.ledger.open()
        runtime.write(self.ledger.path, saved)
        self.ledger.binding = dict(self.ledger.binding, identity={"registration": "changed"})
        with self.assertRaisesRegex(seal.SealError, "binding"):
            self.ledger.open()
        self.ledger.path.unlink()
        with self.assertRaisesRegex(seal.SealError, "without its ledger"):
            self.ledger.open(create=True)

    def test_inherited_lock_lives_until_child_exits(self):
        lease = self.ledger.authority.lease
        child = subprocess.Popen([sys.executable, "-c", "input()"], stdin=subprocess.PIPE,
                                 pass_fds=(lease.fd,))
        try:
            with self.assertRaises(benchmark_host.HostAdmissionError):
                benchmark_host.acquire(path=self.lock_path)
            benchmark_host.release(lease)
            with self.assertRaises(benchmark_host.HostAdmissionError):
                benchmark_host.acquire(path=self.lock_path)
        finally:
            child.communicate(b"\n", timeout=10)
        self.assertEqual(child.returncode, 0)
        resumed = benchmark_host.acquire(path=self.lock_path)
        self.addCleanup(benchmark_host.release, resumed)
        benchmark_host.check(resumed)

    def test_linked_lock_refuses(self):
        lease = self.ledger.authority.lease
        wrong = self.lock_path.with_name("redirected")
        os.symlink(self.lock_path, wrong)
        with self.assertRaises(benchmark_host.HostAdmissionError):
            benchmark_host.acquire(path=wrong)
        benchmark_host.check(lease)
