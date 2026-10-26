#!/usr/bin/env python3
"""Verify the native portable and Unix integration case sets."""

import os
import re
import subprocess
import sys

COMPILER = set(['import_admits_and_two_imports_of_the_same_bytes_are_byte_identical', 'run_and_import_reach_the_same_outcome_for_the_same_candidate_bytes', 'run_without_capabilities_omits_the_flag_letting_the_engine_pick_its_own_default', 'run_with_explicit_capabilities_still_forwards_the_flag', 'every_identity_and_malformed_class_is_refused_with_its_stable_token_and_writes_nothing', 'run_refuses_a_crashing_engine_as_engine_killed_and_leaves_the_prior_artifact_untouched', 'run_refuses_a_slow_engine_as_engine_timeout_and_leaves_the_prior_artifact_untouched', 'run_refuses_an_engine_exceeding_the_output_cap_and_leaves_the_prior_artifact_untouched', 'run_refuses_no_located_engine_and_leaves_the_prior_artifact_untouched', 'import_refuses_a_candidate_truncated_at_an_arbitrary_byte_offset_and_leaves_the_prior_artifact_untouched', 'import_inside_a_git_checkout_admits_a_matching_source_snapshot_and_refuses_a_mismatched_one', 'status_reports_syntax_only_before_any_admission_and_coverage_after', 'status_reports_occurrence_coverage_admitted_with_occurrences', 'status_reports_occurrence_coverage_admitted_without_occurrences', 'status_reports_occurrence_coverage_requested_but_unavailable', 'map_and_refs_never_spawn_the_compiler_engine_even_when_one_is_configured', 'import_and_status_name_a_partial_compilation_instead_of_complete_coverage', 'every_counted_compilation_partial_is_tallied_by_reason_in_ascending_order', 'compilations_all_complete_keep_the_complete_coverage_line', 'uncounted_compilation_states_never_make_coverage_partial', 'incomplete_units_keep_their_wording_and_gain_the_compilation_tally', 'run_prints_the_partial_coverage_line_for_a_partial_candidate'])
UNIX_COMPILER = set(['run_and_import_reach_the_same_outcome_for_the_same_candidate_bytes', 'run_without_capabilities_omits_the_flag_letting_the_engine_pick_its_own_default', 'run_with_explicit_capabilities_still_forwards_the_flag', 'run_refuses_a_crashing_engine_as_engine_killed_and_leaves_the_prior_artifact_untouched', 'run_refuses_a_slow_engine_as_engine_timeout_and_leaves_the_prior_artifact_untouched', 'run_refuses_an_engine_exceeding_the_output_cap_and_leaves_the_prior_artifact_untouched', 'map_and_refs_never_spawn_the_compiler_engine_even_when_one_is_configured', 'run_prints_the_partial_coverage_line_for_a_partial_candidate'])
PRIVATE_INDEX = set(['fixture_cleanup_ac_2_raw_reader_retains_fixture_until_reaped', 'private_status_index_ac_1_a_query_refreshes_the_copy', 'private_status_index_ac_1_a_map_refreshes_the_copy', 'private_status_index_ac_5_a_caller_chosen_index_takes_the_shared_read', 'private_status_index_ac_5_an_unparsable_private_answer_takes_the_shared_read', 'private_status_index_ac_5_a_query_after_the_shared_index_is_removed_answers_as_the_shared_read', 'stat_only_refresh_ac_6_child_read', 'stat_only_refresh_ac_6_parallel_reads_agree_while_the_index_is_rewritten', 'attribute_inputs_ac_10_parallel_reads_keep_one_pair', 'split_ewah_ac_2_boundary_queries_retain_the_refreshed_pair_on_round_two'])

def main():
    expected = {"compiler_facts_cli": COMPILER - UNIX_COMPILER if os.name == "nt" else COMPILER, "private_status_index": set() if os.name == "nt" else PRIVATE_INDEX}
    for target, wanted in expected.items():
        for ignored in [False, True]:
            command = ["cargo", "test", "--locked", "--test", target, "--", "--list"] + (["--ignored"] if ignored else [])
            result = subprocess.run(command, capture_output=True, text=True)
            print("$ " + " ".join(command), flush=True)
            print(result.stdout, end="", flush=True)
            print(result.stderr, end="", file=sys.stderr, flush=True)
            if result.returncode: return result.returncode
            cases = set(re.findall(r"(?m)^(\w+): test$", result.stdout))
            counts = re.findall(r"(?m)^(\d+) tests?, (\d+) benchmarks?$", result.stdout)
            if len(counts) != 1 or int(counts[0][0]) != len(cases) or int(counts[0][1]) != 0:
                print("test-platform-inventory: malformed case-list framing", file=sys.stderr); return 1
            required = set() if ignored else wanted
            if cases != required:
                print(f"test-platform-inventory: {target}: missing={sorted(required-cases)}, unexpected={sorted(cases-required)}", file=sys.stderr); return 1
    print("test-platform-inventory: native case sets match, none ignored")
    return 0

if __name__ == "__main__":
    sys.exit(main())
