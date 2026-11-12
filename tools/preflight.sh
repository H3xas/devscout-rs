#!/bin/sh
set -u

cd "$(dirname "$0")/.." || exit 2
python3 -c 'import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)' 2>/dev/null || {
  echo 'preflight: unreadable-input: launcher: Python 3.11+ is required; repair: install Python 3.11 or newer'
  exit 2
}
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
work=$(mktemp -d "${TMPDIR:-/tmp}/preflight.XXXXXXXXXX" 2>/dev/null) || {
  echo 'preflight: unreadable-input: launcher: cannot create temporary folder'
  exit 2
}
if [ "$pending" -ne 0 ]; then
  exit "$pending"
fi

# Waiting on a background child lets the shell handle signals immediately.
python3 tools/preflight.py "$work" "$@" &
runner=$!
starting=0
if [ "$pending" -ne 0 ]; then
  exit "$pending"
fi
wait "$runner"
result=$?
runner=
exit "$result"
