#!/bin/sh
# What a query pays for certifying a dirty index, measured against the previous
# release in the same state.
#
# Usage: bench/freshness-latency.sh [--stale-index] <corpus-clone> [baseline-binary]
#
#   --stale-index     measure the stale-index state below instead of the clean
#                     and dirty states
#   <corpus-clone>    a clone made by bench/clone-corpus.sh (pinned, no remote)
#   [baseline-binary] the binary to compare against; when omitted, a release
#                     build of the v0.9.0 tag (v0.10.0 with --stale-index) is
#                     made under bench/out/
#
# Protocol, both states:
#   clean -- map the clone, then measure `refs <seed> --json`
#   dirty -- append one fixed comment line to the first 1,000 `.ts` files by
#            sorted path, map, append a second line to the first 100 of them,
#            then measure the same way
#
# Each arm gets its own state directory (registry and content store) and its own
# copy of the clone, so neither can read the other's index. p95 is the
# nearest-rank 190th of the 200 measured times.
#
# The run fails (non-zero) when the dirty-state p95 is more than 50 ms above the
# baseline's, when the clean-state p95 is more than 10 ms above it, when the
# dirty state does not report `stale`, or when either arm's run fails.
#
# Protocol, --stale-index:
#   refreshed -- map the clone, then take the median of `refs <seed> --json`
#   stale     -- give every tracked file a new modification time with the same
#                bytes, so the Git index is stale for the whole tree and no Git
#                command refreshes it; time the first query alone, then take
#                the median of the queries after it, in both arms
#
# The two states of the branch run in two copies of the clone and their blocks
# alternate, refreshed then stale, so both arms are timed under the same load
# and the same thermal state. A run that times one state after the other can
# differ by about a third between its first and its last block with no change of
# state, and that drift alone can cross the ratio bound. A block is
# `stale_block_runs` queries, and the median of each state pools the samples of
# its blocks.
#
# In the clean and dirty states a median is of 50 measured times. The
# stale-index run fails (non-zero) when the branch's stale median is more than
# 1.25 times its own refreshed median, when the stale state does not report
# `fresh`, or when either arm's run fails.

set -eu

seed='createProjectGraphAsync'

mode=states
if [ "${1:-}" = "--stale-index" ]; then
	mode=stale-index
	shift
fi

if [ "$#" -lt 1 ]; then
	echo "usage: $0 [--stale-index] <corpus-clone> [baseline-binary]" >&2
	exit 2
fi

clone="$1"
baseline_arg="${2:-}"

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
work="$repo_root/bench/out/freshness-latency"
rounds=200
warmup=20
dirty_files=1000
second_pass=100
dirty_budget_ms=50
clean_budget_ms=10
stale_rounds=50
stale_warmup=5
stale_blocks=3
stale_block_runs=20
stale_ratio_bound=1.25
baseline_tag=v0.9.0
if [ "$mode" = stale-index ]; then
	baseline_tag=v0.10.0
fi

if [ ! -d "$clone" ]; then
	echo "no corpus clone at $clone" >&2
	exit 2
fi

rm -rf "$work"
mkdir -p "$work"

echo "building the branch's release binary"
(cd "$repo_root" && cargo build --release --locked >/dev/null)
branch_bin="$repo_root/target/release/devscout"

if [ -n "$baseline_arg" ]; then
	baseline_bin="$baseline_arg"
else
	echo "building the $baseline_tag release binary for the baseline arm"
	mkdir -p "$work/baseline-src"
	(cd "$repo_root" && git archive "$baseline_tag") | tar -x -C "$work/baseline-src"
	(cd "$work/baseline-src" && cargo build --release --locked >/dev/null)
	baseline_bin="$work/baseline-src/target/release/devscout"
fi

# The first `dirty_files` TypeScript files by sorted path, skipping the
# directories the walk skips. Written to a file so both arms touch exactly the
# same set.
list_dirty() {
	root="$1"
	out="$2"
	find "$root" -type f -name '*.ts' \
		-not -path '*/node_modules/*' -not -path '*/.git/*' -not -path '*/.scout/*' \
		-not -path '*/bin/*' -not -path '*/obj/*' -not -path '*/dist/*' \
		-not -path '*/coverage/*' -not -path '*/.next/*' -not -path '*/target/*' \
		| sed "s|^$root/||" | LC_ALL=C sort | head -n "$dirty_files" >"$out"
}

