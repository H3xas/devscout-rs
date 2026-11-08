#!/bin/sh
# Shows tools/check-support-matrix-since.sh reads release tags the way the
# matrix needs: a pass, a late cell, the difference between 0.9 and 0.10, the
# language bound, the next minor for a test still in the tree, an earlier
# since, several citations, and a tag that is not a release.
#
# It also shows the one refusal rule covers every input the check cannot read,
# and that a pass or a late line never appears beside a refusal.
#
# Each check runs in its own throwaway repository under one temporary
# directory, with a copy of the live script. Fixture commands carry an
# explicit identity and ignore the contributor's Git configuration, so a case
# rests on its own files alone.
set -eu

self_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$self_dir/.."
self="$self_dir/$(basename -- "$0")"

inherited_git_variables=$(git rev-parse --local-env-vars) || {
  printf 'check-support-matrix-since-selftest: cannot clear inherited Git variables: git rev-parse --local-env-vars failed\n' >&2
  exit 1
}
unset $inherited_git_variables

GIT_CONFIG_NOSYSTEM=1
GIT_CONFIG_GLOBAL=/dev/null
export GIT_CONFIG_NOSYSTEM GIT_CONFIG_GLOBAL

skip_inherited_variables_case=0
if [ "${1:-}" = "--skip-inherited-git-variables" ]; then
  skip_inherited_variables_case=1
fi

live_gate="$PWD/tools/check-support-matrix-since.sh"
sh_path=$(command -v sh)
real_git=$(command -v git)
REAL_GIT=$real_git
export REAL_GIT

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM

fail=0
fixture=''
gate_status=0
gate_output=''

fixture_git() {
  git -C "$fixture" \
    -c user.name="Fixture" \
    -c user.email="fixture@example.invalid" \
    -c commit.gpgsign=false \
    -c tag.gpgsign=false \
    -c init.defaultBranch=main \
    "$@"
}

new_fixture() {
  fixture="$work/$1"
  mkdir -p "$fixture/tools" "$fixture/tests" "$fixture/docs/reference"
  cp "$live_gate" "$fixture/tools/check-support-matrix-since.sh"
  git -C "$fixture" init -q
}

write_function() {
  printf 'pub fn %s() {}\n' "$2" > "$1"
}

commit_fixture() {
  fixture_git add -A
  fixture_git commit -q -m "$1"
}

commit_empty() {
  fixture_git commit -q --allow-empty -m "$1"
}

tag_fixture() {
  fixture_git tag "$1"
}

# The matrix reader reads this shape: a find row with a dated C# cell, and one
# dated row whose language and citations a case chooses. The find citation is
# a test every fixture ships in its first commit.
write_matrix() {
  target=$1
  find_since=$2
  row_id=$3
  row_language=$4
  cell_since=$5
  shift 5
  evidence=''
  for citation in "$@"; do
    if [ -n "$evidence" ]; then
      evidence="$evidence,"
    fi
    evidence="$evidence{\"test\":\"$citation\"}"
  done
  cat > "$target" <<EOF
{"schema_version":2,"groups":[{"id":"g","rows":[
{"id":"find","cells":{"csharp":{"status":"supported","since":"$find_since","evidence":[{"test":"tests/find.rs::find_works"}]}}},
{"id":"$row_id","cells":{"$row_language":{"status":"supported","since":"$cell_since","evidence":[$evidence]}}}
]}]}
EOF
}

base_history() {
  write_function "$fixture/tests/find.rs" find_works
  commit_fixture base
  tag_fixture v0.1.0
}

run_gate() {
  gate_dir=$1
  shift
  gate_status=0
  gate_output=$(sh "$gate_dir/tools/check-support-matrix-since.sh" "$@" 2>&1) || gate_status=$?
}

run_gate_with_path() {
  gate_dir=$1
  gate_path=$2
  shift 2
  gate_status=0
  gate_output=$(PATH="$gate_path" "$sh_path" "$gate_dir/tools/check-support-matrix-since.sh" "$@" 2>&1) || gate_status=$?
}

run_gate_with_ceiling() {
  gate_dir=$1
  ceiling=$2
  shift 2
  gate_status=0
  gate_output=$(GIT_CEILING_DIRECTORIES="$ceiling" "$sh_path" "$gate_dir/tools/check-support-matrix-since.sh" "$@" 2>&1) || gate_status=$?
}

report_ok() {
  printf 'ok %s\n' "$1"
}

report_fail() {
  printf 'FAIL %s: exit %s\n%s\n' "$1" "$2" "$3" >&2
  fail=1
}

expect_result() {
  name=$1
  want_status=$2
  want_output=$3
  if [ "$gate_status" = "$want_status" ] && [ "$gate_output" = "$want_output" ]; then
    report_ok "$name"
  else
    report_fail "$name" "$gate_status" "$gate_output"
  fi
}

