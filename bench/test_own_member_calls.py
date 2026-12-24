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
        report, wrong, _ = own_member_calls.compare(REFS, BEFORE, AFTER)
        self.assertEqual(report["precise"]["before"]["right"], 2)
        self.assertEqual(report["precise"]["after"],
                         {"rows": 3, "right": 2, "wrong": 1, "precision": 2 / 3})
        self.assertEqual(report["added"], {"rows": 2, "right": 1, "notDecidable": 0, "wrong": 1,
                                           "precision": 0.5})
        self.assertEqual(report["lost"]["rows"], 1)
        self.assertEqual(report["unqualified"],
                         {"sites": 3, "before": 0, "after": 1, "missed": 2})
        self.assertEqual([(w["line"], w["bound"], w["expected"]) for w in wrong],
                         [(3, "N.B", ["N.A"])])

    def test_two_calls_on_one_line_need_two_rows(self):
        refs = [record(2, "Own", "N.A"), record(2, "Own", "N.A")]
        report, _, _ = own_member_calls.compare(refs, {"edges": []}, {"edges": [edge(2, "Own", "N.A")]})
        self.assertEqual(report["unqualified"]["missed"], 1)

    def test_a_file_outside_the_loaded_units_is_not_judged(self):
        units = [{"status": "failed", "files": ["A.cs"]}, {"status": "ok", "files": ["B.cs"]}]
        report, wrong, _ = own_member_calls.compare(REFS, BEFORE, AFTER, units)
        self.assertEqual(report["added"]["rows"], 0)
        self.assertEqual(wrong, [])

    def test_an_enum_member_matches_its_enum(self):
        refs = [record(1, "Red", "N.Color.Red", shape="access", targetKind="enum-member")]
        report, _, _ = own_member_calls.compare(refs, {"edges": []}, {"edges": [edge(1, "Red", "N.Color")]})
        self.assertEqual(report["added"]["wrong"], 0)


def site(line, char, member="Total", owner="N.Box<T>.A", shape="identifier", signature=""):
    return {"file": "A.cs", "shape": shape, "span": {"startLine": line},
            "name": {"line": line, "char": char},
            "target": {"type": owner, "member": member, "overloadSignature": signature}}


def role(line, char, name="read"):
    return {"file": "A.cs", "line": line, "char": char, "role": name}


def judge(sites, names, rows, refs=()):
    graph = {"defs": [{"id": "N.Box+A"}],
             "edges": [edge(line, member, "N.Box+A") for line, member in rows]}
    return own_member_calls.compare(
        [record(1, "Load", None, shape="access"), *refs], {"edges": []}, graph,
        facts={"occurrences": {"sites": sites}}, names=names)


def figures(report):
    return tuple(report["added"][k] for k in ("right", "notDecidable", "wrong"))


