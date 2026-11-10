#!/bin/sh
# Shows tools/check-docs-hygiene.sh really covers the tracked Markdown set it
# claims: which paths it scans, that an untracked file never changes the
# result, that each pattern family fails with a path and a line, that near
# misses pass, and that a missing or unreadable tracked file, a grep error and
# a tree Git cannot enumerate can never report a clean scan.
#
# Each case gets a fresh fixture from one clean baseline, so no case inherits a
# staged positive from another. A failure-path exit assertion then rests on
# that case's own files alone. The enumeration case needs a directory outside
# Git; every other case is its own throwaway repository under a temporary
# directory. Staging alone defines the scan set, so a fixture needs no commit.
set -eu

self_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$self_dir/.."
self="$self_dir/$(basename -- "$0")"

# An exported GIT_DIR, GIT_INDEX_FILE or GIT_WORK_TREE makes every fixture
# command act on the caller's repository instead of on its fixture. Git lists
# the variables it treats as local to a repository, so clearing that list
# follows the installed version, not a fixed set of three. The read is an
# assignment: an unset of a failed substitution clears nothing and lets every
# case run against the caller's repository, so a failed read stops here.
inherited_git_variables=$(git rev-parse --local-env-vars) || {
  printf 'check-docs-hygiene-selftest: cannot clear inherited Git variables: git rev-parse --local-env-vars failed\n' >&2
  exit 1
}
unset $inherited_git_variables

# The last case starts the whole self-test again as a child; this argument
# keeps that child from starting a third run.
skip_inherited_variables_case=0
if [ "${1:-}" = "--skip-inherited-git-variables" ]; then
  skip_inherited_variables_case=1
fi

live_gate="$PWD/tools/check-docs-hygiene.sh"
live_links="$PWD/tools/check-markdown-links.py"
sh_path=$(command -v sh)

clean_prose='Clean prose with neither a tracker id nor an acceptance label.'
near_miss_prose='Near misses: a two-digit suffix ZZ-12, a lowercase prefix zz-123, a single-letter prefix A-123, and an oversized acceptance number AC-12345.'

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM

success_line='no tracker ids or acceptance-check labels in tracked Markdown'
fail=0

gate_status=0
gate_output=''
fixture=''

# One clean baseline in a new repository per case. The baseline is the clean
# root, nested and whitespace-directory files and the near-miss file, all
# staged. A case adds its own files on top and cannot see another case's.
new_fixture() {
  fixture="$work/$1"
  mkdir -p "$fixture/tools" "$fixture/nested/deep" "$fixture/dir with space"
  cp "$live_gate" "$fixture/tools/check-docs-hygiene.sh"
  cp "$live_links" "$fixture/tools/check-markdown-links.py"
  git -C "$fixture" init -q
  printf '%s\n' "$clean_prose" > "$fixture/README.md"
  printf '%s\n' "$clean_prose" > "$fixture/nested/deep/notes.md"
  printf '%s\n' "$clean_prose" > "$fixture/dir with space/note.md"
  printf '%s\n' "$near_miss_prose" > "$fixture/near-miss.md"
  git -C "$fixture" add README.md nested/deep/notes.md 'dir with space/note.md' near-miss.md
}

run_gate() {
  gate_status=0
  gate_output=$("$sh_path" "$1" 2>&1) || gate_status=$?
}

# The same gate run with a chosen PATH, so a stand-in command reaches the gate
# and nothing else does.
run_gate_with_path() {
  gate_status=0
  gate_output=$(PATH="$2" "$sh_path" "$1" 2>&1) || gate_status=$?
}

# A `grep` that always fails with the chosen status, first on PATH. The gate
# must treat any status above 1 as a scan error, never as "no match".
make_grep_standin() {
  mkdir -p "$1"
  {
    printf '#!/bin/sh\n'
    printf 'exit %s\n' "$2"
  } > "$1/grep"
  chmod +x "$1/grep"
}

# Assert one case's exit status, and that only a clean scan prints the success
# line -- a failure path that still reports success is exactly what this
# self-test exists to catch.
assert() {
  label=$1
  want=$2
  if [ "$want" = pass ] && [ "$gate_status" -ne 0 ]; then
    printf 'check-docs-hygiene-selftest: %s: expected a clean scan, got exit %s\n%s\n' "$label" "$gate_status" "$gate_output"
    fail=1
    return
  fi
  if [ "$want" = fail ] && [ "$gate_status" -eq 0 ]; then
    printf 'check-docs-hygiene-selftest: %s: expected a nonzero exit, got 0\n' "$label"
    fail=1
    return
  fi
  case "$gate_output" in
    *"$success_line"*)
      if [ "$want" = fail ]; then
        printf 'check-docs-hygiene-selftest: %s: a failing scan still reported success\n' "$label"
        fail=1
        return
      fi
      ;;
    *)
      if [ "$want" = pass ]; then
        printf 'check-docs-hygiene-selftest: %s: a clean scan printed no success line\n' "$label"
        fail=1
        return
      fi
      ;;
  esac
  printf 'check-docs-hygiene-selftest: %s ok\n' "$label"
}