prepare_arm() {
	arm="$1"
	bin="$2"
	arm_dir="$work/$arm"
	mkdir -p "$arm_dir/state"
	cp -R "$clone" "$arm_dir/repo"
	rm -rf "$arm_dir/repo/.git/scout"
	# `cp -R` gives every copied file a newer mtime than the copied index, so a
	# plain `git status` here both settles that and lets Git write the refreshed
	# index back -- the state a working tree is normally in. Without it, the arm
	# that cannot write the index (the one whose queries pass
	# `--no-optional-locks`) would be timed against a tree nobody would ever
	# query.
	(cd "$arm_dir/repo" && git status --porcelain --untracked-files=all -- . >/dev/null)

	map_arm "$arm" "$bin"
	# The seed must resolve in this corpus, or every run measures a zero-hit
	# answer and the comparison means nothing.
	(cd "$arm_dir/repo" && HOME="$arm_dir/state" \
		SCOUT_REGISTRY="$arm_dir/state/repos.json" \
		SCOUT_CONTENT_DB="$arm_dir/state/content.db" \
		"$bin" refs "$seed" >/dev/null)
}

map_arm() {
	arm="$1"
	bin="$2"
	arm_dir="$work/$arm"
	(cd "$arm_dir/repo" && HOME="$arm_dir/state" \
		SCOUT_REGISTRY="$arm_dir/state/repos.json" \
		SCOUT_CONTENT_DB="$arm_dir/state/content.db" \
		"$bin" map . >/dev/null)
}

measure_pass() {
	arm="$1"
	bin="$2"
	state="$3"
	json="$4"
	arm_dir="$work/$arm"
	(cd "$arm_dir/repo" && hyperfine --warmup "$warmup" --runs "$rounds" \
		--export-json "$json" \
		"env HOME=$arm_dir/state SCOUT_REGISTRY=$arm_dir/state/repos.json SCOUT_CONTENT_DB=$arm_dir/state/content.db $bin refs $seed --json" \
		>/dev/null 2>&1)
	python3 -I - "$json" <<'PY'
import json, math, sys
# One measurement per run; the nearest-rank p95 is the ceil(0.95 * n)-th value.
data = json.load(open(sys.argv[1]))
times = sorted(m["time_wall_clock"]["value"] for m in data["results"][0]["measurements"])
rank = max(1, math.ceil(0.95 * len(times)))
print(f"{times[rank - 1] * 1000:.1f}")
PY
}

# The first pass over a tree that was only just copied reads cold data and
# competes with whatever the copy is still flushing, so each state is measured
# twice and only the second pass is kept.
measure() {
	arm="$1"
	bin="$2"
	state="$3"
	arm_dir="$work/$arm"
	measure_pass "$arm" "$bin" "$state" "$arm_dir/$state.settle.json" >/dev/null
	measure_pass "$arm" "$bin" "$state" "$arm_dir/$state.json"
}

freshness_state() {
	arm="$1"
	bin="$2"
	arm_dir="$work/$arm"
	(cd "$arm_dir/repo" && HOME="$arm_dir/state" \
		SCOUT_REGISTRY="$arm_dir/state/repos.json" \
		SCOUT_CONTENT_DB="$arm_dir/state/content.db" \
		"$bin" refs "$seed" --json) |
		python3 -I -c 'import json,sys; print(json.dumps(json.load(sys.stdin)["freshness"]))'
}

# Every tracked file gets the current time as its modification time and keeps
# its bytes. No Git command writes the index, so it stays stale for the whole
# tree; a touch that leaves it fresh fails the run rather than measuring nothing.
touch_tracked() {
	arm_dir="$work/$1"
	(cd "$arm_dir/repo" && git ls-files -z) >"$arm_dir/tracked.list"
	python3 -I - "$arm_dir/repo" "$arm_dir/tracked.list" <<'PY'
import os, sys
root, listing = os.fsencode(sys.argv[1]), sys.argv[2]
for rel in open(listing, "rb").read().split(b"\0"):
    if not rel:
        continue
    path = os.path.join(root, rel)
    if os.path.islink(path) or not os.path.isfile(path):
        continue
    os.utime(path, None)
PY
	if (cd "$arm_dir/repo" && git diff-files --quiet); then
		echo "the touch left the $1 arm's index fresh" >&2
		exit 1
	fi
}

