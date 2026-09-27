import unittest

import markers

DOC = """# Title

intro

<!-- generated:alpha -->
old alpha
<!-- /generated -->

between

<!-- generated:beta -->
old beta
<!-- /generated -->
"""


class MarkerTests(unittest.TestCase):
    def test_sections_reads_every_body(self):
        self.assertEqual(markers.sections(DOC), {"alpha": "old alpha\n", "beta": "old beta\n"})

    def test_replace_rewrites_only_named_bodies(self):
        out = markers.replace(DOC, {"alpha": "new\nlines\n"})
        self.assertIn("<!-- generated:alpha -->\nnew\nlines\n<!-- /generated -->", out)
        self.assertIn("old beta", out)
        self.assertTrue(out.startswith("# Title\n\nintro\n"))

    def test_replace_adds_missing_trailing_newline(self):
        out = markers.replace(DOC, {"alpha": "x"})
        self.assertEqual(markers.sections(out)["alpha"], "x\n")

    def test_replace_refuses_missing_marker(self):
        with self.assertRaises(markers.MarkerError):
            markers.replace(DOC, {"gamma": "x\n"})

    def test_check_passes_on_regenerated_text(self):
        out = markers.replace(DOC, {"alpha": "a\n", "beta": "b\n"})
        self.assertEqual(markers.check(out, {"alpha": "a\n", "beta": "b\n"}), [])

    def test_check_names_a_hand_edited_section(self):
        out = markers.replace(DOC, {"alpha": "a\n", "beta": "b\n"})
        edited = out.replace("\na\n", "\na, edited\n")
        problems = markers.check(edited, {"alpha": "a\n", "beta": "b\n"})
        self.assertEqual(len(problems), 1)
        self.assertIn("alpha", problems[0])

    def test_check_names_a_missing_marker(self):
        problems = markers.check(DOC, {"gamma": "x\n"})
        self.assertEqual(len(problems), 1)
        self.assertIn("gamma", problems[0])

    def test_unterminated_and_duplicate_sections_are_errors(self):
        with self.assertRaises(markers.MarkerError):
            markers.sections("<!-- generated:a -->\nbody\n")
        dup = "<!-- generated:a -->\n1\n<!-- /generated -->\n<!-- generated:a -->\n2\n<!-- /generated -->\n"
        with self.assertRaises(markers.MarkerError):
            markers.sections(dup)

    def test_nested_marker_is_an_error(self):
        nested = "<!-- generated:a -->\n<!-- generated:b -->\n<!-- /generated -->\n<!-- /generated -->\n"
        with self.assertRaises(markers.MarkerError):
            markers.sections(nested)


if __name__ == "__main__":
    unittest.main()