assert_contains() {
  label=$1
  needle=$2
  case "$gate_output" in
    *"$needle"*) ;;
    *)
      printf 'check-docs-hygiene-selftest: %s: expected output to contain %s, got:\n%s\n' "$label" "$needle" "$gate_output"
      fail=1
      ;;
  esac
}

assert_absent() {
  label=$1
  needle=$2
  case "$gate_output" in
    *"$needle"*)
      printf 'check-docs-hygiene-selftest: %s: output should not contain %s, got:\n%s\n' "$label" "$needle" "$gate_output"
      fail=1
      ;;
  esac
}

# Clean baseline with an untracked positive present: the gate passes and says
# nothing about the untracked file.
new_fixture clean-set
printf 'An untracked file naming ZZ-456.\n' > "$fixture/untracked.md"
run_gate "$fixture/tools/check-docs-hygiene.sh"
assert "clean tracked set with an untracked positive" pass
assert_absent "clean tracked set with an untracked positive" 'untracked.md'

# A staged tracker id in root prose.
new_fixture tracker-id
printf 'Root prose naming ZZ-123 in passing.\n' > "$fixture/tracker-positive.md"
git -C "$fixture" add tracker-positive.md
run_gate "$fixture/tools/check-docs-hygiene.sh"
assert "tracker id in a tracked file" fail
assert_contains "tracker id in a tracked file" 'tracker-positive.md: tracker id: 1:'

# A staged acceptance-check label.
new_fixture acceptance-label
printf 'Prose quoting AC-12 as an acceptance label.\n' > "$fixture/label-positive.md"
git -C "$fixture" add label-positive.md
run_gate "$fixture/tools/check-docs-hygiene.sh"
assert "acceptance label in a tracked file" fail
assert_contains "acceptance label in a tracked file" 'label-positive.md: acceptance-check label: 1:'

# A hit three lines into a path containing a space: the path must be reported
# whole, on its own line, with the right line number -- a scan that
# word-splits the path cannot produce this.
new_fixture whitespace-path
printf 'First line is clean.\nSecond line is clean too.\nThird line names ZZ-900.\n' > "$fixture/dir with space/hit.md"
git -C "$fixture" add 'dir with space/hit.md'
run_gate "$fixture/tools/check-docs-hygiene.sh"
assert "hit inside a whitespace-bearing path" fail
assert_contains "hit inside a whitespace-bearing path" 'dir with space/hit.md: tracker id: 3:'

# A path that begins with a dash: it must reach the scan as a name, never as an
# option to grep or to the test builtin.
new_fixture leading-dash
printf 'Leading-dash path.\nSecond line names ZZ-321.\n' > "$fixture/-dash.md"
git -C "$fixture" add -- '-dash.md'
run_gate "$fixture/tools/check-docs-hygiene.sh"
assert "hit inside a leading-dash path" fail
assert_contains "hit inside a leading-dash path" '-dash.md: tracker id: 2:'

# Paths whose bytes Git's own listing output would otherwise escape or treat as
# a pattern: a newline, and the glob characters Git pathspecs also use. Both
# must arrive at the scan untouched and be reported with the right line.
new_fixture newline-path
newline_name='new
line.md'
printf 'First line is clean.\nSecond line names ZZ-777.\n' > "$fixture/$newline_name"
git -C "$fixture" add -- "$newline_name"
run_gate "$fixture/tools/check-docs-hygiene.sh"
assert "hit inside a path containing a newline" fail
assert_contains "hit inside a path containing a newline" 'line.md: tracker id: 2:'

new_fixture glob-path
printf 'Glob characters in a path.\nSecond line names ZZ-888.\n' > "$fixture/star*.md"
git -C "$fixture" add -- 'star*.md'
run_gate "$fixture/tools/check-docs-hygiene.sh"
assert "hit inside a path containing glob characters" fail
assert_contains "hit inside a path containing glob characters" 'star*.md: tracker id: 2:'

# A path the index holds but the worktree does not: unreadable tracked content
# must not pass as clean.
new_fixture missing-file
printf 'Staged, then removed from the worktree.\n' > "$fixture/missing.md"
git -C "$fixture" add missing.md
rm "$fixture/missing.md"
run_gate "$fixture/tools/check-docs-hygiene.sh"
assert "missing tracked file" fail
assert_contains "missing tracked file" 'tracked file is missing or unreadable: missing.md'

# The same gate in a directory tree Git cannot enumerate. This is the only case
# outside a repository, because the failure it drives is the absence of one.
mkdir -p "$work/not-a-repo/tools"
cp "$live_gate" "$work/not-a-repo/tools/check-docs-hygiene.sh"
cp "$live_links" "$work/not-a-repo/tools/check-markdown-links.py"
run_gate "$work/not-a-repo/tools/check-docs-hygiene.sh"
assert "tree Git cannot enumerate" fail
assert_contains "tree Git cannot enumerate" 'cannot enumerate tracked files'

