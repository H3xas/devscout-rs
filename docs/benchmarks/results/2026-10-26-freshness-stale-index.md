# Stale-index latency — 2026-10-26

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](../contact.md).

What a query costs on a tree whose Git index is stale for every tracked file, and no Git command
refreshes it. The script is
[`bench/freshness-latency.sh --stale-index`](../../../bench/freshness-latency.sh). The corpus and
its pin are in [`bench/corpus.lock`](../../../bench/corpus.lock).

## Setup

| Item | Value |
|---|---|
| Corpus | `typescript`, nrwl/nx at `1ce5e91f5ec13cf8812f3e67e1fae33079336876` (tag 22.5.4), 10,444 tracked files |
| Seed | `createProjectGraphAsync` |
| Branch arm | release build of `fix/private-status-index` |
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

| Measurement | Branch | Baseline |
|---|---|---|
| Refreshed median | 191.0 ms | not measured |
| First stale query | 681.5 ms | 680.0 ms |
| Stale median after the first | 195.0 ms | 637.0 ms |

The stale median of the branch is 1.021 times its refreshed median. The stale state answered
`fresh`. After the run, the real index of the branch arm still had 10,444 stale entries, and its
private copy had none.

## What this bounds

The bound is 1.25 times the refreshed median of the same build, and the branch holds it. The
first query after a stale write still re-hashes the stale files. The queries after it read the
private copy that the first query refreshed. The baseline re-hashes the stale files on each query,
because its status read cannot keep what Git refreshed.

The first read after each rewrite of the real index pays the re-hash again, because a rewrite
names a new private copy. Three cases take the shared read and keep the baseline cost. The first
is an environment with `GIT_INDEX_FILE`, `GIT_DIR`, `GIT_WORK_TREE` or `GIT_COMMON_DIR` set. The
second is an artifact directory that devscout cannot write. The third is a platform other than
Unix. The figures are specific to this corpus, this seed and this machine.

## Corrections

- 2026-12-16 — metadata: Added benchmark contact and corrections history.
