#!/usr/bin/env bash
# Refuses a release job unless CI passed for the checked-out commit.
# RELEASING.md describes RELEASE_CI_WAIVER.
set -euo pipefail

commit=$(git rev-parse 'HEAD^{commit}')
runs="repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs"
gh api "$runs?head_sha=$commit&event=push&per_page=100" |
  python3 tools/check-ci-result.py "$commit"
