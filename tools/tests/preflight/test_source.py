import sys
from pathlib import Path
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from preflight_input import Refusal
from preflight_source import Source, corresponding


class SourceTests(unittest.TestCase):
    def source(self, text):
        return Source(text.encode(), "src/widget.rs")

    def anchor(self, text, needle):
        source = self.source(text)
        start = text.encode().index(needle.encode())
        return source.anchor(start, start + len(needle.encode()))

    def test_line_movement_preserves_anchor(self):
        before = "fn first() { let x = 42; }"
        after = "\n\nfn first() {\nlet x = 42;\n}"
        self.assertEqual(self.anchor(before, "42").key, self.anchor(after, "42").key)

    def test_reflow_around_numeric_range_tokens_preserves_anchor(self):
        before = "fn first() { let values = 0..42; }"
        after = "fn first() { let values = 0\n .. \n42; }"
        self.assertEqual(self.anchor(before, "42").key, self.anchor(after, "42").key)

    def test_same_file_same_lint_substitution_changes_owner(self):
        self.assertNotEqual(self.anchor("fn first() { let x = 42; }", "42").key,
                            self.anchor("fn second() { let x = 42; }", "42").key)

    def test_impl_signature_is_part_of_owner(self):
        self.assertNotEqual(self.anchor("impl First { fn get() { 42; } }", "42").key,
                            self.anchor("impl Second { fn get() { 42; } }", "42").key)

    def test_edited_owner_retains_unique_unchanged_statement(self):
        a = self.anchor("fn first() { let x = 42; let y = 1; }", "42")
        b = self.anchor("fn first() { let x = 42; let y = 2; }", "42")
        self.assertTrue(corresponding(a, b))

    def test_edited_owner_with_repeated_anchor_is_refused(self):
        a = self.anchor("fn first() { call(); call(); }", "call")
        b = self.anchor("fn first() { call(); call(); other(); }", "call")
        with self.assertRaisesRegex(Refusal, "ambiguous"):
            corresponding(a, b)

    def test_raw_strings_chars_lifetimes_and_nested_comments(self):
        source = self.source('fn get<\'a>() { let s = br###"#[allow(unused)]"###; /* /* } */ */ let c = \'}\'; }')
        self.assertEqual(len(source.attributes), 0)
        self.assertEqual(len(source.owners), 2)

    def test_unbalanced_input_is_refused(self):
        for text in ('fn get() {', 'fn get() { "unterminated }', '/* unterminated'):
            with self.subTest(text=text), self.assertRaises(Refusal):
                self.source(text)

    def test_braced_imports_have_distinct_condition_owners(self):
        source = self.source("#[cfg(test)] use super::{first};\n#[cfg(unix)] use super::{second};")
        owners = [source.owner_at(a, b).key for a, b, _ in source.attributes]
        self.assertEqual(len(set(owners)), 2)

    def test_mutually_exclusive_named_items_have_condition_qualified_owners(self):
        source = self.source("#[cfg(unix)] fn count() {}\n#[cfg(not(unix))] fn count() {}")
        owners = [source.owner_at(a, b).key for a, b, _ in source.attributes]
        self.assertEqual(len(set(owners)), 2)

    def test_doc_text_is_an_anchor(self):
        a = self.anchor("/// Existing docs.\nfn first() {}", "Existing")
        b = self.anchor("\n/// Existing docs.\nfn first() {}", "Existing")
        c = self.anchor("/// Other docs.\nfn first() {}", "Other")
        self.assertEqual(a.key, b.key)
        self.assertNotEqual(a.key, c.key)


if __name__ == "__main__":
    unittest.main()
