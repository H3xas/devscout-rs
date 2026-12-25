#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 2 || -z ${1:-} || -z ${2:-} ]]; then
  echo "Usage: bash tools/sync-release-notes.sh <tag> <validated-notes-file>" >&2
  exit 1
fi

tag=$1
notes_file=$2

if ! gh release view -- "$tag" > /dev/null; then
  if gh release create --verify-tag --notes-file "$notes_file" -- "$tag"; then
    exit 0
  fi
  gh release view -- "$tag" > /dev/null
fi

gh release edit --notes-file "$notes_file" -- "$tag"
