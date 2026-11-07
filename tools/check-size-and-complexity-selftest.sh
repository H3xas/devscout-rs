#!/bin/sh
# Runs tools/check-size-and-complexity.sh against deliberately mutated copies
# of the tree, so the file-size ceilings, the exemption counters and the
# shipped-code lint policy each have to reject their own broken input. Every
# case restores the scratch inputs first, so one earlier failure cannot mask a
# later one. The 101-line-function half of the gate (too_many_lines is `deny`
# at threshold 100 in clippy.toml) is left to clippy itself; this script covers
# the ratchet counter, the file-size ceilings and the lint policy guard.
set -eu

cd "$(dirname "$0")/.."

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

root_attr='#![cfg_attr(not(test), deny(clippy::too_many_lines, clippy::cognitive_complexity))]'
policy_diagnostic='check-size-and-complexity: lint policy guard failed'

cp -R src "$work/src"
mkdir -p "$work/tools"
cp tools/size-ratchet.toml "$work/tools/size-ratchet.toml"
cp tools/check-size-and-complexity.sh "$work/tools/check-size-and-complexity.sh"
cp Cargo.toml "$work/Cargo.toml"

restore_inputs() {
  cp src/lib.rs "$work/src/lib.rs"
  cp src/main.rs "$work/src/main.rs"
  cp Cargo.toml "$work/Cargo.toml"
}

run_checker() {
  (cd "$work" && sh tools/check-size-and-complexity.sh)
}

fail=0

check_case() {
  case_id=$1
  expectation=$2
  diagnostic=$3
  status=0
  output=$(run_checker 2>&1) || status=$?

  if [ "$expectation" = "pass" ]; then
    if [ "$status" -ne 0 ]; then
      echo "check-size-and-complexity-selftest: case $case_id did not pass (exit $status)"
      printf '%s\n' "$output" | sed 's/^/  /'
      fail=1
    else
      echo "check-size-and-complexity-selftest: case $case_id ok (mutated tree accepted as expected)"
    fi
    return
  fi

  if [ "$status" -eq 0 ]; then
    echo "check-size-and-complexity-selftest: case $case_id did not fail (exit 0)"
    fail=1
    return
  fi

  if ! printf '%s\n' "$output" | grep -qF "$diagnostic"; then
    echo "check-size-and-complexity-selftest: case $case_id failed without the expected diagnostic"
    printf '%s\n' "$output" | sed 's/^/  /'
    fail=1
    return
  fi

  echo "check-size-and-complexity-selftest: case $case_id ok (mutated tree rejected)"
}

drop_line() {
  awk -v exact="$2" '$0 != exact' "$1" > "$1.tmp"
  mv "$1.tmp" "$1"
}

replace_text() {
  awk -v from="$2" -v to="$3" '{
      line = $0
      while ((i = index(line, from)) > 0) {
        line = substr(line, 1, i - 1) to substr(line, i + length(from))
      }
      print line
    }' "$1" > "$1.tmp"
  mv "$1.tmp" "$1"
}

insert_after_header() {
  awk -v header="$2" -v extra="$3" '{
      print
      if (!done && $0 == header) {
        print extra
        done = 1
      }
    }' "$1" > "$1.tmp"
  mv "$1.tmp" "$1"
}

drop_table() {
  awk -v header="$2" '
    /^[[:space:]]*\[/ {
      in_table = ($0 == header)
      if (in_table) next
    }
    in_table { next }
    { print }
  ' "$1" > "$1.tmp"
  mv "$1.tmp" "$1"
}

# An 801-line file outside the allowlist.
restore_inputs
awk 'BEGIN { for (i = 0; i < 801; i++) print "// filler line " i }' > "$work/src/oversize_case_a.rs"
check_case A fail 'exceeds the flat limit'
rm -f "$work/src/oversize_case_a.rs"

# An extra too_many_lines exemption past the ratchet ceiling.
restore_inputs
{
  echo ""
  echo "#[allow(clippy::too_many_lines, reason = \"selftest marker: pushes the exemption count over the ratchet ceiling\")]"
  echo "fn selftest_extra_allow_marker() {}"
} >> "$work/src/lib.rs"
check_case B fail '#[allow(clippy::too_many_lines)] count'

# The checked-in tree must pass.
restore_inputs
check_case C pass ''

# A `//` comment naming the lint is not an exemption.
restore_inputs
{
  echo ""
  echo "// This function is getting close to the clippy::too_many_lines limit;"
  echo "// splitting it free of a clippy::too_many_lines allow is the goal."
  echo "fn selftest_comment_marker() {}"
} >> "$work/src/lib.rs"
check_case D pass ''

# A commented assignment in the lint table is not an assignment.
restore_inputs
insert_after_header "$work/Cargo.toml" '[lints.clippy]' '# too_many_lines = "deny" would reach test code, so it stays a comment'
check_case E pass ''

# Either shipped root without the crate attribute.
restore_inputs
drop_line "$work/src/lib.rs" "$root_attr"
check_case F fail "$policy_diagnostic"

restore_inputs
drop_line "$work/src/main.rs" "$root_attr"
check_case G fail "$policy_diagnostic"

# Either lint missing from an attribute.
restore_inputs
replace_text "$work/src/lib.rs" ', clippy::cognitive_complexity' ''
check_case H fail "$policy_diagnostic"

restore_inputs
replace_text "$work/src/main.rs" 'clippy::too_many_lines, ' ''
check_case I fail "$policy_diagnostic"

# The attribute condition turned from `not(test)` into `test`.
restore_inputs
replace_text "$work/src/lib.rs" 'not(test)' 'test'
check_case J fail "$policy_diagnostic"

# Either lint restored as a bare-key assignment in the package lint table.
restore_inputs
insert_after_header "$work/Cargo.toml" '[lints.clippy]' 'too_many_lines = "deny"'
check_case K fail "$policy_diagnostic"

restore_inputs
insert_after_header "$work/Cargo.toml" '[lints.clippy]' 'cognitive_complexity = "warn"'
check_case L fail "$policy_diagnostic"

# A required input that is missing or unreadable.
restore_inputs
rm -f "$work/Cargo.toml"
check_case M fail "$policy_diagnostic"

restore_inputs
rm -f "$work/src/main.rs"
check_case N fail "$policy_diagnostic"

# The required lint table missing.
restore_inputs
drop_table "$work/Cargo.toml" '[lints.clippy]'
check_case O fail "$policy_diagnostic"

if [ "$fail" -eq 0 ]; then
  echo "check-size-and-complexity-selftest: all cases behaved as expected"
fi
exit "$fail"
