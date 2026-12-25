# Status conversion-input latency — 2026-11-05

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](../contact.md).

A kept private status copy records the attributes, configuration, environment and Git executable
that can change how Git hashes a stale tracked file. Later reads validate that record before
using the copy. This measures the unchanged-input path on the pinned reference corpus.

## Setup

| Item | Value |
|---|---|
| Corpus | `typescript`, nrwl/nx at `1ce5e91f5ec13cf8812f3e67e1fae33079336876` |
| Seed | `createProjectGraphAsync` |
| Measured build | Release build of `be1842ec3f2a3c5f1cac39d97689d31a6453b052` |
| Platform | macOS 26.2, arm64, Apple Git 2.39.5 |
| Statistic | Pooled median of three alternating blocks of 20 timed queries per state |
| Warmup | Five queries before each block |

The unmodified [`freshness-latency.sh`](../../../bench/freshness-latency.sh) protocol gives each
state its own clone and stores. The stale state changes tracked-file times while preserving
bytes, then measures queries after the first. The baseline is the script's release build of
`v0.10.0`; the recorded run reused that binary through the script's optional baseline argument.

```sh
sh bench/freshness-latency.sh --stale-index bench/clones/typescript
```

The corpus pin is in [`bench/corpus.lock`](../../../bench/corpus.lock).

## Results

| Measurement | Median |
|---|---|
| Refreshed index | 330.6 ms |
| Stale index, after the first query | 341.7 ms |
| Stale / refreshed | 1.034 |

The ratio is within the 1.25 bound. The stale state reports `fresh`.

## Scope

These figures cover this corpus, seed and platform, with unchanged recorded inputs. The first
read after an input change, inputs that cannot be captured, alternating environments and changes
to a filter program without a recorded-input change have separate costs or limits described in
[limitations](../../limitations.md). The real Git index remains untouched by private status reads.

## Corrections

- 2026-12-16 — metadata: Added benchmark contact and corrections history.
