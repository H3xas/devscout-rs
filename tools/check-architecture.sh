#!/bin/sh
# Keep canonical rows for recursive src/ Rust modules, top-level tests/*.rs,
# immediate tests/ support folders and fixtures/ folders. Add, move or remove
# their rows in the same change as their paths; CI checks both directions.
set -eu

cd "$(dirname "$0")/.."
export LC_ALL=C
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' 0
trap 'exit 1' HUP INT TERM

for root in src tests fixtures; do
  if [ ! -d "$root" ]; then
    echo "check-architecture: cannot inventory $root" >&2
    exit 1
  fi
done
find src -type f -name '*.rs' > "$scratch/source"
find tests ! -path tests -prune -type f -name '*.rs' > "$scratch/tests"
find fixtures ! -path fixtures -prune -type d > "$scratch/fixtures"
find tests ! -path tests -prune -type d > "$scratch/support"
cat "$scratch/source" "$scratch/tests" > "$scratch/inventory"
awk '{ print $0 "/" }' "$scratch/fixtures" "$scratch/support" >> "$scratch/inventory"
sort "$scratch/inventory" > "$scratch/sorted"

awk '
function trim(s) { sub(/^[[:space:]]+/, "", s); sub(/[[:space:]]+$/, "", s); return s }
function invalid(row) {
    print "ARCHITECTURE.md:" FNR ": invalid architecture row: " row
    fail = 1
}
FILENAME == ARGV[1] { expected[$0] = 1; next }
{
    line = $0
    if (match(line, /^ ? ? ?(```+|~~~+)/)) {
        table = 0
        marker = substr(line, RSTART, RLENGTH)
        sub(/^ */, "", marker)
        tail = substr(line, RLENGTH + 1)
        if (!fence) { fence = substr(marker, 1, 1); width = length(marker) }
        else if (substr(marker, 1, 1) == fence && length(marker) >= width && trim(tail) == "") fence = ""
        next
    }
    if (fence) next
    if (line !~ /\|/) { table = 0; next }
    if (line ~ /^[[:space:]]*\|/) table = 1
    else if (!table) next
    count = split(line, cells, /\|/)
    first = (trim(cells[1]) == "" ? 2 : 1)
    cell = trim(cells[first])
    attempt = cell
    gsub(/\\/, "/", attempt)
    if (attempt !~ /(^|[^[:alnum:]_])(src|tests|fixtures)(\/|`|[[:space:]]|$)/) next
    if (first != 2 || cell !~ /^`[^`]+`$/ || count < 5 || trim(cells[count]) != "") {
        invalid(line); next
    }
    path = substr(cell, 2, length(cell) - 2)
    kind = (path ~ /^src\/([[:alnum:]_-]+\/)*[[:alnum:]_.-]+\.rs$/ ||
            path ~ /^tests\/[[:alnum:]_.-]+\.rs$/ ||
            path ~ /^(tests|fixtures)\/[[:alnum:]_-]+\/$/)
    if (!kind || path ~ /(^|\/)\.\.?($|\/)/ || path ~ /\/\// ||
        trim(cells[3]) == "" || trim(cells[4]) == "") {
        invalid(line); next
    }
    if (++seen[path] > 1) { print "ARCHITECTURE.md: duplicate row for " path; fail = 1 }
    if (!(path in expected)) { print "ARCHITECTURE.md: stale row for " path; fail = 1 }
}
END {
    for (path in expected) if (!(path in seen)) {
        print "ARCHITECTURE.md: no row for " path
        fail = 1
    }
    if (!fail) print "check-architecture: source modules, integration tests, test support and fixture folders have exactly one row"
    exit fail
}' "$scratch/sorted" ARCHITECTURE.md
