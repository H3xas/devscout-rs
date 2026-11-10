#!/bin/sh
# Enforces the ratchet in tools/size-ratchet.toml -- a flat line ceiling for
# every file under src/ not named there, a per-file ceiling for each file
# that is, and a cap on how many too_many_lines / cognitive_complexity
# clippy exemptions the tree may carry -- and the shipped-code lint policy
# that makes those two lints deny shipped code. CI runs this on every push.
#
# The two exemption counts below track deny lints that gate only shipped
# code. CI's direct Clippy check runs `cargo clippy --lib --bins`; the
# separate warning-baseline comparison runs `--all-targets` with
# `--cap-lints warn`, so it reports warnings without deciding an exit status.
# The exemption comes from declaration placement, not from CI avoiding tests:
# the denies sit in `not(test)` crate attributes on the two shipped roots. An
# `#[allow(...)]` attribute is therefore only counted where it can matter,
# and a source comment that merely names one of the two lints is not counted.
set -eu

cd "$(dirname "$0")/.."

ratchet="tools/size-ratchet.toml"
flat_limit=800
fail=0

get_allow_ceiling() {
  grep -E "^$1 = [0-9]+\$" "$ratchet" | sed -E "s/^$1 = ([0-9]+)\$/\1/"
}

too_many_lines_ceiling=$(get_allow_ceiling too_many_lines)
cognitive_complexity_ceiling=$(get_allow_ceiling cognitive_complexity)

# Anchored so a lint name only counts where it can gate a build (a single-line
# `#[allow(clippy::...)]` attribute, or the lint's own line inside a
# rustfmt-split attribute) -- a `//` comment or doc line that merely names the
# lint does not match and is never counted.
too_many_lines_count=$(grep -rhoE '^[[:space:]]*(#\[allow\()?clippy::too_many_lines\b' src --include='*.rs' | wc -l | tr -d ' ')
cognitive_complexity_count=$(grep -rhoE '^[[:space:]]*(#\[allow\()?clippy::cognitive_complexity\b' src --include='*.rs' | wc -l | tr -d ' ')

if [ "$too_many_lines_count" -gt "$too_many_lines_ceiling" ]; then
  echo "check-size-and-complexity: #[allow(clippy::too_many_lines)] count $too_many_lines_count exceeds ratchet ceiling $too_many_lines_ceiling"
  fail=1
fi

if [ "$cognitive_complexity_count" -gt "$cognitive_complexity_ceiling" ]; then
  echo "check-size-and-complexity: #[allow(clippy::cognitive_complexity)] count $cognitive_complexity_count exceeds ratchet ceiling $cognitive_complexity_ceiling"
  fail=1
fi

# The shipped-code exemption only holds while both denies stay on a `not(test)`
# crate attribute of each shipped root and neither lint is also assigned in the
# package lint table, where it would reach test code. A line that names a lint
# is a declaration or an assignment only when it is that form: a comment is
# neither, so it changes no result. Any input this guard cannot read is a
# failure, never a skip.
guard_attr='#![cfg_attr(not(test), deny(clippy::too_many_lines, clippy::cognitive_complexity))]'

lint_policy_problem() {
  for root in src/lib.rs src/main.rs; do
    if [ ! -r "$root" ]; then
      echo "$root is missing or unreadable"
      return 1
    fi
    if ! grep -qxF "$guard_attr" "$root"; then
      echo "$root does not carry the required crate attribute"
      return 1
    fi
  done

  if [ ! -r Cargo.toml ]; then
    echo "Cargo.toml is missing or unreadable"
    return 1
  fi

  if ! has_table=$(awk '/^[[:space:]]*\[/ {
      in_table = ($0 ~ /^[[:space:]]*\[lints\.clippy\][[:space:]]*$/)
      if (in_table) found = 1
      next
    }
    END { print (found ? "yes" : "no") }' Cargo.toml); then
    echo "Cargo.toml could not be inspected"
    return 1
  fi
  if [ "$has_table" != "yes" ]; then
    echo "Cargo.toml has no [lints.clippy] table"
    return 1
  fi

  if ! assignment=$(awk '/^[[:space:]]*\[/ {
      in_table = ($0 ~ /^[[:space:]]*\[lints\.clippy\][[:space:]]*$/)
      next
    }
    in_table && /^[[:space:]]*(too_many_lines|cognitive_complexity)[[:space:]]*=/ { print; exit }' Cargo.toml); then
    echo "Cargo.toml could not be inspected"
    return 1
  fi
  if [ -n "$assignment" ]; then
    echo "Cargo.toml assigns a denied lint in [lints.clippy]: $assignment"
    return 1
  fi

  return 0
}

if lint_policy_reason=$(lint_policy_problem); then
  :
else
  echo "check-size-and-complexity: lint policy guard failed"
  echo "check-size-and-complexity: $lint_policy_reason"
  fail=1
fi

# Allowlisted files: each is capped at its own recorded ceiling, and the
# ratchet must not name a file that no longer exists.
allowlisted_files=$(grep -E '^"src/[^"]+" = [0-9]+$' "$ratchet" | sed -E 's/^"([^"]+)" = ([0-9]+)$/\1 \2/')

listed_paths=""
old_ifs=$IFS
IFS='
'
for row in $allowlisted_files; do
  file=$(echo "$row" | cut -d' ' -f1)
  ceiling=$(echo "$row" | cut -d' ' -f2)
  listed_paths="$listed_paths $file"

  if [ ! -f "$file" ]; then
    echo "check-size-and-complexity: ratchet names $file but no such file exists"
    fail=1
    continue
  fi

  lines=$(wc -l < "$file" | tr -d ' ')
  if [ "$lines" -gt "$ceiling" ]; then
    echo "check-size-and-complexity: $file has $lines lines, exceeds its ratchet ceiling of $ceiling"
    fail=1
  fi
done
IFS=$old_ifs

# Every other file under src/ is capped by the flat limit.
for file in $(find src -name '*.rs' | sort); do
  case " $listed_paths " in
    *" $file "*) continue ;;
  esac

  lines=$(wc -l < "$file" | tr -d ' ')
  if [ "$lines" -gt "$flat_limit" ]; then
    echo "check-size-and-complexity: $file has $lines lines, exceeds the flat limit of $flat_limit (add it to tools/size-ratchet.toml only if splitting it further is not the answer)"
    fail=1
  fi
done

if [ "$fail" -eq 0 ]; then
  echo "check-size-and-complexity: file sizes, clippy exemption counts and the shipped-code lint policy are within the ratchet"
fi
exit "$fail"