expect_refusal() {
  name=$1
  fragment=$2
  line_count=$(printf '%s\n' "$gate_output" | wc -l | tr -d ' ')
  matches=0
  case "$gate_output" in
    "check-support-matrix-since: cannot date "*"$fragment"*) matches=1 ;;
  esac
  if [ "$gate_status" = 2 ] && [ "$matches" = 1 ] && [ "$line_count" = 1 ]; then
    report_ok "$name"
  else
    report_fail "$name" "$gate_status" "$gate_output"
  fi
}

new_fixture pass
base_history
write_function "$fixture/tests/query.rs" early_test
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 early csharp 0.1 tests/query.rs::early_test
run_gate "$fixture"
expect_result pass 0 "check-support-matrix-since: 2 dated cells are not later than their bound"

new_fixture late
base_history
write_function "$fixture/tests/query.rs" early_test
commit_fixture adds_query
tag_fixture v0.2.0
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 late csharp 0.3 tests/query.rs::early_test
run_gate "$fixture"
expect_result late 1 "check-support-matrix-since: late: late csharp: since 0.3, bound 0.2"

new_fixture number-order
base_history
write_function "$fixture/tests/query.rs" ordered_test
commit_fixture adds_query
tag_fixture v0.9.0
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 ordered csharp 0.10 tests/query.rs::ordered_test
commit_fixture adds_data
tag_fixture v0.10.0
run_gate "$fixture"
expect_result number-order 1 "check-support-matrix-since: late: ordered csharp: since 0.10, bound 0.9"

new_fixture language-bound
base_history
write_function "$fixture/tests/query.rs" bounded_test
commit_fixture adds_query
tag_fixture v0.2.0
write_matrix "$fixture/docs/reference/support-matrix.json" 0.3 bounded csharp 0.3 tests/query.rs::bounded_test
run_gate "$fixture"
expect_result language-bound 0 "check-support-matrix-since: 2 dated cells are not later than their bound"

new_fixture next-minor
base_history
commit_empty marker
tag_fixture v0.3.0
write_function "$fixture/tests/new.rs" fresh_test
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 fresh csharp 0.4 tests/new.rs::fresh_test
run_gate "$fixture"
expect_result next-minor-pass 0 "check-support-matrix-since: 2 dated cells are not later than their bound"
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 fresh csharp 0.5 tests/new.rs::fresh_test
run_gate "$fixture"
expect_result next-minor-late 1 "check-support-matrix-since: late: fresh csharp: since 0.5, bound 0.4"

new_fixture earlier-since
base_history
write_function "$fixture/tests/query.rs" later_test
commit_fixture adds_query
tag_fixture v0.3.0
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 early csharp 0.1 tests/query.rs::later_test
run_gate "$fixture"
expect_result earlier-since 0 "check-support-matrix-since: 2 dated cells are not later than their bound"

new_fixture several-tests
base_history
write_function "$fixture/tests/a.rs" test_a
commit_fixture adds_a
tag_fixture v0.2.0
write_function "$fixture/tests/b.rs" test_b
commit_fixture adds_b
tag_fixture v0.4.0
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 both csharp 0.4 tests/a.rs::test_a tests/b.rs::test_b
run_gate "$fixture"
expect_result several-tests 0 "check-support-matrix-since: 2 dated cells are not later than their bound"

new_fixture extra-tag
base_history
write_function "$fixture/tests/extra.rs" extra_test
commit_fixture adds_extra
tag_fixture v0.4.0-rc1
tag_fixture latest
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 extra csharp 0.3 tests/extra.rs::extra_test
run_gate "$fixture"
expect_result extra-tag 1 "check-support-matrix-since: late: extra csharp: since 0.3, bound 0.2"

new_fixture shallow-source
base_history
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 base csharp 0.1 tests/find.rs::find_works
commit_fixture adds_data
git -c protocol.file.allow=always clone -q --depth 1 "file://$fixture" "$work/shallow-clone"
run_gate "$work/shallow-clone"
expect_refusal shallow-clone "the clone is shallow or its depth cannot be read"

new_fixture outside-git
mkdir -p "$work/outside/tools"
cp "$live_gate" "$work/outside/tools/check-support-matrix-since.sh"
run_gate_with_ceiling "$work/outside" "$work"
expect_refusal outside-git "the directory is not inside a Git work tree"

new_fixture nested-script
mkdir -p "$fixture/sub/tools"
cp "$live_gate" "$fixture/sub/tools/check-support-matrix-since.sh"
run_gate "$fixture/sub"
expect_refusal nested-script "the check is not at the top of its Git work tree"

new_fixture no-tag
write_function "$fixture/tests/find.rs" find_works
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 base csharp 0.1 tests/find.rs::find_works
commit_fixture base
run_gate "$fixture"
expect_refusal no-tag "the clone has no release tag"

new_fixture missing-data
base_history
run_gate "$fixture" "$work/missing-matrix.json"
expect_refusal missing-data "the file cannot be read"

