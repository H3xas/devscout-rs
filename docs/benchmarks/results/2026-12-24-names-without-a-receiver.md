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
| Truth | `tools/scout-semantic`, 56 units loaded, 0 failed, 2 without outside references ([cause](#1-the-script-by-position)), `-p:TargetFrameworks=net9.0` |
| Truth file | 139,406 records, SHA256 `abd2aca0b5386cff41902b9dc9f11c3a18f0e646ff2d0a814d870aac06b964a3` |
| Earlier truth file | 112,190 records, SHA256 `f9b579f0629a0b930f37723edab102d0a185fc07971582988cc4272e82f5c3a6` |

The truth file has a new record shape, `name`, for a bare read of a field, property or constant.
Without its 27,216 `name` lines, the new file is byte-identical to the earlier one.

```sh
bench/semantic.sh bench/corpora/csharp MassTransit.sln -p:TargetFrameworks=net9.0
dotnet run --project tools/scout-semantic -c Release -- bench/corpora/csharp/MassTransit.sln \
  --root bench/corpora/csharp --emit oracle,compiler-facts --out refs.jsonl \
  --units units.jsonl --names names.jsonl --compiler-facts facts.json -p:TargetFrameworks=net9.0
SCOUT_EDGE_PROVENANCE=edges.jsonl devscout -C bench/corpora/csharp map .
python3 bench/own_member_calls.py --refs refs.jsonl --units units.jsonl \
  --before base/graph.json --after head/graph.json --wrong wrong.jsonl \
  --facts facts.json --names names.jsonl --edges edges.jsonl --shared shared.jsonl
```

## Added precise rows

Three checks looked at these rows. Their figures stand apart, because they do not prove the same:
the script, the script of an earlier version, and a reviewer.

### 1. The script, by position

`bench/own_member_calls.py` judges each added row by position. A graph row has a line and no column,
but `map` can write the position, the step and the target of each row. The `compiler-facts` output
says what the name at that position binds, and `names.jsonl` says from the syntax tree whether it is
read or written. A row is right when the compiler binds a call or a read whose own name stands there
to the member and to the declaration of the row: name, file and number of type parameters. Every
project that compiles the file must say so, and one occurrence proves one row. A row on a write, on
another owner or on a position without a name is wrong, and so is one whose candidates all have
another owner. Any other name that the compiler does not resolve leaves the row not decidable. Every added row counts, and only a right row counts as right.

| Part | Added | Right | Not decidable | Wrong | Lost base rows |
|---|---|---|---|---|---|
| Calls | 6,680 | 6,651 (0.99566) | 24 | 5 | 0 |
| Reads | 27,101 | 27,098 (0.99989) | 0 | 3 | 0 |
| Both | 33,781 | 33,749 (0.99905) | 24 | 8 | 0 |

For the 24 calls the compiler names the method and its type as a candidate, but chooses no overload. A
candidate is no proof. The cause is the compiler run, not the code: `-p:TargetFrameworks=net9.0`
restored every project for that framework, but `MassTransit.Analyzers` is compiled for
`netstandard2.0` and `MassTransit.MartenIntegration.Tests` for `net8.0`. In these 2 of the 56 projects
the compiler had no reference outside the solution.

One limit stays. The facts name a local function like a method of its type, and leave out a name that
binds a local variable. The script sees a missing name when a second project compiles the file, and a
local function by its signature. It cannot see a local function with the name and the signature of a
method of the type. No row is affected here: a scan of the syntax trees at all 33,781 positions found
none with a local function, a local or a parameter of its name in the same member, and no local
function of its name in the same file. No file of this corpus belongs to two projects.

`refs.jsonl` was made without these positions. It holds a record for the line, member and owner of
each of the 33,749 right rows and for none of the 8 wrong ones.

### 2. By line only

An earlier version of the script did not know the positions. It could not decide a row when its line
has another use of the same member and owner, and such a row never counted as right. It took a
candidate as proof when all candidates have one owner.

| Source | Added | Right | Not decidable | Wrong |
|---|---|---|---|---|
| `compiler-facts` and `names.jsonl` | 33,781 | 33,581 (0.99408) | 192 | 8 |
| `refs.jsonl`, which holds a repeated name on one line once | 33,781 | 32,939 (0.97507) | 834 | 8 |

### 3. An independent check of the open rows

A second reviewer, who did not write the code, decided the 192 rows of check 2 and the 24 calls of
check 1. The two sets share no row. Both checks were blind: the reviewer read the source, fixed the
verdicts by a hash, and only then opened the compiler data. No verdict changed after that.

| Set | Rows | Right | Wrong | Not settled |
|---|---|---|---|---|
| Another use of the same member and owner on the line (all reads) | 192 | 192 | 0 | 0 |
| Candidate without a binding (all calls) | 24 | 24 | 0 | 0 |

With these verdicts, the figures of check 1 become:

| Part | Added | Right | Wrong |
|---|---|---|---|
| Calls | 6,680 | 6,675 (0.99925) | 5 |
| Reads | 27,101 | 27,098 (0.99989) | 3 |
| Both | 33,781 | 33,773 (0.99976) | 8 |

The 192 change nothing there, because check 1 already counts each of them as right.

The limits of this check:

- The 192 are the added rows whose line has another use of the same member and owner that is no
  plain read or call without a receiver. A line with several bare reads only, or with the same name
  on another owner, is not among them. Check 1 covers these: each row needs an occurrence of its own
  at its position, and that occurrence must bind the owner of the row.
- In `Bind.cs`, line 29, the graph name `Bind` stands for three types with one, two and three type
  parameters, all in one file. The reviewer counted the row as right, because name and file are
  right. The graph itself does not say which of the three it means. Check 1 compares the number of
  type parameters that `map` writes beside the position, finds the type with two, and counts the row
  as right.
- The reviewer worked from evidence files and a description of how they were made, not from the
  graph.

### The file of a partial type

A row names the type that has the member, and its file is the first part of that type by path, folder
by folder, also when the member stands in another part. 0.11.0 does the same for every reference: 95 of its precise
rows on this corpus name a first part that does not hold the member. 18 of the 24 calls are of this
kind. They name `MassTransitStateMachine` with the first of its 22 parts. Check 1 accepts every file
that declares a part of the type, so it treats all partial types alike.

### Precision of all precise rows

`devscout audit` lets one record confirm more than one row, as it always did. By that rule,
precision goes from 0.996835 (31,177 of 31,276) to 0.998355 (64,950 of 65,057).

## How many uses are found

| Use | In-graph sites | Found by 0.11.0 | Found now |
|---|---|---|---|
| Call without a receiver | 7,859 | 0 | 6,644 (0.845) |
| Read without a receiver, by occurrence | 27,585 | 142 | 27,099 (0.982) |
| Read without a receiver, once per line | 27,209 | 142 | 26,441 (0.972) |

These are separate figures. The headline recall counts sites with a written receiver only. It keeps
its 57,607 sites and does not move: 0.530 precise, 0.576 with `ext`, 0.664 with all tiers.

## What is still missing

Of the 768 reads missed per line, 375 stand before a `.` and share the name of a type, 288 are a
delegate member that is called, 36 are constants in a pattern, 11 are enum members inside their own
enum, and 58 have another cause, such as a type that two projects declare. Of the 1,215 missed calls,
245 go through a delegate value, whose compiler target is `Invoke`, and 501 pass an argument in a
type with a base class or a part outside the graph, which can have a better overload. The others are
mostly calls that C# decides by argument type, or whose owner is not proven.

A folder with several project files leaves the project of its files unknown, so a partial type or a
base class there proves no owner, also when the index has only one type of that name. Newtonsoft.Json
is built that way. For a fixed set of its methods, `refs` was asked for the callers, and each row was
compared with a reference file. That file holds one record for each name in the sources with the
declaration that the C# compiler binds it to. It is not published, so these counts cannot be replayed
from this repository. 135 call rows are right. Without this one rule 183 would be right. 0.11.0 has
107. The wrong rows stay at 19 in all three, and the corpus of this page gives the same graph with and
without the rule.

## The eight wrong rows

| File | Line | Name | Cause |
|---|---|---|---|
| `src/MassTransit.Abstractions/Internals/Extensions/TaskExtensions.cs` | 30, 62 | `RegisterTask` | `#if` branch |
| `src/MassTransit.Abstractions/NewId/NewId.cs` | 594 | `FromByteArray` | `#if` branch |
| `src/MassTransit/Logging/Monitoring/LogContextInstrumentationExtensions.cs` | 400 | `TryConfigure` | `#if` branch |
| `src/MassTransit/Serialization/MemoryMessageBody.cs` | 34 | `GetBytes` | `#if` branch |
| `src/Persistence/MassTransit.MartenIntegration/MartenIntegration/Saga/MartenSagaRepositoryContextFactory.cs` | 78 | `_documentStore` | `#if` branch |
| `src/Transports/MassTransit.SqlTransport.PostgreSql/SqlTransport/PostgreSql/PostgresDbConnectionContext.cs` | 91 | `_hostSettings` | `#if` branch |
| `src/Transports/MassTransit.SqlTransport.SqlServer/SqlTransport/SqlServer/SqlServerDbConnectionContext.cs` | 81 | `_hostSettings` | `#if` branch |

The compiler built the other branch of an `#if`, so it has no record for the
lines. devscout reads the branch that is live when no symbol is defined. The rows count as wrong.

## Older builds on both truth files

The graphs of 0.10.0 and 0.11.0 were scored against the earlier and the new file. The precise and
`ext` tiers, recall and the leak count are the same. In the `guess` tier, two rows of each build
become right (0.567055 to 0.567277 for 0.10.0, 0.566970 to 0.567192 for 0.11.0), because the new
file has a record for those reads.

The graph of 0.10.0 has 112,190 records in its universe, 0 dropped, and 18,222 external sites
without an edge. The replay needs the `manifest.json` of that build in the folder that the audit
reads. Without it, the audit takes its files from the graph alone and drops 68 records.

The external-receiver leak no longer counts an edge that a `bare` or `name` record confirms, unless
the line also uses that name on an external receiver. The 0.11.0 graph has 932 leaks under both
rules. The new graph has 973: on 41 more lines, an edge can stand for the external call.

## Rust calls on `self`

`bench/rust_edges.py` compared both builds with `rust-analyzer 1.97.1` on this repository at
`fd1c902073ba612f8c3fb154f0969df4468b9c08`. The new build adds 905 call edges in Rust files, all
confirmed, and one site with two candidates, one of them the right target. It loses none. Call
precision stays at 0.9995 with the same 14 unconfirmed edges. The recall of that script counts path
calls only, so it does not move.

## Cost

Median of four rounds in rotating order on the same corpus, with the range in brackets.

| Step | 0.11.0 | With calls and reads | Ratio |
|---|---|---|---|
| `map .`, cold, instructions | 109.49 G (109.42 to 109.85) | 123.34 G (123.30 to 123.39) | 1.127 |
| `find "message urn"`, instructions | 3.217 G (3.100 to 3.218) | 3.678 G (3.676 to 3.683) | 1.143 |
| Index size in bytes | 134,425,667 | 160,884,376 | 1.197 |

Most of the map cost is the syntax check of each bare name and the candidate records it writes.
`find` costs more because it loads a larger `graph.json`, with 194,209 edges in place of 159,836.

The table holds this change alone, on a build before the release build. The whole release needs 1.173 times the
`map` instructions and 1.142 times the `find` instructions of 0.11.0, and its index is 1.196 times the size
([release run](2026-12-24-release-0.11.1.md#cost-against-0100-and-0110)).

## Corrections

- 2026-12-24 — metadata: Published the results.
- 2026-12-24 — corrected: The cost of the whole release now has the figures of the release build. The earlier sentence gave 1.158 for `map` and 1.137 for `find`, from a trial build.
