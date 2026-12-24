import unittest

import own_member_calls


def edge(line, member, to, **extra):
    return {"kind": "uses-member", "from_file": "A.cs", "from_line": line, "member": member,
            "to": to, "to_file": "T.cs", **extra}


def record(line, member, target, shape="bare", **extra):
    return {"file": "A.cs", "startLine": line, "member": member, "target": target,
            "shape": shape, "external": target is None, **extra}


BEFORE = {"edges": [edge(1, "Run", "N.A"), edge(9, "Gone", "N.A"),
                    {"kind": "uses-type", "from_file": "A.cs", "from_line": 1, "to": "N.A"}]}
AFTER = {"edges": [edge(1, "Run", "N.A"), edge(2, "Own", "N.A"), edge(3, "Own", "N.B"),
                   edge(4, "Guess", "N.A", tier="guess", heuristic=True)]}
REFS = [record(1, "Run", "N.A", shape="access"), record(2, "Own", "N.A"),
        record(3, "Own", "N.A"), record(4, "Guess", "N.A"), record(5, "Out", None),
        record(9, "Gone", "N.A", shape="access")]


class OwnMemberCallTests(unittest.TestCase):
    def test_counts_added_lost_and_found_rows(self):
        report, wrong = own_member_calls.compare(REFS, BEFORE, AFTER)
        self.assertEqual(report["precise"]["before"]["right"], 2)
        self.assertEqual(report["precise"]["after"],
                         {"rows": 3, "right": 2, "wrong": 1, "precision": 2 / 3})
        self.assertEqual((report["added"]["rows"], report["added"]["wrong"]), (2, 1))
        self.assertEqual(report["lost"]["rows"], 1)
        self.assertEqual(report["unqualified"],
                         {"calls": 3, "before": 0, "after": 1, "missed": 2})
        self.assertEqual([(w["line"], w["bound"], w["expected"]) for w in wrong],
                         [(3, "N.B", ["N.A"])])

    def test_two_calls_on_one_line_need_two_rows(self):
        refs = [record(2, "Own", "N.A"), record(2, "Own", "N.A")]
        report, _ = own_member_calls.compare(refs, {"edges": []}, {"edges": [edge(2, "Own", "N.A")]})
        self.assertEqual(report["unqualified"]["missed"], 1)

    def test_a_file_outside_the_loaded_units_is_not_judged(self):
        units = [{"status": "failed", "files": ["A.cs"]}, {"status": "ok", "files": ["B.cs"]}]
        report, wrong = own_member_calls.compare(REFS, BEFORE, AFTER, units)
        self.assertEqual(report["added"]["rows"], 0)
        self.assertEqual(wrong, [])

    def test_an_enum_member_matches_its_enum(self):
        refs = [record(1, "Red", "N.Color.Red", shape="access", targetKind="enum-member")]
        report, _ = own_member_calls.compare(refs, {"edges": []}, {"edges": [edge(1, "Red", "N.Color")]})
        self.assertEqual(report["added"]["wrong"], 0)


if __name__ == "__main__":
    unittest.main()
