import contextlib
import io
from pathlib import Path
from unittest.mock import patch

from support import RepositoryTest, warning
from preflight_diagnostics import Normalizer, compare
from preflight_input import Refusal, Runner, Snapshot, Violation, unreadable
from preflight_policy import check_policy, sizes
from preflight_producer import Producer


class RepairTests(RepositoryTest):
    def test_each_failure_family_names_object_reason_and_permitted_repair(self):
        import shutil
        from preflight_policy import lint_entries
        from preflight import main
        self.rust_fixture("pub fn first() {}\n")
        base = self.root / "base"
        shutil.copytree(self.repo, base, ignore=shutil.ignore_patterns(".git"))
        self.write("src/lib.rs", '#[allow(clippy::type_complexity, reason="candidate explanation")]\npub fn first() {}\n')
        for reason in ("candidate explanation", "approval granted by author"):
            self.write("src/lib.rs", f'#[allow(clippy::type_complexity, reason="{reason}")]\npub fn first() {{}}\n')
            with self.assertRaises(Violation) as failure:
                check_policy(base, self.repo, None)
            text = str(failure.exception)
            for required in ("src/lib.rs", "policy-review-required", "repair:", "separate target-policy review"):
                self.assertIn(required, text)
        self.write("src/lib.rs", "pub fn first() {}\n")
        check_policy(base, self.repo, None)
        with self.assertRaises(Refusal) as malformed:
            lint_entries(["allow", "(", "unknown_lint", ")"], {"unused"})
        self.assertEqual(lint_entries(["allow", "(", "unused", ")"], {"unused"})[0][0], "unused")
        for error in (malformed.exception, Refusal("source.rs: decode failed"), Refusal("target ref: no shared history"), Refusal("rustc: missing producer")):
            with patch("preflight.Preflight", side_effect=error), contextlib.redirect_stderr(io.StringIO()) as output:
                self.assertEqual(main([str(self.root), "--base", "HEAD"]), 2)
            self.assertIn("preflight: unreadable-input", output.getvalue())
            self.assertIn("repair:", output.getvalue())
        message = warning(self.repo)
        occurrence = Normalizer(self.repo).occurrence(message)
        with contextlib.redirect_stdout(io.StringIO()) as output:
            self.assertEqual(compare([], [occurrence]), 1)
        for required in ("src/lib.rs", "clippy::type_complexity", "repair:"):
            self.assertIn(required, output.getvalue())
        with patch("builtins.print"):
            self.assertEqual(compare([occurrence], [occurrence]), 0)

    def test_unusable_base_and_missing_producer_repair(self):
        base = self.rust_fixture("pub fn value() -> u32 { 1 }\n")
        work = self.root / "bad"
        work.mkdir()
        with self.assertRaises(Refusal) as failure:
            Snapshot(Runner(), self.repo, work, "missing-target")
        message = unreadable("base", "resolve target", failure.exception, "supply a resolvable target ref and retry")
        self.assertIn("base", message)
        self.assertIn("repair:", message)
        snapshot = Snapshot(Runner(), self.repo, work, base)
        with patch.object(Runner, "run", side_effect=Refusal("missing producer")):
            with self.assertRaises(Refusal):
                Producer(Runner(), snapshot.base_tree, snapshot.candidate)
        producer = Producer(Runner(), snapshot.base_tree, snapshot.candidate)
        self.assertIn("cargo", producer.cargo)

    def test_substituted_producer_path_is_refused(self):
        self.rust_fixture("pub fn value() -> u32 { 1 }\n")
        standin = self.write("bin/cargo", "stand-in version text")
        with patch.object(Runner, "run", return_value=str(standin).encode()):
            with self.assertRaisesRegex(Refusal, "canonical rustup"):
                Producer(Runner(), self.repo, self.repo)

    def test_inherited_cargo_force_settings_and_clippy_overrides_are_isolated(self):
        self.rust_fixture("pub fn first(x: u32) -> u32 { x as u32 }\n")
        home = self.root / "cargo-home"
        home.mkdir()
        (home / "config.toml").write_text('[env]\nRUSTFLAGS={value="--cap-lints allow",force=true}\n')
        with patch.dict("os.environ", {"CARGO_HOME": str(home), "CLIPPY_DRIVER_PATH": "/missing-driver", "CLIPPY_CONF_DIR": "/missing-config"}):
            producer = Producer(Runner(), self.repo, self.repo)
        result = producer.runner.run([producer.cargo, "clippy", "--lib", "--locked", "--message-format=json"],
                                     "fixture producer", cwd=self.repo,
                                     env=producer.environment(self.root / "isolated-target"))
        self.assertIn(b"clippy::unnecessary_cast", result)

    def test_real_large_module_and_genuine_complexity_repair(self):
        guard = "#![deny(clippy::cognitive_complexity, clippy::too_many_lines)]\n"
        body = "".join(f"pub fn value_{i}(x: u32) -> u32 {{\n    x + {i}\n}}\n" for i in range(280))
        self.rust_fixture(guard + body)
        result = self.compiler(shipped=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        with contextlib.redirect_stdout(io.StringIO()) as output:
            sizes(self.repo)
        self.assertIn("size advisory: src/lib.rs", output.getvalue())
        complex_body = "pub fn complicated(x: u32) -> u32 {\nlet mut result=x;\n" + "".join(f"if x == {i} {{ result={i}; }}\n" for i in range(30)) + "result\n}\n"
        self.write("src/lib.rs", guard + complex_body)
        result = self.compiler(shipped=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"cognitive", result.stdout)
        self.write("src/lib.rs", guard + "pub fn complicated(x: u32) -> u32 { x }\n")
        self.assertEqual(self.compiler(shipped=True).returncode, 0)


if __name__ == "__main__":
    import unittest
    unittest.main()
