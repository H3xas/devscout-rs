#!/bin/sh
set -eu

refuse() {
  printf 'preflight: unreadable-input: CI policy comparison: %s\n' "$1" >&2
  exit 2
}

base=${BASE-}
case "${GITHUB_EVENT_NAME-}" in
  pull_request)
    if [ -z "$base" ] || [ -z "${SUBMITTED_HEAD-}" ]; then
      refuse 'the pull request needs its target ref and submitted head'
    fi
    set -- --base "$base" --submitted-head "$SUBMITTED_HEAD"
    ;;
  push)
    zero=0000000000000000000000000000000000000000
    if [ "$base" = "$zero" ] || [ "${CREATED-}" = true ]; then
      pushed_ref=${GITHUB_REF-}
      default_head=refs/heads/${DEFAULT_BRANCH-}
      default_remote=refs/remotes/origin/${DEFAULT_BRANCH-}
      if [ "$base" != "$zero" ] || [ "${CREATED-}" != true ] ||
        [ "${pushed_ref#refs/heads/}" = "$pushed_ref" ] ||
        [ "$pushed_ref" = "$default_head" ] ||
        ! git check-ref-format "$pushed_ref" >/dev/null 2>&1 ||
        ! git check-ref-format "$default_head" >/dev/null 2>&1 ||
        ! default_oid=$(git show-ref --verify --hash "$default_remote" 2>/dev/null) ||
        ! base=$(git rev-parse --verify --end-of-options "$default_oid^{commit}" 2>/dev/null); then
        refuse 'branch creation needs a zero before SHA and a different default branch fetched from origin'
      fi
    fi
    set -- --base "$base"
    ;;
  *) refuse 'expected a push or pull request event' ;;
esac

exec python3 tools/check-test-temp-cleanup.py -- sh tools/preflight.sh "$@"
