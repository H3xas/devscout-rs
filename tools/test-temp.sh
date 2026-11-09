#!/bin/sh

test_temp_parent=$(python3 -X utf8 -c 'import sys; sys.path.insert(0, "tools"); from test_temp import inputs; print(inputs()[0].as_posix() + "/.")') || exit 2
work=$(mktemp -d "$test_temp_parent/ds.XXXXXXXX") || exit 1

test_temp_finish() {
  test_temp_status=$1
  trap - EXIT
  if [ "$test_temp_status" -ne 0 ] && [ "${DEVSCOUT_TEST_KEEP_FAILED:-0}" = 1 ]; then
    printf 'test-temp-retained: %s\n' "$work" >&2
  elif ! rm -rf "$work"; then
    printf 'test-temp-cleanup-failed: %s\n' "$work" >&2
    if [ "$test_temp_status" -eq 0 ]; then test_temp_status=1; fi
  fi
  exit "$test_temp_status"
}

trap 'test_temp_finish $?' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
