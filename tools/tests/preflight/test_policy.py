import contextlib
import io
from pathlib import Path
import shutil
from unittest.mock import patch

from support import RepositoryTest
from preflight_input import Refusal, Violation
from preflight_policy import check_policy, lint_entries, suppressions, compare_suppressions, sizes


class PolicyTests(RepositoryTest):
    def setUp(self):
        super().setUp()
        self.rust_fixture("#![cfg_attr(not(test), deny(clippy::too_many_lines, clippy::cognitive_complexity))]\n"
                          "#[allow(clippy::type_complexity, reason = \"base exception\")]\nfn first() {}\nfn second() {}")
        self.base_tree = self.root / "base"
        shutil.copytree(self.repo, self.base_tree, ignore=shutil.ignore_patterns(".git"))

    def check(self):
        return check_policy(self.base_tree, self.repo, None)

    def mutate(self, old, new):
        p = self.repo / "src/lib.rs"
        p.write_text(p.read_text().replace(old, new))

    def test_unchanged_reason_changes_and_removals_are_usable(self):
        self.check()
        self.mutate("base exception", "clearer explanation")
        self.check()
        self.mutate('#[allow(clippy::type_complexity, reason = "clearer explanation")]\n', "")
        self.check()

    def test_equal_count_replacement_allow_expect_group_and_conditions_fail(self):
        original = (self.repo / "src/lib.rs").read_text()
        for old, new in (("fn first", "fn replacement"), ("allow(clippy::type_complexity", "expect(clippy::type_complexity"),
                         ("clippy::type_complexity", "clippy::all"),
                         ("not(test)", "test")):
            with self.subTest(new=new):
                self.write("src/lib.rs", original.replace(old, new))
                with self.assertRaisesRegex(Violation, "policy-review-required"):
                    self.check()
        self.write("src/lib.rs", original)

    def test_compound_nested_condition_and_unknown_declarations(self):
        entries = lint_entries(["cfg_attr", "(", "test", ",", "cfg_attr", "(", "unix", ",",
                                "allow", "(", "unused", ",", "dead_code", ")", ")", ")"], {"unused", "dead_code"})
        self.assertEqual(len(entries), 2)
        self.assertEqual(entries[0][2], (("test",), ("unix",)))
        for values in (["allow", "(", "unknown_lint", ")"], ["allow", "(", ")"], ["allow", "(", "unused", ",", ",", ")"]):
            with self.assertRaises(Refusal):
                lint_entries(values, {"unused"})

    def test_neighboring_and_enclosing_cfg_broadening_is_review_required(self):
        for before, after in (
            ('#[cfg(test)]\n#[allow(clippy::type_complexity)]\nfn first() {}',
             '#[allow(clippy::type_complexity)]\nfn first() {}'),
            ('#[cfg(test)]\nmod local { #[allow(clippy::type_complexity)] fn first() {} }',
             'mod local { #[allow(clippy::type_complexity)] fn first() {} }'),
        ):
            with self.subTest(before=before):
                (self.base_tree / "src/lib.rs").write_text(before)
                self.write("src/lib.rs", after)
                with self.assertRaisesRegex(Violation, "policy-review-required"):
                    self.check()

    def test_conditional_suppression_narrowing_passes(self):
        self.mutate('allow(clippy::type_complexity, reason = "base exception")',
                    'cfg_attr(test, allow(clippy::type_complexity))')
        self.check()

    def test_enclosing_cfg_narrowing_passes(self):
        self.mutate('#[allow(clippy::type_complexity', '#[cfg(test)]\n#[allow(clippy::type_complexity')
        self.check()

    def test_known_group_narrowing_and_widening(self):
        vocabulary = {"clippy::all": frozenset(("clippy::first", "clippy::second")),
                      "clippy::first": frozenset(("clippy::first",))}
        (self.base_tree / "src/lib.rs").write_text('#[allow(clippy::all)] fn first() {}')
        self.write("src/lib.rs", '#[allow(clippy::first)] fn first() {}')
        base = suppressions(self.base_tree, ["src/lib.rs"], vocabulary)
        head = suppressions(self.repo, ["src/lib.rs"], vocabulary)
        compare_suppressions(base, head)
        with self.assertRaisesRegex(Violation, "policy-review-required"):
            compare_suppressions(head, base)

    def test_threshold_cargo_settings_and_self_approval_cannot_widen(self):
        for filename, content in (("clippy.toml", "too-many-lines-threshold=101\ncognitive-complexity-threshold=25\n"),
                                  ("Cargo.toml", (self.repo / "Cargo.toml").read_text() + '\n[lints.rust]\nunused="allow"\n'),
                                  (".cargo/config.toml", '[build]\nrustflags=["--cap-lints", "allow"]\n')):
            with self.subTest(filename=filename):
                path = self.repo / filename
                old = path.read_text() if path.exists() else None
                self.write(filename, content)
                with self.assertRaisesRegex(Violation, "policy-review-required"):
                    self.check()
                if old is None:
                    path.unlink()
                else:
                    path.write_text(old)
        self.write("tools/size-ratchet.toml", '[allow_counts]\n[file_ceilings]\n[approval]\nauthorized=true\n')
        with self.assertRaisesRegex(Refusal, "unsupported"):
            self.check()

    def test_advisory_ceiling_is_not_a_substitution_budget(self):
        self.write("tools/size-ratchet.toml", '[allow_counts]\ntoo_many_lines=999\n[file_ceilings]\n"src/new.rs"=9999\n')
        self.write("src/new.rs", "pub fn value() -> u32 { 1 }\n" * 801)
        with patch("builtins.print") as output:
            sizes(self.repo)
        self.assertTrue(any("advisory" in str(c) for c in output.call_args_list))
        self.mutate("fn second()", "#[allow(clippy::too_many_lines)]\nfn second()")
        with self.assertRaises(Violation):
            self.check()

    def test_lint_configuration_attributes_refuse_at_every_scope(self):
        (self.base_tree / "src/lib.rs").write_text("pub fn value() {}")
        forms = (
            '#[ATTRIBUTE] pub fn value() {}',
            '#[ATTRIBUTE] mod local { pub fn value() {} }',
            '#![ATTRIBUTE] pub fn value() {}',
            'mod local { #![ATTRIBUTE] pub fn value() {} }',
            '#[cfg_attr(unix, ATTRIBUTE)] pub fn value() {}',
            '#[r#cfg_attr(unix, ATTRIBUTE)] pub fn value() {}',
            '#[cfg_attr(unix, cfg_attr(test, ATTRIBUTE))] mod local {}',
        )
        attributes = ('clippy::msrv = "1.30"', 'clippy::cognitive_complexity = "100"',
                      'clippy::unknown_setting = "value"', 'automatically_derived',
                      'r#clippy::r#msrv = "1.30"', '::clippy::msrv = "1.30"',
                      'r#automatically_derived', 'doc(hidden)', 'r#doc(r#hidden, inline)')
        for attribute in attributes:
            for form in forms:
                with self.subTest(attribute=attribute, form=form):
                    self.write("src/lib.rs", form.replace("ATTRIBUTE", attribute))
                    with self.assertRaisesRegex(Refusal, "unsupported lint configuration attribute") as failure:
                        self.check()
                    for required in ("src/lib.rs", attribute.split(" =")[0].split("(")[0].replace("r#", "").lstrip(":"), "repair:"):
                        self.assertIn(required, str(failure.exception))
        self.write("src/lib.rs", "pub fn value() {}")
        self.check()

    def test_raw_and_absolute_lint_attributes_cannot_hide_policy(self):
        for attribute in ('r#allow(clippy::type_complexity)',
                          '::allow(clippy::type_complexity)',
                          'r#cfg_attr(unix, r#allow(clippy::type_complexity))'):
            with self.subTest(attribute=attribute):
                self.mutate('fn second()', f'#[{attribute}] fn second()')
                with self.assertRaisesRegex(Violation, "policy-review-required"):
                    self.check()
                self.write("src/lib.rs", (self.base_tree / "src/lib.rs").read_text())

    def test_real_clippy_attribute_bypasses_are_refused(self):
        from preflight import GATES, main
        cases = (
            ('clippy::msrv = "1.30"', "manual_range_contains",
             'pub fn value(x: u32) -> bool { x >= 1 && x < 10 }', 0),
            ('clippy::cognitive_complexity = "100"', "cognitive_complexity",
             'pub fn value(x: u32) -> u32 { let mut result=x;'
             + ''.join(f'if x == {i} {{ result={i}; }}' for i in range(30)) + 'result }', 101),
            ('doc(hidden)', 'missing_docs', 'pub fn value() {}', 0),
        )
        forms = ('#[ATTRIBUTE] BODY', '#[ATTRIBUTE] mod local { BODY }',
                 '#[cfg_attr(unix, ATTRIBUTE)] BODY')
        for attribute, lint, body, status in cases:
            guard = "#![warn(missing_docs)]\n//! Crate.\n" if lint == "missing_docs" else "#![deny(clippy::cognitive_complexity)]\n"
            code = lint if lint == "missing_docs" else "clippy::" + lint
            base = self.rust_fixture(guard + body)
            (self.base_tree / "src/lib.rs").write_text(guard + body)
            result = self.compiler(shipped=True)
            self.assertEqual(result.returncode, status, result.stderr)
            self.assertIn(code.encode(), result.stdout)
            for index, form in enumerate(forms):
                with self.subTest(attribute=attribute, form=form):
                    self.write("src/lib.rs", guard + form.replace("ATTRIBUTE", attribute).replace("BODY", body))
                    suppressed = self.compiler(shipped=True)
                    self.assertEqual(suppressed.returncode, 0, suppressed.stderr)
                    self.assertNotIn(('"code":"' + code + '"').encode(), suppressed.stdout)
                    work = self.root / f"command-work-{lint}-{index}"
                    work.mkdir(exist_ok=True)
                    with patch("preflight.__file__", str(self.repo / "tools/preflight.py")), \
                         patch("preflight.GATES", tuple(g for g in GATES if g.name == "base-policy-and-size")), \
                         contextlib.redirect_stdout(io.StringIO()) as output, \
                         contextlib.redirect_stderr(io.StringIO()) as errors:
                        self.assertEqual(main([str(work), "--base", base]), 2)
                    for required in ("preflight: unreadable-input", "base-policy-and-size", "src/lib.rs", "repair:"):
                        self.assertIn(required, errors.getvalue())
                    self.assertNotIn("inventory complete", output.getvalue())
                    self.write("src/lib.rs", guard + body)
                    self.check()

    def test_base_lint_configuration_attributes_also_refuse(self):
        for attribute in ('clippy::msrv = "1.30"', 'clippy::cognitive_complexity = "100"',
                          'automatically_derived', 'doc(hidden)'):
            with self.subTest(attribute=attribute):
                source = f'#[{attribute}] pub fn value() {{}}'
                (self.base_tree / "src/lib.rs").write_text(source)
                self.write("src/lib.rs", source)
                with self.assertRaisesRegex(Refusal, "unsupported lint configuration attribute"):
                    self.check()

    def test_malformed_policy_is_a_refusal(self):
        self.write("clippy.toml", 'threshold = [\n')
        with self.assertRaisesRegex(Refusal, "clippy.toml"):
            self.check()


if __name__ == "__main__":
    import unittest
    unittest.main()
