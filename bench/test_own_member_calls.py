import json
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
        self.assertEqual((report["addedRows"], report["lost"]["rows"], wrong), (2, 1, []))
        self.assertEqual(report["unqualified"],
                         {"sites": 3, "before": 0, "after": 1, "missed": 2})

    def test_two_calls_on_one_line_need_two_rows(self):
        refs = [record(2, "Own", "N.A"), record(2, "Own", "N.A")]
        report, _, _ = own_member_calls.compare(refs, {"edges": []}, {"edges": [edge(2, "Own", "N.A")]})
        self.assertEqual(report["unqualified"]["missed"], 1)

    def test_a_file_outside_the_loaded_units_is_not_judged(self):
        units = [{"status": "failed", "files": ["A.cs"]}, {"status": "ok", "files": ["B.cs"]}]
        report, _, _ = own_member_calls.compare(REFS, BEFORE, AFTER, units)
        self.assertEqual(report["addedRows"], 0)

    def test_an_enum_member_matches_its_enum(self):
        refs = [record(1, "Red", "N.Color.Red", shape="access", targetKind="enum-member")]
        report, _, _ = own_member_calls.compare(refs, {"edges": []}, {"edges": [edge(1, "Red", "N.Color")]})
        self.assertEqual(report["precise"]["after"]["wrong"], 0)

    def test_name_records_count_the_reads(self):
        refs = [*REFS, record(7, "Total", "N.A", shape="name")]
        after = {"edges": [edge(7, "Total", "N.A")]}
        report, _, _ = own_member_calls.compare(refs, {"edges": []}, after)
        self.assertEqual(report["unqualifiedReads"],
                         {"sites": 1, "before": 0, "after": 1, "missed": 0})


OWNER = "N.Box+A"


def site(line, char, member="Total", owner="N.Box<T>.A", shape="identifier", signature="",
         start=None):
    return {"file": "A.cs", "shape": shape,
            "span": {"startLine": line, "startChar": char if start is None else start},
            "resolution": "confirmed",
            "name": {"line": line, "char": char},
            "target": bound(owner, member, signature)}


def bound(owner, member, signature="", assembly="App"):
    return {"assembly": assembly, "type": owner, "member": member,
            "overloadSignature": signature}


def declared(owner, file="T.cs", assembly="App", **method):
    return {"assembly": assembly, "type": owner, "file": file, **method}


def call(line, char, **extra):
    return site(line, char, "Own", shape="invocation", signature="()", **extra)


def role(line, char, name="read"):
    return {"file": "A.cs", "line": line, "char": char, "role": name}


SYMBOLS = [declared("N.Box<T>.A"), declared("N.Other", "O.cs")]


def judge(sites, names, rows, refs=(), before=(), symbols=SYMBOLS, units=None):
    """`rows` are (line, char, member[, step]) of the later graph, `before` (line, member)."""
    rows = [(*row, STEPS[row[2]])[:4] for row in rows]
    graph = {"defs": [{"id": OWNER}, {"id": "N.Other"}],
             "edges": [edge(line, member, OWNER) for line, _, member, _ in rows]}
    edges = [{"file": "A.cs", "line": line, "to": OWNER, "to_file": "T.cs", "member": member,
              "tier": "precise", "step": step, "at": [[line, char]],
              "to_arity": 0 if step in STEPS.values() else None}
             for line, char, member, step in rows]
    old = {"edges": [edge(line, member, OWNER) for line, member in before]}
    return own_member_calls.compare(
        [record(1, "Load", None, shape="access"), *refs], old, graph, units,
        facts={"symbols": symbols, "occurrences": {"sites": sites}}, names=names, edges=edges)


STEPS = {"Own": "own-member-call", "Total": "own-member-read"}
ACCESS = "typed-receiver"


def figures(report, part="added"):
    return tuple(report[part][k] for k in ("right", "notDecidable", "wrong"))


