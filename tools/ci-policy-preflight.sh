#!/bin/sh
set -eu

exec python3 "$(dirname "$0")/ci-policy-preflight.py"
