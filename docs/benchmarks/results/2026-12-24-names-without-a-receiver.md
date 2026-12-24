# C# names without a receiver — 2026-12-24

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](../contact.md).

What 0.11.1 adds to the graph of the pinned C# corpus when it records calls written `M(…)` and
fields, properties and constants read as `Name`, checked against the compiler. The rules are in
[Names without a receiver](../../explanation/resolution.md#names-without-a-receiver).

> **One corpus, one run.** The mapper and the scorer are deterministic, so a second run gives the
> same counts. The figures say nothing about another code base.

## Setup

| Item | Value |
|---|---|
| Corpus | MassTransit/MassTransit @ `855cf1752c94ca9498e0c45ce8d09fdc9e957dd6`, 5,634 files mapped |
| Base build | 0.11.0 |
| Truth | `tools/scout-semantic`, 56 units loaded, 0 failed, `-p:TargetFrameworks=net9.0` |
| Truth file | 139,406 records, SHA256 `abd2aca0b5386cff41902b9dc9f11c3a18f0e646ff2d0a814d870aac06b964a3` |
| Earlier truth file | 112,190 records, SHA256 `f9b579f0629a0b930f37723edab102d0a185fc07971582988cc4272e82f5c3a6` |

The truth file has a new record shape, `name`, for a bare read of a field, property or constant.
Without its 27,216 `name` lines, the new file is byte-identical to the earlier one.

```sh
bench/semantic.sh bench/corpora/csharp MassTransit.sln -p:TargetFrameworks=net9.0
python3 bench/own_member_calls.py --refs refs.jsonl --units units.jsonl \
  --before base/graph.json --after head/graph.json --wrong wrong.jsonl
```

The calls were scored on a build with calls alone, and the reads against that build.

## Added precise rows

| Part | Added | Right | Wrong | Precision of the added rows | Lost base rows |
|---|---|---|---|---|---|
| Calls | 7,235 | 7,230 | 5 | 0.999309 | 0 |
| Reads | 27,112 | 27,108 | 4 | 0.999852 | 0 |
| Both | 34,347 | 34,338 | 9 | 0.999738 | 0 |

Over all precise rows, precision goes from 0.996835 (31,177 of 31,276) to 0.998354 (65,515 of
65,623).

Two independent sources judge the reads: the `name` records, and the `compiler-facts` output with
the source text around each name. They give the same verdict on all 65,623 precise rows. No added
row stands on a name that is only written. A reader who had seen neither the scorer nor its results
checked 50 random `name` records and 50 random added rows by hand, and found all 100 right.

## How many uses are found

| Use | In-graph sites | Found by 0.11.0 | Found now |
|---|---|---|---|
| Call without a receiver | 7,859 | 0 | 7,196 (0.916) |
| Read without a receiver | 27,209 | 142 | 26,451 (0.972) |

These are separate figures. The headline recall counts sites with a written receiver only. It keeps
its 57,607 sites and does not move: 0.530 precise, 0.576 with `ext`, 0.664 with all tiers.

## What is still missing

Of the 758 missed reads, 378 stand before a `.` and share the name of a type, 288 are a delegate
member that is called, 36 are constants in a pattern, 11 are enum members inside their own enum, and
45 have another cause, such as a member that a nearer type may hide. Of the 663 missed calls, 245 go
through a delegate value, whose compiler target is `Invoke`. The others are mostly calls that C#
decides by argument type, or whose owner is not proven.

## The nine wrong rows

| File | Line | Name | Cause |
|---|---|---|---|
| `src/MassTransit.Abstractions/Internals/Extensions/TaskExtensions.cs` | 30, 62 | `RegisterTask` | `#if` branch |
| `src/MassTransit.Abstractions/NewId/NewId.cs` | 594 | `FromByteArray` | `#if` branch |
| `src/MassTransit/Logging/Monitoring/LogContextInstrumentationExtensions.cs` | 400 | `TryConfigure` | `#if` branch |
| `src/MassTransit/Serialization/MemoryMessageBody.cs` | 34 | `GetBytes` | `#if` branch |
| `src/Persistence/MassTransit.MartenIntegration/MartenIntegration/Saga/MartenSagaRepositoryContextFactory.cs` | 78 | `_documentStore` | `#if` branch |
| `src/Transports/MassTransit.SqlTransport.PostgreSql/SqlTransport/PostgreSql/PostgresDbConnectionContext.cs` | 91 | `_hostSettings` | `#if` branch |
| `src/Transports/MassTransit.SqlTransport.SqlServer/SqlTransport/SqlServer/SqlServerDbConnectionContext.cs` | 81 | `_hostSettings` | `#if` branch |
| `tests/MassTransit.Tests/FaultPoly_Specs.cs` | 51 | `InputQueueSendEndpoint` | two projects declare one test class name |

In the first eight rows, the compiler built the other branch of an `#if`, so it has no record for the
line. devscout reads the branch that is live when no symbol is defined. The rows count as wrong.

## Older builds on both truth files

The graphs of 0.10.0 and 0.11.0 were scored against the earlier and the new file. The precise and
`ext` tiers, recall and the leak count are the same. In the `guess` tier, two rows of each build
become right (0.567055 to 0.567277 for 0.10.0, 0.566970 to 0.567192 for 0.11.0), because the new
file has a record for those reads.

The external-receiver leak no longer counts an edge that a `bare` or `name` record confirms. The
0.11.0 graph has 932 leaks under both rules, and the new graph has 932 as well.

## Rust calls on `self`

`bench/rust_edges.py` compared both builds with `rust-analyzer 1.97.1` on this repository at
`fd1c902073ba612f8c3fb154f0969df4468b9c08`. The new build adds 905 call edges in Rust files, all
confirmed, and one site with two candidates, one of them the right target. It loses none. Call
precision stays at 0.9995 with the same 14 unconfirmed edges. The recall of that script counts path
calls only, so it does not move.

## Cost

Median of four rounds in rotating order on the same corpus, with the range in brackets. The build is
the source of this change before its last commit.

| Step | 0.11.0 | With calls and reads | Ratio |
|---|---|---|---|
| `map .`, cold, instructions | 110.10 G (109.84 to 110.22) | 128.96 G (128.61 to 129.51) | 1.171 |
| `find "message urn"`, instructions | 3.224 G (3.218 to 3.240) | 3.704 G (3.692 to 3.717) | 1.149 |
| Index size in bytes | 134,425,667 | 163,108,510 | 1.213 |

Most of the map cost is the syntax lookup for each bare name and the candidate records it writes.
`find` costs more because it loads a larger `graph.json`.

## Corrections

- 2026-12-24 — metadata: Published the results.