class PositionTests(unittest.TestCase):
    def test_a_second_receiver_of_another_owner_hides_no_wrong_row(self):
        # Own(); External.Own();   and   Own(); other.Own();
        for owner in ("Lib.External", "N.Other"):
            sites = [call(2, 0), site(2, 15, "Own", owner, "access", "()", start=6)]
            for rows, expected in (([(2, 6, "Own")], (0, 0, 1)), ([(2, 0, "Own")], (1, 0, 0)),
                                   ([(2, 0, "Own"), (2, 6, "Own")], (1, 0, 1))):
                refs = [record(2, "Own", OWNER)]
                report, not_right, _ = judge(sites, [], rows, refs)
                self.assertEqual(figures(report), expected)
                self.assertEqual(figures(report, "addedByRecords"), expected)
                self.assertEqual([(e["at"], v) for e, v, _ in not_right],
                                 [([[2, 6]], "wrong")] * expected[2])

    def test_a_row_on_a_write_is_wrong_when_the_read_is_missing(self):
        # Consume(Total); Total = 1;
        sites, names = [site(2, 8), site(2, 16)], [role(2, 8), role(2, 16, "written")]
        refs = [record(2, "Total", OWNER, shape="name")]
        for rows, expected in (([(2, 16, "Total")], (0, 0, 1)), ([(2, 8, "Total")], (1, 0, 0)),
                               ([(2, 8, "Total"), (2, 16, "Total")], (1, 0, 1))):
            report, _, shared = judge(sites, names, rows, refs)
            self.assertEqual(figures(report), expected)
            self.assertEqual(figures(report, "addedByRecords"), expected)
            self.assertEqual(report["names"]["addedOnWrites"], expected[2])
            self.assertEqual((report["added"]["sharedLine"], len(shared)), (len(rows),) * 2)

    def test_a_wrong_row_keeps_the_use_that_its_step_names(self):
        for step, expected in (("own-member-call", ((0, 0, 1), (0, 0, 0))),
                               ("own-member-read", ((0, 0, 0), (0, 0, 1)))):
            report, _, _ = judge([], [], [(2, 0, "Own", step)])
            self.assertEqual((figures(report, "calls"), figures(report, "reads")), expected)

    def test_an_access_is_found_where_its_receiver_starts(self):
        # Use(Total, other.Total);
        sites = [site(2, 4), site(2, 17, shape="access", start=11)]
        access = (2, 11, "Total", ACCESS)
        report, _, shared = judge(sites, [role(2, 4)], [(2, 4, "Total"), access])
        self.assertEqual((figures(report), len(shared)), ((2, 0, 0), 2))
        # The base graph had the row of the access, so the bare read is the new one.
        for rows in ([(2, 4, "Total"), access], [access, (2, 4, "Total")]):
            report, _, shared = judge(sites, [role(2, 4)], rows, before=[(2, "Total")])
            self.assertEqual([e["at"] for e, *_ in shared], [[[2, 4]]])
            self.assertEqual((figures(report, "reads"), figures(report, "calls")),
                             ((1, 0, 0), (0, 0, 0)))

    def test_an_access_never_proves_the_bare_name_at_its_start(self):
        # C F(C Total) => Total.Total;
        sites = [site(2, 22, shape="access", start=16)]
        for step, expected in ((STEPS["Total"], (0, 0, 1)), (ACCESS, (1, 0, 0))):
            report, _, _ = judge(sites, [role(2, 16)], [(2, 16, "Total", step)])
            self.assertEqual(figures(report), expected)
        # A bare name proves no access either, nor a call a read.
        for name, step in ((site(2, 0), ACCESS), (call(2, 0), STEPS["Total"])):
            member = name["target"]["member"]
            report, _, _ = judge([name], [role(2, 0)], [(2, 0, member, step)])
            self.assertEqual(figures(report), (0, 0, 1))

    def test_the_owner_is_one_declaration(self):
        types = {"file": declared("N.Box<T>.A", "Other.cs"),
                 "type parameters": declared("N.Box<T>.A<U>"),
                 "assembly": declared("N.Box<T>.A", assembly="Lib")}
        for label, symbol in types.items():
            report, _, _ = judge([call(2, 0)], [], [(2, 0, "Own")], symbols=[symbol])
            self.assertEqual(figures(report), (0, 0, 1), label)
        # A.cs of one type and A<U> beside it are told apart by the count.
        both = [*SYMBOLS, types["type parameters"]]
        for owner, expected in (("N.Box<T>.A", (1, 0, 0)), ("N.Box<T>.A<U>", (0, 0, 1))):
            report, _, _ = judge([call(2, 0, owner=owner)], [], [(2, 0, "Own")], symbols=both)
            self.assertEqual(figures(report), expected)
        # Box.A and Box<T>.A have one id, one file and one count.
        report, _, _ = judge([call(2, 0)], [], [(2, 0, "Own")],
                             symbols=[*SYMBOLS, declared("N.Box.A")])
        self.assertEqual(figures(report), (0, 1, 0))

    def test_a_partial_type_is_right_with_any_of_its_files(self):
        # The row names T.cs. The member stands in another part.
        parts = [declared("N.Box<T>.A", file) for file in ("T.cs", "T.Members.cs")]
        for symbols, expected in ((parts, (1, 0, 0)), (parts[1:], (0, 0, 1))):
            report, _, _ = judge([call(2, 0)], [], [(2, 0, "Own")], symbols=symbols)
            self.assertEqual(figures(report), expected)

    def test_the_type_parameters_of_the_last_name_count(self):
        for name, expected in (("N.A", 0), ("N.A<T>", 1), ("N.A<T>.B", 0), ("N.A<T>.B<U, V>", 2),
                               ("N.A<B<X, Y>, Z>", 2)):
            self.assertEqual(own_member_calls.arity_of(name), expected, name)

    def test_one_occurrence_proves_one_row(self):
        report, _, _ = judge([call(2, 0)], [], [(2, 0, "Own"), (2, 0, "Own")])
        self.assertEqual(figures(report), (1, 0, 1))
        # Next.Next: two names of one owner that begin at one position.
        sites = [site(2, 0), site(2, 6, shape="access", start=0)]
        report, _, _ = judge(sites, [role(2, 0)], [(2, 0, "Total"), (2, 0, "Total", ACCESS)])
        self.assertEqual(figures(report), (2, 0, 0))

    def test_a_linked_file_needs_one_answer_in_every_project(self):
        def in_project(name, **extra):
            return {**call(2, 0), "target": bound("N.Box<T>.A", "Own", "()", name), **extra}
        linked = [declared("N.Box<T>.A", assembly=name) for name in ("App", "Lib")]
        apart = [linked[0], declared("N.Box<T>.A", "Other.cs", "Lib")]
        nothing = in_project("Lib", target=None, resolution="unresolved", candidates=[])
        no_member = in_project("Lib", target={"assembly": "Lib", "type": "N.Own"})
        for label, second, symbols, expected in (
                ("one declaration", in_project("Lib"), linked, (1, 0, 0)),
                ("another file", in_project("Lib"), apart, (0, 1, 0)),
                ("no binding", nothing, linked, (0, 1, 0)),
                ("a type of that name", no_member, linked, (0, 1, 0))):
            for sites in ([in_project("App"), second], [second, in_project("App")]):
                report, _, _ = judge(sites, [], [(2, 0, "Own")], symbols=symbols)
                self.assertEqual(figures(report), expected, label)

    def test_a_project_without_an_answer_takes_away_the_proof(self):
        # int X = 2; under #if OTHER hides the field in one of two projects.
        # The tool writes no occurrence for a local variable.
        def unit(name, files=("A.cs",)):
            return {"status": "ok", "path": name, "tfm": "net9.0", "files": list(files)}
        found = {**site(2, 8), "compilation": {"identity": {
            "projectPath": "App", "effectiveTfm": "net9.0"}}}
        for units, expected in (([unit("App")], (1, 0, 0)),
                                ([unit("App"), unit("Lib", ["B.cs"])], (1, 0, 0)),
                                ([unit("App"), unit("Lib")], (0, 1, 0))):
            report, _, _ = judge([found], [role(2, 8)], [(2, 8, "Total")], units=units)
            self.assertEqual(figures(report), expected)
        # Without the units, another name of the file shows the second project.
        other = {**site(5, 0), "compilation": {"identity": {
            "projectPath": "Lib", "effectiveTfm": "net9.0"}}}
        report, _, _ = judge([found, other], [role(2, 8)], [(2, 8, "Total")])
        self.assertEqual(figures(report), (0, 1, 0))

    def test_a_method_that_the_type_does_not_declare_is_no_proof(self):
        # void Own(int i) {} void F() { void Own() {} Own(); }
        # The tool names a local function like a method of the type.
        own = declared("N.Box<T>.A", member="Own", genericArity=0, overloadSignature="(int)")
        for signature, expected in (("(int)", (1, 0, 0)), ("()", (0, 1, 0))):
            found = call(2, 0)
            found["target"]["overloadSignature"] = signature
            report, _, _ = judge([found], [], [(2, 0, "Own")], symbols=[own])
            self.assertEqual(figures(report), expected)

    def test_a_name_that_the_compiler_cannot_resolve_decides_nothing(self):
        for found, names in ((call(2, 0), []), (site(2, 0), []), (site(2, 0), [role(2, 0)])):
            member = found["target"]["member"]
            sites = [{**found, "target": None, "resolution": "unresolved", "candidates": []}]
            report, _, _ = judge(sites, names, [(2, 0, member)])
            self.assertEqual(figures(report), (0, 1, 0))
            self.assertEqual(report["names"]["reads"]["sites"], 0)
            # It says nothing about another position.
            report, _, _ = judge(sites, names, [(2, 9, member)])
            self.assertEqual(figures(report), (0, 0, 1))
        # Total.Lost: the unresolved name shares its start with a resolved one.
        lost = {**site(2, 6, start=0, shape="access"), "target": None, "candidates": []}
        for sites in ([site(2, 0), lost], [lost, site(2, 0)]):
            report, _, _ = judge(sites, [role(2, 0)], [(2, 0, "Total")])
            self.assertEqual(figures(report), (1, 0, 0))

    def test_a_row_to_another_file_is_not_taken_for_the_old_row(self):
        # Both rows name N.Box+A on line 2. Only the one to Wrong.cs is new.
        old, new = edge(2, "Own", OWNER), edge(2, "Own", OWNER, to_file="Wrong.cs")
        listed = [{"file": "A.cs", "line": 2, "to": OWNER, "to_file": to_file, "member": "Own",
                   "tier": "precise", "step": step, "at": [[2, char]], "to_arity": None}
                  for to_file, char, step in (("T.cs", 0, STEPS["Own"]), ("Wrong.cs", 8, ACCESS))]
        for edges in (listed, listed[::-1]):
            report, not_right, _ = own_member_calls.compare(
                [record(1, "Load", None)], {"edges": [old]},
                {"defs": [{"id": OWNER}], "edges": [old, new]},
                facts={"symbols": SYMBOLS, "occurrences": {"sites": [call(2, 0)]}}, edges=edges)
            self.assertEqual(figures(report), (0, 0, 1))
            self.assertEqual([row["to_file"] for row, *_ in not_right], ["Wrong.cs"])

    def test_an_old_row_keeps_the_occurrence_that_proves_it(self):
        parts = [declared("N.Box<T>.A", file) for file in ("T.cs", "T.Members.cs")]
        old, new = edge(2, "Own", OWNER), edge(2, "Own", OWNER, to_file="T.Members.cs")
        listed = [{"file": "A.cs", "line": 2, "to": OWNER, "to_file": to_file, "member": "Own",
                   "tier": "precise", "step": STEPS["Own"], "at": [[2, 0]], "to_arity": 0}
                  for to_file in ("T.Members.cs", "T.cs")]
        report, _, _ = own_member_calls.compare(
            [record(1, "Load", None)], {"edges": [old]},
            {"defs": [{"id": OWNER}], "edges": [new, old]},
            facts={"symbols": parts, "occurrences": {"sites": [call(2, 0)]}}, edges=listed)
        self.assertEqual(figures(report), (0, 0, 1))

    def test_the_list_gives_the_verdict_of_each_check(self):
        _, not_right, _ = judge([call(2, 0)], [], [(2, 0, "Own"), (3, 0, "Own")])
        self.assertEqual([(row["line"], *verdicts) for row, *verdicts in not_right],
                         [(2, "right", "wrong"), (3, "wrong", "wrong")])
        self.assertEqual(json.loads(own_member_calls.listed(not_right[0]))["byRecords"], "wrong")
        self.assertEqual(json.loads(own_member_calls.listed(not_right[0]))["byPosition"], "right")

    def test_a_wrong_row_counts_as_new_first(self):
        sites = [call(2, 0)]
        report, _, _ = judge(sites, [], [(2, 0, "Own"), (2, 9, "Own")], before=[(2, "Own")])
        self.assertEqual(figures(report), (0, 0, 1))

    def test_only_a_read_by_the_syntax_tree_is_a_read(self):
        for names in ([role(2, 8, "written")], [role(2, 8, "nameof")], [role(2, 8, "event")],
                      [role(2, 8, "selector")], [], [role(2, 8), role(2, 8, "written")]):
            report, _, _ = judge([site(2, 8)], names, [(2, 8, "Total")])
            self.assertEqual(figures(report), (0, 0, 1), names)
            self.assertEqual(report["names"]["reads"]["sites"], 0)

    def test_a_method_group_is_no_read(self):
        report, _, _ = judge([site(2, 8, signature="()")], [], [(2, 8, "Total")])
        self.assertEqual(figures(report), (0, 0, 1))

    def test_a_candidate_is_no_proof(self):
        for owners, expected in ((["N.Box<T>.A"], (0, 1, 0)), (["N.Box<T>.A"] * 2, (0, 1, 0)),
                                 (["N.Box<T>.A", "N.Other"], (0, 1, 0)),
                                 (["N.Other"], (0, 0, 1))):
            found = {**call(2, 8), "target": None, "resolution": "inaccessible",
                     "candidates": [bound(o, "Own", "()") for o in owners]}
            report, _, _ = judge([found], [], [(2, 8, "Own")])
            self.assertEqual(figures(report), expected)
        # One project binds the name and another one that compiles the file does not.
        report, _, _ = judge([call(2, 8), {**found, "candidates": [bound("N.Box<T>.A", "Own")]}],
                             [], [(2, 8, "Own")])
        self.assertEqual(figures(report), (0, 1, 0))

    def test_a_name_of_two_projects_counts_once_and_an_unbound_one_never(self):
        unbound = {**site(4, 15), "target": None}
        outside = site(5, 1, owner="Other.A")
        report, _, _ = judge([site(2, 20), site(2, 20), unbound, outside],
                             [role(2, 20), role(4, 15), role(5, 1)], [])
        self.assertEqual(report["names"]["reads"]["sites"], 1)

    def test_a_right_row_without_a_record_is_not_right_by_records(self):
        ambiguous = [record(4, "Own", o, ambiguous=True) for o in (OWNER, "N.Other")]
        sites = [call(2, 0), call(3, 0), call(4, 0)]
        report, not_right, _ = judge(sites, [], [(n, 0, "Own") for n in (2, 3, 4)],
                                     [record(2, "Own", OWNER), *ambiguous])
        self.assertEqual(figures(report), (3, 0, 0))
        self.assertEqual(figures(report, "addedByRecords"), (1, 0, 2))
        self.assertEqual([e["line"] for e, *_ in not_right], [3, 4])

    def test_edges_of_another_graph_are_refused(self):
        with self.assertRaisesRegex(ValueError, "1 missing, 0 more"):
            own_member_calls.compare(
                REFS, BEFORE, {"defs": [], "edges": [edge(2, "Own", "N.A")]},
                facts={"symbols": [], "occurrences": {"sites": []}}, names=[], edges=[])


if __name__ == "__main__":
    unittest.main()
