#!/bin/sh
set -u

if [ "$#" -ne 1 ]; then
  echo 'check-clippy-baseline: expected one base ref'
  exit 2
fi

cd "$(dirname "$0")/.." || exit 2
work=
runner=
starting=1
pending=0
cleanup() {
  trap '' INT TERM HUP
  if [ -n "$runner" ]; then
    # The child may not have installed its signal handlers yet.
    : > "$work/stop"
    kill -TERM "$runner" 2>/dev/null || :
    wait "$runner" 2>/dev/null || :
  fi
  if [ -n "$work" ]; then
    rm -rf "$work"
  fi
}
interrupt() {
  if [ "$starting" -eq 1 ]; then
    pending=$1
  else
    exit "$1"
  fi
}
trap cleanup 0
trap 'interrupt 130' INT
trap 'interrupt 143' TERM
trap 'interrupt 129' HUP
work=$(mktemp -d "${TMPDIR:-/tmp}/clippy-baseline.XXXXXXXXXX" 2>/dev/null) || {
  echo 'check-clippy-baseline: cannot create temporary folder'
  exit 2
}
if [ "$pending" -ne 0 ]; then
  exit "$pending"
fi

# Waiting on a background child lets the shell handle signals immediately.
python3 tools/clippy-baseline-compare.py "$1" "$work" &
runner=$!
starting=0
if [ "$pending" -ne 0 ]; then
  exit "$pending"
fi
wait "$runner"
result=$?
runner=
exit "$result"
