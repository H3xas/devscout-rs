selftest_clear_git_environment() {
  selftest_git_label=$1
  selftest_git_executable=$2
  selftest_git_variables=$("$selftest_git_executable" rev-parse --local-env-vars) || {
    printf '%s: cannot clear inherited Git variables: git rev-parse --local-env-vars failed\n' "$selftest_git_label" >&2
    return 1
  }

  while IFS= read -r selftest_git_variable; do
    [ -n "$selftest_git_variable" ] || continue
    unset "$selftest_git_variable" || {
      printf '%s: cannot unset inherited Git variable %s\n' "$selftest_git_label" "$selftest_git_variable" >&2
      return 1
    }
  done <<EOF
$selftest_git_variables
EOF
}
