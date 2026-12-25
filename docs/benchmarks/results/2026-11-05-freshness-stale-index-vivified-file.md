# Stale-index latency after a vivified file — 2026-11-05

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](../contact.md).

What a query costs on a tree whose Git index is stale for every tracked file. The private read
runs Git on a snapshot. If only stat data and the permitted extensions changed, the read keeps the
snapshot. If something else changed, the read drops it. The script is
[`bench/freshness-latency.sh --stale-index`](../../../bench/freshness-latency.sh). The corpus and
its pin are in [`bench/corpus.lock`](../../../bench/corpus.lock).

## Setup

| Item | Value |
|---|---|
| Corpus | `typescript`, nrwl/nx at `1ce5e91f5ec13cf8812f3e67e1fae33079336876` (tag 22.5.4), 10,444 tracked files |
| Seed | `createProjectGraphAsync` |
| Branch arm | release build of `fix/sparse-checkout-status-after-vivified-file` |
| Baseline arm | release build of tag `v0.10.0`, same toolchain and lock file |
| Timer | one timed first query, then blocks of `hyperfine --warmup 5 --runs 20` over `devscout refs <seed> --json` |
| Statistic | the median of 60 measured times for each state, pooled from three blocks |
| Machine | Apple M2 Max, macOS 26.2, arm64, Git 2.39.5 |

Each arm has its own registry, content store and copy of the clone. Each copy gets its Git index
refreshed once and is then mapped. The branch runs in two copies of the clone: one stays
refreshed, and one is made stale.

## States

- **refreshed**: the clone is mapped, and its index matches the stat data of every file.
- **stale**: every tracked file gets a new modification time and keeps its bytes. No Git command
  writes the index, so all 10,444 entries are stale. If the touch leaves the index fresh, the
  script stops.

## Why the arms alternate

The first version of this measurement timed the refreshed state and then, minutes later, the stale
state. This machine changes speed between those two moments with no change of state. One arm held
in the refreshed state gave these medians in six blocks of 30 runs, in order:

| Block | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| Refreshed, before the touch (ms) | 228.3 | 222.8 | 269.4 | 244.2 | 310.3 | 284.9 |
| Stale, after the touch (ms) | 305.3 | 294.3 | 283.0 | 311.5 | 267.0 | 273.2 |
| Refreshed again, later (ms) | 285.7 | 296.8 | 308.1 | 308.3 | 306.0 | 311.0 |

The same unchanged refreshed state measured 222.8 ms early and 311.0 ms later. The stale state,
measured between those moments, stays in the same band as the later refreshed state. The state
change therefore costs nothing measurable, and the time of the measurement moved the figure by
about a third. A ratio of two states measured minutes apart can cross the 1.25 bound through this
drift alone.

The script now alternates a refreshed block and a stale block in the same copy of the clone and
pools the samples of each state. Both states see the same load and the same thermal state.

## Results

Three runs of the alternating protocol on the same machine, in order. Each run is 60 measured
queries for each state, in three blocks of 20.

| Run | Refreshed median | Stale median | Ratio | Exit |
|---|---|---|---|---|
| 1 | 255.6 ms | 251.3 ms | 0.983 | 0 |
| 2 | 273.9 ms | 273.8 ms | 1.000 | 0 |
| 3 | 279.5 ms | 295.9 ms | 1.059 | 0 |

The block medians of the three runs:

| Run | Refreshed blocks (ms) | Stale blocks (ms) |
|---|---|---|
| 1 | 256.2, 250.9, 257.2 | 248.9, 258.3, 241.2 |
| 2 | 287.1, 272.5, 268.9 | 241.7, 320.1, 273.8 |
| 3 | 273.0, 302.7, 274.3 | 311.9, 295.9, 240.5 |

The first stale query cost 2761.2, 3415.9 and 2816.9 ms in the three runs. The stale state
answered `fresh` in every run. The baseline arm's stale median was 879.1, 981.4 and 872.3 ms.

The earlier protocol, which timed the two states one after the other, gave these three runs on the
same machine and corpus:

| Run | Refreshed median | Stale median | Ratio | Exit |
|---|---|---|---|---|
| 1 | 365.1 ms | 461.3 ms | 1.263 | 1 |
| 2 | 306.5 ms | 307.1 ms | 1.002 | 0 |
| 3 | 303.5 ms | 273.5 ms | 0.901 | 0 |

That run 1 stopped on the ratio bound. Its stale measurement came after its refreshed measurement,
and the drift shown above is the cause.

## What this bounds

The bound is 1.25 times the refreshed median of the same build. The first query after a stale
write re-hashes the stale files. The queries after it run Git on a snapshot of the private copy,
keep it because only stat data changed, and answer from it. The baseline re-hashes the stale files
on each query, because its status read cannot keep what Git refreshed.

Each read pays for one copy of the index and one comparison. That cost lands on both states, so it
raises both medians and moves their ratio towards one. The figures are specific to this corpus,
this seed and this machine.

## Corrections

- 2026-12-16 — metadata: Added benchmark contact and corrections history.