# grep exit 2 means the scan itself failed, not that the file is clean. The
# second status above 2 shows that the error branch catches every failure, not
# just 2.
new_fixture grep-error-2
make_grep_standin "$work/grep-error-2-bin" 2
run_gate_with_path "$fixture/tools/check-docs-hygiene.sh" "$work/grep-error-2-bin:$PATH"
assert "grep error exit 2" fail
assert_contains "grep error exit 2" 'cannot scan README.md'

new_fixture grep-error-above-2
make_grep_standin "$work/grep-error-above-2-bin" 3
run_gate_with_path "$fixture/tools/check-docs-hygiene.sh" "$work/grep-error-above-2-bin:$PATH"
assert "grep error above exit 2" fail
assert_contains "grep error above exit 2" 'cannot scan README.md'

# A tracked file with its read permission removed. grep would report
# "Permission denied" and exit above 1, so the message check is what proves the
# gate refused the file before the scan. A root user can still read it, and
# then the case cannot run: skip it with the reason instead of failing.
new_fixture unreadable-file
printf 'Staged clean prose with its read permission removed.\n' > "$fixture/locked.md"
git -C "$fixture" add locked.md
chmod 000 "$fixture/locked.md"
if [ -r "$fixture/locked.md" ]; then
  printf 'check-docs-hygiene-selftest: unreadable tracked file skipped: the file stays readable after chmod 000, so the running user is probably root\n'
else
  run_gate "$fixture/tools/check-docs-hygiene.sh"
  assert "unreadable tracked file" fail
  assert_contains "unreadable tracked file" 'tracked file is missing or unreadable: locked.md'
fi

# The root llms.txt joins the scan set, so a tracker id there fails like one in
# a Markdown page.
new_fixture llms-txt-positive
printf 'Clean prose.\nSecond line names ZZ-555.\n' > "$fixture/llms.txt"
git -C "$fixture" add llms.txt
run_gate "$fixture/tools/check-docs-hygiene.sh"
assert "tracker id in llms.txt" fail
assert_contains "tracker id in llms.txt" 'llms.txt: tracker id: 2:'

# A .txt file other than the root llms.txt stays outside the scan set.
new_fixture txt-near-miss
printf 'Notes naming ZZ-556.\n' > "$fixture/notes.txt"
git -C "$fixture" add notes.txt
run_gate "$fixture/tools/check-docs-hygiene.sh"
assert "text file outside the scan set" pass
assert_absent "text file outside the scan set" 'notes.txt'

# A checksum of every file under a Git directory, so a run can show that the
# directory came out byte-identical.
snapshot_git_dir() {
  (
    cd "$1"
    find . -type f -print | LC_ALL=C sort | while IFS= read -r file; do
      printf '%s %s\n' "$(cksum < "$file")" "$file"
    done
  )
}

# An exported repository variable reaches every fixture command. The whole
# self-test runs again as a child under a decoy caller that exports absolute
# paths into itself. The child must pass, print its all-cases line, leave the
# decoy untouched, and not start this case again.
if [ "$skip_inherited_variables_case" -eq 0 ]; then
  new_fixture inherited-git-variables
  decoy="$fixture"
  cp "$self" "$decoy/tools/check-docs-hygiene-selftest.sh"
  snapshot_git_dir "$decoy/.git" > "$work/inherited-git-variables-before"

  child_status=0
  child_output=$(GIT_DIR="$decoy/.git" \
    GIT_INDEX_FILE="$decoy/.git/index" \
    GIT_WORK_TREE="$decoy" \
    GIT_OBJECT_DIRECTORY="$decoy/.git/objects" \
    "$sh_path" "$decoy/tools/check-docs-hygiene-selftest.sh" --skip-inherited-git-variables 2>&1) || child_status=$?

  snapshot_git_dir "$decoy/.git" > "$work/inherited-git-variables-after"

  inherited_case_fail=0
  if [ "$child_status" -ne 0 ]; then
    printf 'check-docs-hygiene-selftest: inherited Git repository variables: expected a clean child run, got exit %s\n%s\n' "$child_status" "$child_output"
    inherited_case_fail=1
  fi
  case "$child_output" in
    *'all cases behaved as expected'*) ;;
    *)
      printf 'check-docs-hygiene-selftest: inherited Git repository variables: the child printed no all-cases line\n%s\n' "$child_output"
      inherited_case_fail=1
      ;;
  esac
  case "$child_output" in
    *'check-docs-hygiene-selftest: inherited Git repository variables ok'*)
      printf 'check-docs-hygiene-selftest: inherited Git repository variables: the child ran this case again\n'
      inherited_case_fail=1
      ;;
  esac
  if ! cmp -s "$work/inherited-git-variables-before" "$work/inherited-git-variables-after"; then
    printf 'check-docs-hygiene-selftest: inherited Git repository variables: the decoy repository changed\n'
    inherited_case_fail=1
  fi
  if [ "$inherited_case_fail" -eq 0 ]; then
    printf 'check-docs-hygiene-selftest: inherited Git repository variables ok\n'
  else
    fail=1
  fi
fi

if [ "$fail" -eq 0 ]; then
  printf 'check-docs-hygiene-selftest: all cases behaved as expected\n'
fi
exit "$fail"
