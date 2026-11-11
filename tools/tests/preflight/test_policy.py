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

    def test_malformed_policy_is_a_refusal(self):
        self.write("clippy.toml", 'threshold = [\n')
        with self.assertRaisesRegex(Refusal, "clippy.toml"):
            self.check()


if __name__ == "__main__":
    import unittest
    unittest.main()
