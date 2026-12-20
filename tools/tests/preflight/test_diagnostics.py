from collections import Counter
import copy
import json
from pathlib import Path
import shutil
from unittest.mock import patch

from support import RepositoryTest, stream, warning
from preflight_diagnostics import Normalizer, read_run, compare
from preflight_input import Refusal


class DiagnosticTests(RepositoryTest):
    def setUp(self):
        super().setUp()
        self.rust_fixture("pub fn first(x: u32) -> u32 { x as u32 }\npub fn second(x: u32) -> u32 { x as u32 }\n")
        self.base_tree = self.root / "base"
        shutil.copytree(self.repo, self.base_tree, ignore=shutil.ignore_patterns(".git"))

    def normalized(self, root, *names):
        normalizer = Normalizer(root)
        return [normalizer.occurrence(warning(root, name)) for name in names]

    def test_root_version_bump_preserves_only_matching_occurrences(self):
        manifest = self.repo / "Cargo.toml"
        manifest.write_text(manifest.read_text().replace('version="0.1.0"', 'version="0.2.0"'))
        base = self.normalized(self.base_tree, "first")
        same = self.normalized(self.repo, "first")
        other_target = warning(self.repo)
        other_target["target"]["name"] = "other"

        with patch("builtins.print") as output:
            self.assertEqual(compare(base, same), 0)
            output.assert_called_with("identified diagnostics: base=1 candidate=1 new=0")
            for case, candidate in (
                ("same-count replacement", self.normalized(self.repo, "second")),
                ("extra duplicate", same + same),
                ("different target", [Normalizer(self.repo).occurrence(other_target)]),
            ):
                with self.subTest(case=case):
                    output.reset_mock()
                    self.assertEqual(compare(base, candidate), 1)
                    output.assert_called_with(f"identified diagnostics: base=1 candidate={len(candidate)} new=1")

    def test_invalid_root_version_refuses_on_each_side(self):
        for root in (self.base_tree, self.repo):
            manifest = root / "Cargo.toml"
            original = manifest.read_text()
            for invalid in ("", "version=1", 'version="0.1.0'):
                with self.subTest(root=root.name, version=invalid):
                    manifest.write_text(original.replace('version="0.1.0"', invalid))
                    with self.assertRaisesRegex(Refusal, "diagnostic target"):
                        Normalizer(root).occurrence(warning(root))

    def test_nested_package_version_remains_part_of_mapped_identity(self):
        occurrences = []
        for root, version in ((self.base_tree, "0.1.0"), (self.repo, "0.2.0")):
            manifest = root / "nested/Cargo.toml"
            source = root / "nested/src/lib.rs"
            source.parent.mkdir(parents=True)
            source.write_bytes((root / "src/lib.rs").read_bytes())
            manifest.write_text(f'[package]\nname="widget"\nversion="{version}"\n')
            message = warning(root, source="nested/src/lib.rs")
            message["manifest_path"] = str(manifest)
            occurrences.append(Normalizer(root, {"nested/Cargo.toml": "Cargo.toml"}).occurrence(message))
        base, candidate = occurrences
        with patch("builtins.print") as output:
            self.assertEqual(compare([base], [candidate]), 1)
            output.assert_called_with("identified diagnostics: base=1 candidate=1 new=1")

    def test_same_lint_same_file_replacement_with_falling_total_fails(self):
        with patch("builtins.print"):
            self.assertEqual(compare(self.normalized(self.base_tree, "first", "first"),
                                     self.normalized(self.repo, "second")), 1)

    def test_line_shift_removal_multiplicity_and_target_separation(self):
        self.write("src/lib.rs", "\n\n" + (self.repo / "src/lib.rs").read_text())
        with patch("builtins.print"):
            self.assertEqual(compare(self.normalized(self.base_tree, "first", "first"),
                                     self.normalized(self.repo, "first")), 0)
            self.assertEqual(compare(self.normalized(self.base_tree, "first"),
                                     self.normalized(self.repo, "first", "first")), 1)
            message = warning(self.repo)
            message["target"]["kind"] = ["test"]
            changed = Normalizer(self.repo).occurrence(message)
            self.assertEqual(compare(self.normalized(self.base_tree, "first"), [changed]), 1)

    def test_renames_preserve_source_identity_with_whitespace(self):
        name = "src/renamed \tline\nmodule.rs"
        self.git("mv", "src/lib.rs", name)
        record = warning(self.repo, source=name)
        base = Normalizer(self.base_tree, {"src/lib.rs": name}).occurrence(warning(self.base_tree))
        head = Normalizer(self.repo).occurrence(record)
        with patch("builtins.print"):
            self.assertEqual(compare([base], [head]), 0)

    def test_every_primary_span_and_changed_anchor_matter(self):
        old = warning(self.base_tree)
        current = warning(self.repo)
        current["message"]["spans"].extend(warning(self.repo, "second")["message"]["spans"])
        with patch("builtins.print"):
            self.assertEqual(compare([Normalizer(self.base_tree).occurrence(old)],
                                     [Normalizer(self.repo).occurrence(current)]), 1)

    def test_incomplete_failed_malformed_and_post_trailer_streams_refuse(self):
        good = stream(warning(self.repo))
        invalid = [b"", b"not json\n", b"[]\n", good + good, good + b"{}\n",
                   stream({"reason": "unknown"}), b'{"reason":"build-finished","success":false}\n',
                   stream({"reason": "compiler-message", "message": {"level": "error"}})]
        for value in invalid:
            with self.subTest(value=value), self.assertRaises(Refusal):
                read_run(value, "fixture")
        self.assertEqual(len(read_run(good, "fixture")), 1)

    def test_invalid_foreign_or_macro_only_spans_refuse(self):
        for change in ({"byte_end": 999999}, {"file_name": "/outside.rs"}, {"expansion": {"macro_decl_name": "generated!"}}):
            record = warning(self.repo)
            record["message"]["spans"][0].update(change)
            with self.subTest(change=change), self.assertRaises(Refusal):
                Normalizer(self.repo).occurrence(record)

    def test_real_compiler_substitution_and_line_movement(self):
        result = self.compiler()
        self.assertEqual(result.returncode, 0, result.stderr)
        base_records = read_run(result.stdout, "real base")
        base = [Normalizer(self.repo).occurrence(r) for r in base_records]
        self.assertTrue(any(r["message"]["code"]["code"] == "clippy::unnecessary_cast" for r in base_records))
        self.write("src/lib.rs", "\n\n" + (self.repo / "src/lib.rs").read_text())
        shifted = self.compiler()
        with patch("builtins.print"):
            self.assertEqual(compare(base, [Normalizer(self.repo).occurrence(r) for r in read_run(shifted.stdout, "shifted")]), 0)
        self.write("src/lib.rs", "pub fn first(x:u32)->u32{x}\npub fn replacement(x:u32)->u32{x as u32}\n")
        changed = self.compiler()
        with patch("builtins.print"):
            self.assertEqual(compare(base, [Normalizer(self.repo).occurrence(r) for r in read_run(changed.stdout, "changed")]), 1)

    def test_real_duplicate_load_normalizer_and_replacement(self):
        self.write("src/shared.rs", "pub fn value() -> u32 { 1 }\n")
        self.write("src/lib.rs", '#[path="shared.rs"]\nmod first;\n#[path="shared.rs"]\nmod second;\n')
        result = self.compiler()
        self.assertEqual(result.returncode, 0, result.stderr)
        records = [r for r in read_run(result.stdout, "duplicate") if r["message"]["code"]["code"] == "clippy::duplicate_mod"]
        self.assertEqual(len(records), 1)
        old = Normalizer(self.repo).occurrence(records[0])
        self.write("src/lib.rs", '#[path="shared.rs"]\nmod first;\n#[path="shared.rs"]\nmod replacement;\n')
        result = self.compiler()
        records = [r for r in read_run(result.stdout, "replacement") if r["message"]["code"]["code"] == "clippy::duplicate_mod"]
        with patch("builtins.print"):
            self.assertEqual(compare([old], [Normalizer(self.repo).occurrence(records[0])]), 1)
        records[0]["message"]["message"] = "unrecognized duplicate template"
        with self.assertRaisesRegex(Refusal, "template"):
            Normalizer(self.repo).occurrence(records[0])


if __name__ == "__main__":
    import unittest
    unittest.main()
