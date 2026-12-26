import json
import tempfile
import unittest
from pathlib import Path

from grid import oracle


def rec(file, target, target_file, ambiguous=False, external=False):
    return {"file": file, "startLine": 1, "target": target, "targetFile": target_file,
            "ambiguous": ambiguous, "external": external}


RECORDS = [
    rec("a/Use1.cs", "N.Foo", "a/Foo.cs"),
    rec("a/Use2.cs", "N.Foo", "a/Foo.Part.cs"),
    rec("a/Foo.Part.cs", "N.Foo", "a/Foo.cs"),
    rec("a/Amb.cs", "N.Foo", "a/Foo.cs", ambiguous=True),
    rec("a/Ext.cs", "N.Foo", None, external=True),
    rec("a/Foo.cs", "N.Foo", "a/Foo.cs"),
    rec("b/Hop1.cs", "N.Seed", "b/Seed.cs"),
    rec("b/Hop1b.cs", "N.Seed", "b/Seed.cs"),
    rec("b/Hop2.cs", "N.Hop1", "b/Hop1.cs"),
    rec("b/Seed.cs", "N.Hop1", "b/Hop1.cs"),
    rec("b/Hop1b.cs", "N.Hop1", "b/Hop1.cs"),
    rec("b/AmbHop.cs", "N.Seed", "b/Seed.cs", ambiguous=True),
    rec("b/ExtHop.cs", "N.Hop1", "b/Hop1.cs", external=True),
]


class OracleTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.path = Path(self.tmp.name) / "refs.jsonl"
        self.path.write_text("".join(json.dumps(r) + "\n" for r in RECORDS))

    def tearDown(self):
        self.tmp.cleanup()

    def test_references_core_excludes_ambiguous_external_and_declaring_files(self):
        core, decl = oracle.references_core(RECORDS, "N.Foo", ["a/Foo.cs"])
        self.assertEqual(core, ["a/Use1.cs", "a/Use2.cs"])
        self.assertEqual(decl, ["a/Foo.Part.cs", "a/Foo.cs"])

    def test_bare_reads_stay_out_of_both_sets(self):
        reads = [{**rec("a/Read.cs", "N.Foo", "a/Foo.cs"), "shape": "name"},
                 {**rec("b/Read.cs", "N.Seed", "b/Seed.cs"), "shape": "name"}]
        self.assertEqual(oracle.references_core(RECORDS + reads, "N.Foo", ["a/Foo.cs"]),
                         oracle.references_core(RECORDS, "N.Foo", ["a/Foo.cs"]))
        self.assertEqual(oracle.impact_hops(RECORDS + reads, "b/Seed.cs"),
                         oracle.impact_hops(RECORDS, "b/Seed.cs"))

    def test_hop2_closure_excludes_seed_and_hop1(self):
        hop1, hop2 = oracle.impact_hops(RECORDS, "b/Seed.cs")
        self.assertEqual(hop1, ["b/Hop1.cs", "b/Hop1b.cs"])
        self.assertEqual(hop2, ["b/Hop2.cs"])

    def test_build_records_digest_pin_and_sets(self):
        out = oracle.build(self.path, {
            "R": {"kind": "references", "type_id": "N.Foo", "declaring": ["a/Foo.cs"]},
            "I": {"kind": "impact", "seed": "b/Seed.cs"}}, pin="abc", source_tree="def")
        self.assertEqual(out["input"]["sha256"], oracle.sha256_file(self.path))
        self.assertEqual(out["input"]["records"], len(RECORDS))
        self.assertEqual(out["pin"], "abc")
        self.assertEqual(out["sets"]["I"]["graded"], ["b/Hop1.cs", "b/Hop1b.cs", "b/Hop2.cs"])

    def test_unknown_type_id_is_refused(self):
        with self.assertRaises(oracle.OracleError):
            oracle.build(self.path, {"R": {"kind": "references", "type_id": "N.Nope"}}, "p", "s")

    def test_empty_references_core_is_refused(self):
        only_decl = [rec("a/Foo.cs", "N.Foo", "a/Foo.cs")]
        self.path.write_text(json.dumps(only_decl[0]) + "\n")
        with self.assertRaises(oracle.OracleError):
            oracle.build(self.path, {"R": {"kind": "references", "type_id": "N.Foo",
                                           "declaring": ["a/Foo.cs"]}}, "p", "s")

    def test_empty_impact_set_is_refused(self):
        with self.assertRaises(oracle.OracleError):
            oracle.build(self.path, {"I": {"kind": "impact", "seed": "b/Hop2.cs"}}, "p", "s")

    def test_ambiguous_only_type_counts_as_unknown(self):
        amb = [rec("a/Use.cs", "N.Only", "a/Only.cs", ambiguous=True)]
        with self.assertRaises(oracle.OracleError):
            oracle.references_core(amb, "N.Only", [])

    def test_kind_without_rule_is_refused(self):
        with self.assertRaises(oracle.OracleError):
            oracle.build(self.path, {"L": {"kind": "locate"}}, "p", "s")

    def test_malformed_line_is_an_error(self):
        self.path.write_text("{not json\n")
        with self.assertRaises(oracle.OracleError):
            list(oracle.read_records(self.path))


if __name__ == "__main__":
    unittest.main()
