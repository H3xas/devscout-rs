#!/bin/sh
set -eu

checker=$(CDPATH='' cd "$(dirname "$0")" && pwd)/check-architecture.sh
cd "$(dirname "$checker")/.."
. tools/test-temp.sh
scratch=$work
runs=0
fixtures=0

check() {
  wanted=$1
  diagnostic=$(python3 -c 'import sys; print(ascii(sys.argv[1])[1:-1])' "$2")
  git -C "$tree" add -A
  status=0
  sh "$tree/tools/check-architecture.sh" > "$scratch/output" 2>&1 || status=$?
  runs=$((runs + 1))
  if [ "$status" -ne "$wanted" ] || ! grep -qF "$diagnostic" "$scratch/output"; then
    echo "check-architecture-selftest: $label expected exit $wanted and $diagnostic, got $status" >&2
    cat "$scratch/output" >&2
    exit 1
  fi
  if [ "$wanted" -ne 0 ] && grep -qF 'check-architecture: source modules' "$scratch/output"; then
    echo "check-architecture-selftest: $label claimed success after failure" >&2
    exit 1
  fi
}

fresh() {
  label=$1
  fixtures=$((fixtures + 1))
  tree="$scratch/tree.$fixtures"
  mkdir "$tree"
  mkdir -p "$tree/tools" "$tree/src/nested" "$tree/tests/sample/deep" \
    "$tree/tests/data" "$tree/fixtures/sample/deep"
  cp "$checker" "$tree/tools/check-architecture.sh"
  cp "$(dirname "$checker")/check-architecture.py" "$(dirname "$checker")/preflight_input.py" "$tree/tools/"
  git -C "$tree" init -q
  touch "$tree/src/nested/item.rs" "$tree/tests/sample.rs" \
    "$tree/tests/sample/deep/child.rs" "$tree/fixtures/sample/deep/child.rs"
  touch "$tree/tests/data/.keep"
  cat > "$tree/ARCHITECTURE.md" <<'EOF'
# Architecture

| Path | Responsibility | Invariant |
| --- | --- | --- |
| `src/nested/item.rs` | Source module. | Nested modules have rows. |
| `tests/sample.rs` | Integration suite. | Same-stem folders are distinct. |
| `fixtures/sample/` | Input tree. | Nested files belong to the folder. |
| `tests/sample/` | Split modules. | Children need no individual row. |
| `tests/data/` | Test inputs. | Data folders have rows too. |

A prose reference to `tests/absent.rs` is not a row.

A prose reference to `src/absent.rs` | with a pipe is not a table.

````markdown
| `tests/absent.rs` | Example. | Not a declaration. |
```
| `src/absent.rs` | Example. | Still inside the longer fence. |
````
~~~markdown
| `fixtures/absent/` | Example. | Not a declaration. |
~~~
EOF
  check 0 'exactly one row'
}

replace_row() {
  awk -v path="$path" -v replacement="$replacement" '
    index($0, "| `" path "` |") == 1 { print replacement; next }
    { print }
  ' "$tree/ARCHITECTURE.md" > "$scratch/map"
  cp "$scratch/map" "$tree/ARCHITECTURE.md"
}

for path in src/nested/item.rs tests/sample.rs fixtures/sample/ tests/sample/; do
  case "$path" in
    src/*) absent=src/nested/absent.rs ;;
    tests/*.rs) absent=tests/absent.rs ;;
    fixtures/*) absent=fixtures/absent/ ;;
    *) absent=tests/absent/ ;;
  esac
  for mutation in missing stale duplicate malformed removed renamed; do
    fresh "$path $mutation"
    case "$mutation" in
      missing)
        replacement="A prose reference to \`$path\` cannot supply a row."
        replace_row
        check 1 "$path" ;;
      stale)
        printf '| `%s` | Absent path. | Stale declarations fail. |\n' "$absent" >> "$tree/ARCHITECTURE.md"
        check 1 "$absent" ;;
      duplicate)
        printf '\n## Another area\n\n| Path | Responsibility | Invariant |\n| --- | --- | --- |\n| `%s` | Duplicate. | Cross-table duplicates fail. |\n' "$path" >> "$tree/ARCHITECTURE.md"
        check 1 "duplicate row for $path" ;;
      malformed)
        printf '| %s | Unquoted. | A valid row cannot mask this. |\n' "$path" >> "$tree/ARCHITECTURE.md"
        check 1 'invalid architecture row' ;;
      removed)
        rm -rf "${tree:?}/${path:?}"
        check 1 "stale row for $path" ;;
      renamed)
        mv "$tree/$path" "$tree/$absent"
        check 1 "$path"
        replacement="| \`$absent\` | Renamed path. | The row follows the move. |"
        replace_row
        check 0 'exactly one row' ;;
    esac
  done
done

for cell in \
  'src/nested/item.rs' \
  '`src\nested\item.rs`' \
  '`tests\sample.rs`' \
  '`fixtures\sample\`' \
  '`src/nested/item.rs' \
  '``src/nested/item.rs``' \
  '`src/nested/item.rs` and `tests/sample.rs`' \
  '`./src/nested/item.rs`' \
  '`src/nested/../item.rs`' \
  '`src//nested/item.rs`' \
  '`src/nested/`' \
  '`src/nested/item.txt`' \
  '`tests/deep/child.rs`' \
  '`tests/sample.rs/`' \
  '`tests/sample`' \
  '`fixtures/sample`' \
  '`fixtures/sample/file.rs`' \
  '`fixtures/sample/deep/`'; do
  fresh "malformed $cell"
  printf '| %s | Invalid path. | Refuse rather than normalize. |\n' "$cell" >> "$tree/ARCHITECTURE.md"
  check 1 'invalid architecture row'
  check 1 "$cell"
done

for mutation in responsibility invariant no-leading-pipe no-trailing-pipe missing-map missing-root; do
  fresh "$mutation"
  path=tests/sample.rs
  case "$mutation" in
    responsibility) replacement='| `tests/sample.rs` |   | Nonempty invariant. |'; replace_row ;;
    invariant) replacement='| `tests/sample.rs` | Nonempty responsibility. |   |'; replace_row ;;
    no-leading-pipe) replacement='`tests/sample.rs` | Suite. | No leading delimiter. |'; replace_row ;;
    no-trailing-pipe) replacement='| `tests/sample.rs` | Suite. | No trailing delimiter.'; replace_row ;;
    missing-map) rm "$tree/ARCHITECTURE.md" ;;
    missing-root) rm -rf "$tree/src" ;;
  esac
  case "$mutation" in
    missing-map) check 2 'ARCHITECTURE.md' ;;
    missing-root) check 2 'cannot inventory src' ;;
    *) check 1 'invalid architecture row' ;;
  esac
done

fresh 'root-named immediate folders'
mkdir -p "$tree/tests/tests/deep" "$tree/fixtures/fixtures/deep"
touch "$tree/tests/tests/deep/.keep" "$tree/fixtures/fixtures/deep/.keep"
printf '| `tests/tests/` | Split tests. | Only the immediate folder has a row. |\n| `fixtures/fixtures/` | Fixture tree. | Nested folders need no row. |\n' >> "$tree/ARCHITECTURE.md"
check 0 'exactly one row'

fresh 'empty added inventories'
rm -rf "$tree/tests" "$tree/fixtures"
mkdir "$tree/tests" "$tree/fixtures"
printf '| `src/nested/item.rs` | Source module. | Source coverage stays required. |\n' > "$tree/ARCHITECTURE.md"
check 0 'exactly one row'
echo "check-architecture-selftest: $runs assertions passed"
