"""Finite selector suite; it never invokes the parent preflight inventory."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

SELECTORS = {
    "same-local-and-ci-contract": ("test_contract",),
    "inspection-error-fails": ("test_inputs", "test_diagnostics.DiagnosticTests.test_incomplete_failed_malformed_and_post_trailer_streams_refuse"),
    "diagnostic-substitution-rejected": ("test_source", "test_diagnostics", "test_process"),
    "exception-policy-reviewed": ("test_policy",),
    "repair-is-valid": ("test_repairs", "test_policy"),
    "no-forced-line-shuffling": ("test_repairs.RepairTests.test_real_large_module_and_genuine_complexity_repair",),
}


def main():
    if len(sys.argv) > 2 or len(sys.argv) == 2 and sys.argv[1] not in SELECTORS:
        print("preflight: unreadable-input: selftest selector; repair: use one of " + ", ".join(SELECTORS), file=sys.stderr)
        return 2
    names = SELECTORS[sys.argv[1]] if len(sys.argv) == 2 else tuple(sorted({name.split(".")[0] for group in SELECTORS.values() for name in group}))
    suite = unittest.defaultTestLoader.loadTestsFromNames(names)
    return 0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1


if __name__ == "__main__":
    sys.exit(main())