class OccurrenceTests(unittest.TestCase):
    def test_one_record_proves_one_row(self):
        # M(); External.M();
        external = record(2, "Own", None, shape="access")
        after = {"edges": [edge(2, "Own", "N.A"), edge(2, "Own", "N.A")]}
        report, rows, _ = own_member_calls.compare(
            [record(2, "Own", "N.A"), external], {"edges": []}, after)
        self.assertEqual(figures(report), (1, 1, 0))
        self.assertEqual([(r["notDecidable"], r["expected"]) for r in rows],
                         [(1, ["N.A", "external"])])

        call = site(2, 0, "Own", shape="invocation", signature="()")
        other = site(2, 15, "Own", owner="Lib.External", shape="access", signature="()")
        report, _, _ = judge([call, other], [], [(2, "Own"), (2, "Own")])
        self.assertEqual(figures(report), (1, 0, 1))

    def test_a_row_beside_a_write_is_not_decidable(self):
        # Consume(Total); Total = 1;
        sites, names = [site(2, 8), site(2, 16)], [role(2, 8), role(2, 16, "written")]
        for rows in ([(2, "Total")], [(2, "Total")] * 2):
            report, _, _ = judge(sites, names, rows)
            self.assertEqual(figures(report), (0, len(rows), 0))

    def test_a_row_beside_a_second_receiver_is_not_decidable(self):
        sites = [site(2, 8), site(2, 20, shape="access")]
        report, _, _ = judge(sites, [role(2, 8)], [(2, "Total")])
        self.assertEqual(figures(report), (0, 1, 0))
        refs = [record(2, "Own", "N.A"), record(2, "Own", "N.A", shape="access")]
        report, _, _ = own_member_calls.compare(
            refs, {"edges": []}, {"edges": [edge(2, "Own", "N.A")]})
        self.assertEqual(figures(report), (0, 1, 0))

    def test_every_occurrence_of_a_repeated_read_proves_a_row(self):
        report, _, _ = judge([site(2, 8), site(2, 16)], [role(2, 8), role(2, 16)],
                             [(2, "Total")] * 3)
        self.assertEqual(figures(report), (2, 0, 1))
        self.assertEqual(report["names"]["reads"], {"sites": 2, "before": 0, "after": 2})

    def test_only_a_read_by_the_syntax_tree_is_a_read(self):
        for names in ([role(2, 8, "written")], [role(2, 8, "nameof")], [role(2, 8, "event")],
                      [role(2, 8, "selector")], [], [role(2, 8), role(2, 8, "written")]):
            report, _, _ = judge([site(2, 8)], names, [(2, "Total")])
            self.assertEqual(figures(report), (0, 0, 1), names)
            self.assertEqual(report["names"]["reads"]["sites"], 0)
        report, _, _ = judge([site(2, 8)], [role(2, 8, "written")], [(2, "Total")])
        self.assertEqual(report["names"]["addedOnWrites"], 1)

    def test_candidates_prove_an_owner_only_when_they_agree(self):
        def call(*owners):
            found = site(2, 8, "Own", shape="invocation")
            return {**found, "target": None, "candidates": [
                {"type": o, "member": "Own", "overloadSignature": "()"} for o in owners]}
        report, _, _ = judge([call("N.Box<T>.A", "N.Box<T>.A")], [], [(2, "Own")])
        self.assertEqual(figures(report), (1, 0, 0))
        report, _, _ = judge([call("N.Box<T>.A", "N.B")], [], [(2, "Own")])
        self.assertEqual(figures(report), (0, 1, 0))
        for others, expected in ((["N.A"], (1, 0, 0)), (["N.A", "N.B"], (0, 1, 0))):
            refs = [record(2, "Own", o, ambiguous=True) for o in others]
            report, _, _ = own_member_calls.compare(
                refs, {"edges": []}, {"edges": [edge(2, "Own", "N.A")]})
            self.assertEqual(figures(report), expected)

    def test_a_method_group_is_no_read(self):
        report, _, _ = judge([site(2, 8, signature="()")], [], [(2, "Total")])
        self.assertEqual(figures(report), (0, 0, 1))

    def test_a_name_of_two_projects_counts_once_and_an_unbound_one_never(self):
        unbound = {**site(4, 15), "target": None}
        outside = site(5, 1, owner="Other.A")
        report, _, _ = judge([site(2, 20), site(2, 20), unbound, outside],
                             [role(2, 20), role(4, 15), role(5, 1)], [])
        self.assertEqual(report["names"]["reads"]["sites"], 1)

    def test_name_records_of_refs_judge_reads_without_facts(self):
        refs = [*REFS, record(7, "Total", "N.A", shape="name")]
        after = {"edges": [edge(7, "Total", "N.A")]}
        report, _, differ = own_member_calls.compare(refs, {"edges": []}, after)
        self.assertEqual(report["unqualifiedReads"],
                         {"sites": 1, "before": 0, "after": 1, "missed": 0})
        self.assertEqual((report["added"]["wrong"], differ), (0, []))

    def test_facts_judge_without_name_records_and_both_ways_are_compared(self):
        refs = [record(n, "Total", "N.Box+A", shape="name") for n in (2, 7)]
        report, rows, differ = judge([site(2, 20), site(3, 20)], [role(2, 20), role(3, 20)],
                                     [(n, "Total") for n in (2, 3, 7, 8)], refs)
        self.assertEqual([r["line"] for r in rows], [7, 8])
        self.assertEqual(report["methods"],
                         {"both": 1, "neither": 1, "onlyRefs": 1, "onlyFacts": 1})
        self.assertEqual([(d["line"], d["recordedBy"]) for d in differ],
                         [(3, "facts"), (7, "refs")])


if __name__ == "__main__":
    unittest.main()
