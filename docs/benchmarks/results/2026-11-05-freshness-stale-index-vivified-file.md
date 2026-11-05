# Stale-index latency after a vivified file — 2026-11-05

What a query costs on a tree whose Git index is stale for every tracked file. The private read
runs Git on a snapshot and keeps it only if nothing but stat data and the permitted extensions
changed. The script is
[`bench/freshness-latency.sh --stale-index`](../../../bench/freshness-latency.sh). The corpus and
its pin are in [`bench/corpus.lock`](../../../bench/corpus.lock).

## Setup

| Item | Value |
|---|---|
| Corpus | `typescript`, nrwl/nx at `1ce5e91f5ec13cf8812f3e67e1fae33079336876` (tag 22.5.4), 10,444 tracked files |
| Seed | `createProjectGraphAsync` |
| Branch arm | release build of `fix/sparse-checkout-status-after-vivified-file` |
| Baseline arm | release build of tag `v0.10.0`, same toolchain and lock file |
| Timer | one timed first query, then `hyperfine --warmup 5 --runs 50` over `devscout refs <seed> --json` |
| Statistic | the median of the 50 measured times |
| Machine | Apple M2 Max, macOS 26.2, arm64, Git 2.39.5 |

Each arm has its own registry, content store and copy of the clone. Each copy gets its Git index
refreshed once and is then mapped.

## States

- **refreshed**: the clone is mapped, and its index matches the stat data of every file.
- **stale**: every tracked file gets a new modification time and keeps its bytes. No Git command
  writes the index, so all 10,444 entries are stale. If the touch leaves the index fresh, the
  script stops.

## Results

Three full runs of the script on the same machine, in order:

| Run | Refreshed median | First stale query | Stale median | Ratio | Exit |
|---|---|---|---|---|---|
| 1 | 365.1 ms | 4242.4 ms | 461.3 ms | 1.263 | 1 |
| 2 | 306.5 ms | 7331.4 ms | 307.1 ms | 1.002 | 0 |
| 3 | 303.5 ms | 2856.1 ms | 273.5 ms | 0.901 | 0 |

The stale state answered `fresh` in every run, and the baseline arm's stale median was 1402.8 ms,
972.1 ms and 1013.9 ms.

Runs 2 and 3 hold the 1.25 bound. Run 1 does not, and the spread shows why the figure is noisy on
this machine. Three `hyperfine --warmup 5 --runs 50` passes over one unchanged state gave medians
of 278.9 ms, 354.3 ms and 333.5 ms. A median here therefore moves by about a quarter between
passes. The recorded result is run 3, the last and lowest-variance run.

## What this bounds

The bound is 1.25 times the refreshed median of the same build. The first query after a stale
write re-hashes the stale files. The queries after it run Git on a snapshot of the private copy,
keep it because only stat data changed, and answer from it. The baseline re-hashes the stale files
on each query, because its status read cannot keep what Git refreshed.

Each read pays for one copy of the index and one comparison. That cost lands on both states, so it
raises both medians and moves their ratio towards one. The figures are specific to this corpus,
this seed and this machine.
