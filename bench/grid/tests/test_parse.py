import json
import unittest
from pathlib import Path

from grid import parse

FX = Path(__file__).with_name("fixtures")


def recorded(arm, name):
    d = json.loads((FX / arm / name).read_text(encoding="utf-8"))
    return [(d["tool"], t) for t in d["texts"]]


class CliParserTests(unittest.TestCase):
    def test_rg_line_rows_reach_and_prefix_stripped(self):
        text = "bench/corpora/csharp/src/A.cs:3:class A\nbench/corpora/csharp/src/B.cs:9:A a;\n"
        self.assertEqual(parse.rg("references", text), ({"src/A.cs", "src/B.cs"}, 2, True))

    def test_rg_file_list_does_not_reach(self):
        self.assertEqual(parse.rg("e2e-retrieval", "bench/corpora/csharp/src/A.cs\n"), ({"src/A.cs"}, 1, False))

    def test_rg_impact_chain_reads_the_fourth_part(self):
        text = "x\n----\ny\n----\nz\n----\nbench/corpora/csharp/src/C.cs\nbench/corpora/csharp/src/D.cs\n"
        self.assertEqual(parse.rg("impact", text), ({"src/C.cs", "src/D.cs"}, 2, False))

    def test_rg_impact_chain_with_wrong_part_count_is_an_error(self):
        with self.assertRaises(ValueError):
            parse.rg("impact", "a\n----\nb\n")

    def test_astgrep_hits(self):
        text = "error[ref]: \n  ┌─ bench/corpora/csharp/src/A.cs:4:5\n  ┌─ bench/corpora/csharp/src/B.cs:1:1\n"
        self.assertEqual(parse.astgrep("references", text), ({"src/A.cs", "src/B.cs"}, 2, True))

    def test_devscout_refs_json(self):
        d = {"sites": [{"file": "src/A.cs"}], "inbound": {"uses-type": {"rows": [
            {"file": "src/B.cs", "line": 3, "source": "A a;"}, {"file": "src/C.cs", "line": 0, "why": "x"}]}}}
        fs, rows, reach = parse.devscout("references", json.dumps(d))
        self.assertEqual((fs, rows, reach), ({"src/A.cs", "src/B.cs", "src/C.cs"}, 2, False))

    def test_devscout_impact_json_counts_seed_files(self):
        d = {"seedFiles": ["src/S.cs"], "rows": [{"file": "src/A.cs"}, {"file": "src/B.cs"}]}
        self.assertEqual(parse.devscout("impact", json.dumps(d)), ({"src/S.cs", "src/A.cs", "src/B.cs"}, 3, False))

    def test_devscout_find_text_rows(self):
        text = "src/A.cs:12  class A  (inbound 4)\nsrc/B.cs: file match\n"
        self.assertEqual(parse.devscout("locate", text), ({"src/A.cs", "src/B.cs"}, 2, False))


class McpParserTests(unittest.TestCase):
    def test_serena_references_recorded(self):
        fs, rows, reach = parse.serena("references", recorded("serena", "01-find_referencing_symbols.json"))
        self.assertIn("src/App/ApiClient.cs", fs)
        self.assertIn("tests/App.Tests/WorkerTests.cs", fs)
        self.assertEqual(len(fs), 8)
        self.assertGreaterEqual(rows, len(fs))
        self.assertFalse(reach)

    def test_serena_pattern_search_recorded(self):
        fs, rows, reach = parse.serena("locate", recorded("serena", "03-search_for_pattern.json"))
        self.assertEqual((fs, rows, reach), ({"src/Domain/Ledger.cs"}, 3, False))

    def test_serena_find_symbol_recorded(self):
        fs, rows, _ = parse.serena("locate", recorded("serena", "00-find_symbol.json"))
        self.assertEqual(fs, {"src/Domain/Order.cs", "src/Domain/Order.Validation.cs"})

    def test_serena_error_text_yields_nothing(self):
        self.assertEqual(parse.serena("locate", [("search_for_pattern", "Error executing tool")]), (set(), 0, False))

    def test_codeindex_recorded_rows_reach(self):
        fs, rows, reach = parse.codeindex("references", recorded("codeindex", "00-search_code_advanced.json"))
        self.assertIn("src/Domain/Order.cs", fs)
        self.assertTrue(all(not f.startswith("./") for f in fs))
        self.assertTrue(reach)
        self.assertGreater(rows, 0)

    def test_codeindex_empty_result_does_not_reach(self):
        self.assertEqual(parse.codeindex("locate", [("search_code_advanced", '{"results": []}')]), (set(), 0, False))

    def test_vector_locations(self):
        text = ("Found 2 results for query: \"x\" in codebase '<root>'\n\n"
                "1. Code snippet (csharp) [csharp]\n   Location: src/A.cs:10-20\n   Rank: 1\n   Context: \n```csharp\nclass A {}\n```\n\n"
                "2. Code snippet (csharp) [csharp]\n   Location: src/B.cs:1-5\n   Rank: 2\n   Context: \n```csharp\nB\n```\n")
        self.assertEqual(parse.vector("locate", [("search_code", text)]), ({"src/A.cs", "src/B.cs"}, 2, True))

    def test_repomap_recorded(self):
        m = json.loads((FX / "repomap" / "order.json").read_text(encoding="utf-8"))["map"]
        fs, rows, reach = parse.repomap("references", m)
        self.assertIn("src/App/ApiClient.cs", fs)
        self.assertIn("Fixture.sln", fs)
        self.assertFalse(any(f.startswith(("⋮", "│")) or f.endswith(":") for f in fs))
        self.assertEqual(rows, len(fs))
        self.assertFalse(reach)


if __name__ == "__main__":
    unittest.main()