new_fixture not-json
base_history
printf 'this is not JSON\n' > "$fixture/docs/reference/support-matrix.json"
run_gate "$fixture"
expect_refusal not-json "the file is not JSON"

new_fixture wrong-schema
base_history
printf '{"schema_version":1,"groups":[]}\n' > "$fixture/docs/reference/support-matrix.json"
run_gate "$fixture"
expect_refusal wrong-schema "schema_version is not 2"

new_fixture bad-since-text
base_history
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 bad csharp 0.x tests/find.rs::find_works
run_gate "$fixture"
expect_refusal bad-since-text "is not two numbers"

new_fixture bad-since-single
base_history
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 bad csharp 1 tests/find.rs::find_works
run_gate "$fixture"
expect_refusal bad-since-single "is not two numbers"

new_fixture no-evidence
base_history
cat > "$fixture/docs/reference/support-matrix.json" <<'EOF'
{"schema_version":2,"groups":[{"id":"g","rows":[
{"id":"find","cells":{"csharp":{"status":"supported","since":"0.1","evidence":[{"test":"tests/find.rs::find_works"}]}}},
{"id":"bare","cells":{"csharp":{"status":"supported","since":"0.1"}}}
]}]}
EOF
run_gate "$fixture"
expect_refusal no-evidence "is dated but cites no test"

new_fixture empty-evidence
base_history
cat > "$fixture/docs/reference/support-matrix.json" <<'EOF'
{"schema_version":2,"groups":[{"id":"g","rows":[
{"id":"find","cells":{"csharp":{"status":"supported","since":"0.1","evidence":[{"test":"tests/find.rs::find_works"}]}}},
{"id":"empty","cells":{"csharp":{"status":"supported","since":"0.1","evidence":[]}}}
]}]}
EOF
run_gate "$fixture"
expect_refusal empty-evidence "is dated but cites no test"

new_fixture fixture-evidence
base_history
cat > "$fixture/docs/reference/support-matrix.json" <<'EOF'
{"schema_version":2,"groups":[{"id":"g","rows":[
{"id":"find","cells":{"csharp":{"status":"supported","since":"0.1","evidence":[{"test":"tests/find.rs::find_works"}]}}},
{"id":"fixture","cells":{"csharp":{"status":"supported","since":"0.1","evidence":[{"fixture":"tests/fixtures/data.json"}]}}}
]}]}
EOF
run_gate "$fixture"
expect_refusal fixture-evidence "cites a fixture"

new_fixture citation-no-separator
base_history
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 bad csharp 0.1 tests/find.rs
run_gate "$fixture"
expect_refusal citation-no-separator "is not <path>::<name>"

new_fixture citation-two-separators
base_history
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 bad csharp 0.1 tests/find.rs::find_works::more
run_gate "$fixture"
expect_refusal citation-two-separators "is not <path>::<name>"

new_fixture citation-absolute
base_history
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 bad csharp 0.1 /tests/find.rs::find_works
run_gate "$fixture"
expect_refusal citation-absolute "is not relative inside the repository"

new_fixture citation-parent
base_history
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 bad csharp 0.1 ../find.rs::find_works
run_gate "$fixture"
expect_refusal citation-parent "is not relative inside the repository"

new_fixture unknown-test
base_history
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 ghost csharp 0.1 tests/ghost.rs::ghost_test
run_gate "$fixture"
expect_refusal unknown-test "is in no release and not in the tree"

new_fixture no-language-bound
base_history
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 rust-row typescript 0.1 tests/find.rs::find_works
run_gate "$fixture"
expect_refusal no-language-bound "the language typescript has no dated find cell"

new_fixture failing-git
base_history
write_matrix "$fixture/docs/reference/support-matrix.json" 0.1 base csharp 0.1 tests/find.rs::find_works
commit_fixture adds_data
mkdir -p "$work/standin"
cat > "$work/standin/git" <<'STANDIN'
#!/bin/sh
for argument in "$@"; do
  if [ "$argument" = "cat-file" ]; then
    exit 1
  fi
done
exec "$REAL_GIT" "$@"
STANDIN
chmod +x "$work/standin/git"
run_gate_with_path "$fixture" "$work/standin:$PATH"
expect_refusal failing-git "git cat-file failed"

new_fixture two-arguments
base_history
run_gate "$fixture" first.json second.json
expect_refusal two-arguments "at most one data file is accepted"

if [ "$skip_inherited_variables_case" -eq 0 ]; then
  mkdir -p "$work/not-a-repository"
  child_status=0
  GIT_DIR="$work/not-a-repository" "$sh_path" "$self" --skip-inherited-git-variables > "$work/child.log" 2>&1 || child_status=$?
  if [ "$child_status" -eq 0 ]; then
    report_ok inherited-git-variables
  else
    report_fail inherited-git-variables "$child_status" "$(cat "$work/child.log")"
  fi
fi

if [ "$fail" -eq 0 ]; then
  printf 'check-support-matrix-since-selftest: every case passed\n'
  exit 0
fi
exit 1
