import unittest

from grid import grade

CORE = {f"c{i}.cs" for i in range(20)}


class ReferencesBandTests(unittest.TestCase):
    def test_correct_at_exactly_three_quarters_with_two_outside(self):
        files = set(sorted(CORE)[:15]) | {"x1.cs", "x2.cs"}
        g = grade.references(files, CORE)
        self.assertEqual(g["grade"], "correct")
        self.assertEqual(g["recall"], 0.75)
        self.assertEqual(g["outside"], ["x1.cs", "x2.cs"])

    def test_three_outside_drops_to_partial(self):
        files = set(sorted(CORE)[:15]) | {"x1.cs", "x2.cs", "x3.cs"}
        self.assertEqual(grade.references(files, CORE)["grade"], "partial")

    def test_declaring_and_admissible_files_are_not_outside(self):
        files = set(CORE) | {"decl.cs", "adm1.cs", "adm2.cs", "adm3.cs"}
        g = grade.references(files, CORE, declaring={"decl.cs"}, admissible={"adm1.cs", "adm2.cs", "adm3.cs"})
        self.assertEqual(g["grade"], "correct")
        self.assertEqual(g["outside"], [])
        self.assertEqual(g["precision"], round(23 / 24, 6))

    def test_partial_at_exactly_forty_percent_and_wrong_below(self):
        self.assertEqual(grade.references(set(sorted(CORE)[:8]), CORE)["grade"], "partial")
        self.assertEqual(grade.references(set(sorted(CORE)[:7]), CORE)["grade"], "wrong")

    def test_empty_answer_is_wrong_with_zero_precision(self):
        g = grade.references(set(), CORE)
        self.assertEqual((g["grade"], g["precision"]), ("wrong", 0.0))

    def test_empty_core_is_refused(self):
        with self.assertRaises(ValueError):
            grade.references({"a.cs"}, set())


class ImpactBandTests(unittest.TestCase):
    GRADED = {"a.cs", "b.cs", "c.cs", "d.cs"}

    def test_correct_needs_full_recall_within_five_times(self):
        self.assertEqual(grade.impact(self.GRADED, 20, self.GRADED)["grade"], "correct")
        over = grade.impact(self.GRADED, 21, self.GRADED)
        self.assertEqual((over["grade"], over["cap"]), ("partial", 20))

    def test_half_is_partial_and_less_is_wrong(self):
        self.assertEqual(grade.impact({"a.cs", "b.cs"}, 2, self.GRADED)["grade"], "partial")
        self.assertEqual(grade.impact({"a.cs"}, 1, self.GRADED)["grade"], "wrong")

    def test_precision_counts_admissible(self):
        g = grade.impact({"a.cs", "z.cs", "y.cs", "w.cs"}, 4, {"a.cs"}, admissible={"z.cs"})
        self.assertEqual(g["precision"], 0.5)


class LocateTests(unittest.TestCase):
    def test_primary_credited_and_miss(self):
        self.assertEqual(grade.locate({"p/A.cs"}, "p/A.cs")["grade"], "correct")
        credited = "src/MassTransit/Middleware/InMemoryOutbox/InMemoryOutboxConsumeContext.cs"
        self.assertEqual(grade.locate({credited}, "p/A.cs", [credited])["grade"], "partial")
        self.assertEqual(grade.locate({"x.cs"}, "p/A.cs")["grade"], "wrong")

    def test_credited_file_is_matched_by_full_path_only(self):
        same_name = "src/MassTransit/Middleware/Outbox/InMemoryOutboxConsumeContext.cs"
        credited = "src/MassTransit/Middleware/InMemoryOutbox/InMemoryOutboxConsumeContext.cs"
        self.assertEqual(grade.locate({same_name}, "p/A.cs", [credited])["grade"], "wrong")


class HopAndCarryTests(unittest.TestCase):
    def test_hop_recall(self):
        self.assertEqual(grade.hop_recall({"a", "b"}, {"a", "c"}), 0.5)
        self.assertIsNone(grade.hop_recall({"a"}, set()))

    def test_carried_grade_only_on_identical_digest(self):
        carried = {"abc": "partial"}
        self.assertEqual(grade.carried_grade("abc", carried), "partial")
        self.assertIsNone(grade.carried_grade("abd", carried))


if __name__ == "__main__":
    unittest.main()