# The median, in milliseconds, of `stale_rounds` timed queries after
# `stale_warmup` untimed ones.
measure_median() {
	arm="$1"
	bin="$2"
	json="$3"
	arm_dir="$work/$arm"
	(cd "$arm_dir/repo" && hyperfine --warmup "$stale_warmup" --runs "$stale_rounds" \
		--export-json "$json" \
		"env HOME=$arm_dir/state SCOUT_REGISTRY=$arm_dir/state/repos.json SCOUT_CONTENT_DB=$arm_dir/state/content.db $bin refs $seed --json" \
		>/dev/null 2>&1)
	python3 -I - "$json" <<'PY'
import json, statistics, sys
data = json.load(open(sys.argv[1]))
times = [m["time_wall_clock"]["value"] for m in data["results"][0]["measurements"]]
print(f"{statistics.median(times) * 1000:.1f}")
PY
}

# The wall time, in milliseconds, of one query.
time_one() {
	arm="$1"
	bin="$2"
	arm_dir="$work/$arm"
	(cd "$arm_dir/repo" && python3 -I - "$arm_dir/state" "$bin" "$seed" <<'PY'
import os, subprocess, sys, time
state, binary, seed = sys.argv[1:4]
env = dict(os.environ, HOME=state, SCOUT_REGISTRY=f"{state}/repos.json",
           SCOUT_CONTENT_DB=f"{state}/content.db")
start = time.perf_counter()
subprocess.run([binary, "refs", seed, "--json"], env=env, check=True,
               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print(f"{(time.perf_counter() - start) * 1000:.1f}")
PY
	)
}

# The median, in milliseconds, of one block of `stale_block_runs` timed
# queries after `stale_warmup` untimed ones.
measure_block() {
	arm="$1"
	bin="$2"
	json="$3"
	arm_dir="$work/$arm"
	(cd "$arm_dir/repo" && hyperfine --warmup "$stale_warmup" --runs "$stale_block_runs" \
		--export-json "$json" \
		"env HOME=$arm_dir/state SCOUT_REGISTRY=$arm_dir/state/repos.json SCOUT_CONTENT_DB=$arm_dir/state/content.db $bin refs $seed --json" \
		>/dev/null 2>&1)
	python3 -I - "$json" <<'PY'
import json, statistics, sys
data = json.load(open(sys.argv[1]))
times = [m["time_wall_clock"]["value"] for m in data["results"][0]["measurements"]]
print(f"{statistics.median(times) * 1000:.1f}")
PY
}

# The median, in milliseconds, of every measurement in the given block files.
pooled_median() {
	python3 -I - "$@" <<'PY'
import json, statistics, sys
times = []
for path in sys.argv[1:]:
    data = json.load(open(path))
    times += [m["time_wall_clock"]["value"] for m in data["results"][0]["measurements"]]
print(f"{statistics.median(times) * 1000:.1f}")
PY
}

run_stale_index() {
	touch_tracked branch-stale
	touch_tracked baseline
	# Whole seconds between the touch and the first Git write, so no touched
	# file is as new as the index Git writes and none is read as racily clean.
	sleep 2

	branch_first=$(time_one branch-stale "$branch_bin")
	baseline_first=$(time_one baseline "$baseline_bin")

	block=1
	while [ "$block" -le "$stale_blocks" ]; do
		refreshed_median=$(measure_block branch "$branch_bin" \
			"$work/branch/refreshed.$block.json")
		stale_median=$(measure_block branch-stale "$branch_bin" \
			"$work/branch-stale/stale.$block.json")
		echo "block $block: refreshed $refreshed_median ms, stale $stale_median ms"
		block=$((block + 1))
	done

	branch_refreshed=$(pooled_median "$work"/branch/refreshed.*.json)
	branch_stale=$(pooled_median "$work"/branch-stale/stale.*.json)
	baseline_stale=$(measure_median baseline "$baseline_bin" "$work/baseline/stale.json")
	stale_state=$(freshness_state branch-stale "$branch_bin")

	python3 -I - "$branch_refreshed" "$branch_first" "$branch_stale" "$baseline_first" \
		"$baseline_stale" "$stale_state" "$stale_ratio_bound" <<'PY'
import json, sys
refreshed, first, stale, base_first, base_stale = (float(v) for v in sys.argv[1:6])
state = json.loads(sys.argv[6])
bound = float(sys.argv[7])
ratio = stale / refreshed
print(f"refreshed median: branch {refreshed:.1f} ms")
print(f"stale first query: branch {first:.1f} ms, baseline {base_first:.1f} ms")
print(f"stale median after the first: branch {stale:.1f} ms, baseline {base_stale:.1f} ms")
print(f"stale/refreshed ratio: {ratio:.3f} (bound {bound:.2f})")
print(f"stale-state freshness: {json.dumps(state)}")

failures = []
if state.get("state") != "fresh":
    failures.append(f"the stale-index state must answer fresh, not {state.get('state')!r}")
if ratio > bound:
    failures.append(f"stale median {stale:.1f} ms exceeds {bound:.2f} x the refreshed median {refreshed:.1f} ms")
for failure in failures:
    print(f"FAIL: {failure}")
sys.exit(1 if failures else 0)
PY
}

for arm in branch branch-stale baseline; do
	case "$arm" in
	branch | branch-stale) bin="$branch_bin" ;;
	baseline) bin="$baseline_bin" ;;
	esac
	if [ "$arm" = branch-stale ] && [ "$mode" != stale-index ]; then
		continue
	fi
	prepare_arm "$arm" "$bin"
