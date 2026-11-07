"""Require real Linux execution of the native filename regression matrix."""

import platform
import re
import subprocess
import sys

EXPECTED = {
    "non_utf8_paths_ac_1_native_ignore_names_are_exact",
    "matrix::non_utf8_paths_ac_2_native_map_keeps_collisions_separate",
    "matrix::non_utf8_paths_ac_3_native_queries_open_actual_sources",
    "matrix::non_utf8_paths_ac_4_native_changes_use_exact_baselines",
    "matrix::non_utf8_paths_ac_5_native_publications_are_versioned",
    "matrix::non_utf8_paths_ac_7_native_export_refuses_before_writes",
    "matrix::non_utf8_paths_ac_8_native_answers_render_bytes_explicitly",
}


def main():
    if platform.system() != "Linux":
        sys.exit("native filename evidence requires Linux")
    command = ["cargo", "test", "--locked", "--test", "non_utf8_paths", "--", "--nocapture"]
    result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    print(result.stdout, end="")
    rows = dict(re.findall(r"^test (\S+) \.\.\. (ok|FAILED|ignored)(?:,.*)?$", result.stdout, re.MULTILINE))
    passed = sum(rows.get(name) == "ok" for name in EXPECTED)
    skipped = sum(rows.get(name) == "ignored" for name in EXPECTED)
    missing = EXPECTED - rows.keys()
    print(f"native filenames: expected={len(EXPECTED)} passed={passed} skipped={skipped} missing={len(missing)}")
    if result.returncode or not EXPECTED or passed != len(EXPECTED) or skipped or missing:
        sys.exit(1)


if __name__ == "__main__":
    main()
