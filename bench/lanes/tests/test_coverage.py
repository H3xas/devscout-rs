import unittest

from lanes import coverage

DIFF = """diff --git a/src/A.cs b/src/A.cs
index 1111111..2222222 100644
--- a/src/A.cs
+++ b/src/A.cs
@@ -3 +3 @@ class A
-old
+new
@@ -10,0 +11,2 @@ class A
+added
+added
@@ -20,3 +22,0 @@
-gone
-gone
-gone
\\ No newline at end of file
diff --git a/src/New.cs b/src/New.cs
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/src/New.cs
@@ -0,0 +1,2 @@
+a
+b
diff --git a/src/Old.cs b/src/Old.cs
deleted file mode 100644
index 4444444..0000000
--- a/src/Old.cs
+++ /dev/null
@@ -1,2 +0,0 @@
-a
-b
diff --git a/src/From.cs b/src/To.cs
similarity index 100%
rename from src/From.cs
rename to src/To.cs
diff --git "a/src/Caf\\303\\251.cs" "b/src/Caf\\303\\251.cs"
index 5555555..6666666 100644
--- "a/src/Caf\\303\\251.cs"
+++ "b/src/Caf\\303\\251.cs"
@@ -1 +1 @@
-x
+y
"""


class ParseTests(unittest.TestCase):
    def setUp(self):
        self.parsed = coverage.parse_u0(DIFF)

    def test_every_file_is_touched(self):
        self.assertEqual(sorted(self.parsed),
                         ["src/A.cs", "src/Café.cs", "src/New.cs", "src/Old.cs", "src/To.cs"])

    def test_hunk_ranges(self):
        self.assertEqual(self.parsed["src/A.cs"], [[3, 1], [10, 0], [20, 3]])
        self.assertEqual(self.parsed["src/New.cs"], [[0, 0]])
        self.assertEqual(self.parsed["src/Old.cs"], [[1, 2]])
        self.assertEqual(self.parsed["src/To.cs"], [])
        self.assertEqual(self.parsed["src/Café.cs"], [[1, 1]])

    def test_empty_diff(self):
        self.assertEqual(coverage.parse_u0(""), {})


class IntervalTests(unittest.TestCase):
    def test_interval_rule(self):
        self.assertEqual(coverage.interval([5, 3]), (5, 7))
        self.assertEqual(coverage.interval([5, 1]), (5, 5))
        self.assertEqual(coverage.interval([5, 0]), (5, 6))
        self.assertEqual(coverage.interval([0, 0]), (0, 1))

    def test_insertion_overlaps_either_neighbour(self):
        truth = {"f": [[10, 0]]}
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[10, 1]]}), 1.0)
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[11, 1]]}), 1.0)
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[12, 1]]}), 0.0)
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[9, 1]]}), 0.0)
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[10, 0]]}), 1.0)
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[11, 0]]}), 1.0)
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[12, 0]]}), 0.0)

    def test_range_overlap_edges(self):
        truth = {"f": [[10, 3]]}
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[12, 5]]}), 1.0)
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[13, 5]]}), 0.0)
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[9, 0]]}), 1.0)
        self.assertEqual(coverage.hunk_coverage(truth, {"f": [[8, 0]]}), 0.0)

    def test_hunk_in_another_file_does_not_cover(self):
        self.assertEqual(coverage.hunk_coverage({"f": [[1, 1]]}, {"g": [[1, 1]]}), 0.0)

    def test_hunk_share(self):
        truth = {"f": [[1, 1], [50, 2]], "g": [[3, 1]]}
        self.assertAlmostEqual(coverage.hunk_coverage(truth, {"f": [[1, 1]], "g": [[3, 2]]}), 2 / 3)

    def test_no_truth_hunks_is_none(self):
        self.assertIsNone(coverage.hunk_coverage({"f": []}, {"f": [[1, 1]]}))


class CoverageTests(unittest.TestCase):
    def test_file_coverage(self):
        self.assertEqual(coverage.file_coverage(["a", "b", "c", "d"], ["a", "c", "x"]), 0.5)
        self.assertEqual(coverage.file_coverage(["a"], []), 0.0)

    def test_subset_coverage(self):
        self.assertEqual(coverage.subset_coverage(["a", "b"], ["b"]), 0.5)
        self.assertIsNone(coverage.subset_coverage([], ["b"]))

    def test_void_suffix_match_on_slash_boundary(self):
        truth = ["src/Foo.cs", "src/Deep/Bar.cs"]
        self.assertEqual(coverage.void_coverage(truth, ["Foo.cs"]), 0.5)
        self.assertEqual(coverage.void_coverage(truth, ["Deep/Bar.cs", "src/Foo.cs"]), 1.0)
        self.assertEqual(coverage.void_coverage(["src/BarFoo.cs"], ["Foo.cs"]), 0.0)
        self.assertEqual(coverage.void_coverage(truth, ["/src/Foo.cs"]), 0.0)
        self.assertEqual(coverage.void_coverage(truth, []), 0.0)

    def test_void_normalizes_leading_dot_slash(self):
        self.assertEqual(coverage.void_coverage(["src/Foo.cs"], ["./src/Foo.cs"]), 1.0)

    def test_summarize(self):
        self.assertEqual(coverage.summarize([0.2, 0.8, 0.4, None]),
                         {"median": 0.4, "min": 0.2, "max": 0.8, "n": 3})
        self.assertEqual(coverage.summarize([]), {"median": None, "min": None, "max": None, "n": 0})
        self.assertEqual(coverage.summarize([1, 2, 3, 4])["median"], 2.5)

    def test_paired_differences(self):
        idx = {"G1": [0.5, 0.75, 1.0], "G2": [0.0]}
        non = {"G1": [0.25, 0.5, 0.5], "G2": [0.5], "G3": [1.0]}
        self.assertEqual(coverage.paired_differences(idx, non), {"G1": 0.25, "G2": -0.5})


if __name__ == "__main__":
    unittest.main()