done

# The copies are on disk but not yet quiet; give the filesystem time to finish
# with them before either arm is timed.
sleep 60

if [ "$mode" = stale-index ]; then
	run_stale_index
	exit $?
fi

branch_clean=$(measure branch "$branch_bin" clean)
baseline_clean=$(measure baseline "$baseline_bin" clean)

dirty_list="$work/dirty-files.txt"
list_dirty "$work/branch/repo" "$dirty_list"
candidate_bytes=$(python3 -I - "$work/branch/repo" "$dirty_list" <<'PY'
import os, sys
root, listing = sys.argv[1], sys.argv[2]
total = 0
for rel in open(listing):
    total += os.path.getsize(os.path.join(root, rel.strip()))
print(total)
PY
)

# Writes one line to each of the first `count` files of the set, in both arms.
append_line() {
	count="$1"
	python3 -I - "$work/branch/repo" "$work/baseline/repo" "$dirty_list" "$count" <<'PY'
import sys
first, second, listing, count = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
line = "// freshness-latency probe\n"
for i, raw in enumerate(open(listing)):
    rel = raw.strip()
    if not rel:
        continue
    for root in (first, second):
        with open(f"{root}/{rel}", "a") as fh:
            fh.write(line)
    if i + 1 >= count:
        break
PY
}

# One line to every file in the set, then the map -- so those bytes are what the
# index certifies -- and only then a second line to the first 100, which is the
# change the query has to notice.
append_line "$dirty_files"
map_arm branch "$branch_bin"
map_arm baseline "$baseline_bin"
append_line "$second_pass"

branch_dirty=$(measure branch "$branch_bin" dirty)
baseline_dirty=$(measure baseline "$baseline_bin" dirty)

dirty_state=$(freshness_state branch "$branch_bin")

python3 -I - "$branch_clean" "$baseline_clean" "$branch_dirty" "$baseline_dirty" \
	"$dirty_state" "$candidate_bytes" "$clean_budget_ms" "$dirty_budget_ms" <<'PY'
import json, sys
branch_clean, baseline_clean, branch_dirty, baseline_dirty = (float(v) for v in sys.argv[1:5])
state = json.loads(sys.argv[5])
bytes_total = int(sys.argv[6])
clean_budget, dirty_budget = float(sys.argv[7]), float(sys.argv[8])

clean_delta = branch_clean - baseline_clean
dirty_delta = branch_dirty - baseline_dirty
print(f"clean  p95: branch {branch_clean:.1f} ms, baseline {baseline_clean:.1f} ms, delta {clean_delta:+.1f} ms")
print(f"dirty  p95: branch {branch_dirty:.1f} ms, baseline {baseline_dirty:.1f} ms, delta {dirty_delta:+.1f} ms")
print(f"dirty-state freshness: {json.dumps(state)}")
print(f"candidate bytes: {bytes_total} ({bytes_total / (1024 * 1024):.2f} MiB)")

failures = []
if state.get("state") != "stale":
    failures.append(f"the dirty state must answer stale, not {state.get('state')!r}")
if dirty_delta > dirty_budget:
    failures.append(f"dirty-state p95 delta {dirty_delta:.1f} ms exceeds {dirty_budget:.0f} ms")
if clean_delta > clean_budget:
    failures.append(f"clean-state p95 delta {clean_delta:.1f} ms exceeds {clean_budget:.0f} ms")
for failure in failures:
    print(f"FAIL: {failure}")
sys.exit(1 if failures else 0)
PY
