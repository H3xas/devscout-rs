# devscout

[![crates.io](https://img.shields.io/crates/v/devscout-rs.svg)](https://crates.io/crates/devscout-rs)
[![CI](https://github.com/H3xas/devscout-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/H3xas/devscout-rs/actions/workflows/ci.yml)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

A code index for C#, TypeScript and Rust repositories. Build it once, then ask who references a
symbol, what a change can break, and which tests reach it. Every answer row names the source
line and the rule that produced it.

devscout parses the repository with tree-sitter and writes a graph of definitions and
references next to it. Queries read that graph. Indexing and queries never run your build and
never touch the network.

## What it answers

| Question | Command |
| --- | --- |
| Where is `Order` defined, and which files are about orders? | `devscout find Order` |
| Who references this type or member? | `devscout refs IOrderRepository` |
| Show the declaration and everything that points at it | `devscout read OrderService.Place` |
| What can break if I change this file or symbol? | `devscout impact src/OrderRepository.cs` |
| Which tests reach this symbol? | `devscout tests OrderService` |
| Give another tool every fact about this repository | `devscout export` |

Add `--json` for a versioned, machine-readable answer
([JSON output](docs/reference/json-output.md)). Every command and flag:
[CLI reference](docs/reference/cli.md).

## Install

```sh
cargo install devscout-rs --locked   # installs the `devscout` binary
```

Signed binaries for Linux, macOS and Windows are on the
[releases page](https://github.com/H3xas/devscout-rs/releases).
[Verify a download](docs/install.md#verify-a-download), or build from source as
[Install](docs/install.md) describes.
On Windows, `cargo install` needs the Visual C++ build tools first. The
[Windows install script](docs/install.md#windows) installs the binary, or the build tools and Rust.

## Quickstart

Run these from a copy of [`docs/sample/`](docs/sample/). [Getting started](docs/getting-started.md)
shows how to make the copy. The output below comes from it:

```console
$ devscout init --no-hooks
devscout initialized at ...
languages: 6 .cs (Stable); 1 .rs, 3 .ts (Preview); 1 .md (present, not indexed)
hooks: skipped (--no-hooks)
map: mapped 11 files under . (preserved 0 agent purposes, downgraded 0 changed, 11 new, 0 removed, 9 ast signatures); graph rebuilt in ... (17 defs, 31 edges)

$ devscout refs IOrderRepository
Shop.Data.IOrderRepository  (interface)  4 inbound (showing 4)
def: src/IOrderRepository.cs:3
...
next: devscout tests Shop.Data.IOrderRepository | devscout impact src/IOrderRepository.cs

$ devscout impact src/OrderRepository.cs --hops 2
impact: src/OrderRepository.cs  (file, seed files: src/OrderRepository.cs)  hops<=2  3 files (showing 3)
affected files: 3  shown: 3  dropped: 0 tests=1
file  hops  via  top-symbols
src/OrderServiceTests.cs  1  1  OrderRepository
src/OrderService.cs  1  3  OrderRepository  via IOrderRepository (ctor-di), IOrderRepository
src/OrderController.cs  2  3  OrderService
next: devscout refs Shop.Data.OrderRepository
```

A resolved `refs`, `read`, `impact` or `tests` answer in text or `--compact` mode opens with the
full count before any cap applies (`1 inbound (showing 1)`), and a text answer from those verbs or
from `find` ends with a `next:` line naming the cheapest verb worth running — omitted when nothing
is left to suggest — so a long answer tells you both what you are not seeing and where to go next.
Under `--json` the totals arrive as table fields and the suggestions as a `next` array; `find` has
no `--json` shape.

Run `devscout map` after edits; only changed files are re-parsed. An ambiguous name lists every
candidate: `--pick N` answers the nth one, and `--pick all` answers each in its own section
([Concepts](docs/concepts.md#seeds)).

## Language support

<!-- support-matrix:begin -->
devscout indexes C#, TypeScript, JavaScript and Rust. Each language is at one level, and a measurable entry bar decides that level:

| Language | Suffixes | Level |
| --- | --- | --- |
| C# | `.cs` | Stable |
| TypeScript | `.ts` `.tsx` `.mts` `.cts` | Preview |
| JavaScript | `.js` `.jsx` `.mjs` `.cjs` | Preview |
| Rust | `.rs` | Preview |

JavaScript query quality is not measured.

devscout also reads Angular templates (`.html`), XAML markup (`.xaml`) and Resources (`.resw` `.resx`) beside these columns. [Supporting inputs](docs/reference/support-matrix.md#supporting-inputs) names the capability and the limit behind each.

TypeScript and JavaScript file-scope declarations, including a top-level IIFE body and nested function/component declarations, are indexed. [How names resolve](docs/explanation/resolution.md#typescript-imports) states the binding rules.

[Compiler facts](docs/guides/compiler-facts.md) and [.NET targets](docs/reference/dotnet-targets.md) describe the optional C# enrichment and its coverage.

[Language support matrix](docs/reference/support-matrix.md) lists every capability, cell by cell, and names the test behind each claim.
<!-- support-matrix:end -->

Every known gap, one line each: [Limitations](docs/limitations.md).

## When to use it, and when not

- **Use devscout** for name-level and reachability questions: implementations of an
  interface, callers of a member through a base type, the blast radius of a file.
- **Use `rg`** to find a distinctive string. It is as correct and faster there; the
  [benchmarks](docs/benchmarks/README.md) publish where each tool wins.
- **Heuristic rows are labelled.** A heuristic `uses-member` row carries a `tier`: `ext` or
  `guess`. Message-bus rows are possible routes (`bus-hop`), not verified ones. `--no-guess`
  drops `guess` while keeping `ext`; `--no-dispatch` drops DI-recorded `implements`/`overrides`
  edges; `--no-bus` skips `bus-hop` edges. No flag drops `ext`. The
  [agent guide](docs/agent-guide.md) maps each question to a command.
- **C# interface callers.** `read` and `refs` on an implementing member show recorded
  interface members and their possible callers separately from direct inbound references.
  These are possible dispatch routes; `--no-dispatch` removes the addition. JSON exposes
  the same provenance as `interfaceCallers`.
- **No silent guessing.** An ambiguous name lists every candidate, and an empty answer is
  reported as empty.

## Benchmarks

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](docs/benchmarks/contact.md).

The [0.11.1 release benchmark](docs/benchmarks/results/2026-12-24-release-0.11.1.md) covers resolver precision and
recall against the C# compiler, the opt-in enriched lane, the registered tasks, and time, instructions and
index size against 0.10.0 and 0.11.0. 0.11.1 finds more callers than 0.11.0 and is slower. The
[0.11.1 progress card](docs/benchmarks/progress/0.11.1.md) has one line per measure, and the
[0.11.0 release benchmark](docs/benchmarks/results/2026-12-21-release-0.11.0.md) holds the earlier results.

**Scripted peer grid, devscout 0.11.1.** Eight tasks on the pinned MassTransit snapshot. Only the
DevScout row ran again for 0.11.1, with the same grades as 0.11.0. The other rows are from 2026-12-20.
The [dated results](docs/benchmarks/results/2026-12-20-masstransit-peer-grid-0.11.0.md)
report the text and compiler-oracle grades, setup cost, timed queries, and leading and tied cells.
The [registration](bench/results/2026-12-20-0.11.0/registration.json) gives the corpus commit and every call.

| Arm and version | Correct | Partial | Wrong | Not attempted |
| --- | ---: | ---: | ---: | ---: |
| DevScout 0.11.1 | 4 | 4 | 0 | 0 |
| ripgrep 15.2.0 | 6 | 2 | 0 | 0 |
| ast-grep 0.45.1 | 2 | 0 | 0 | 6 |
| Serena 1.7.0 | 5 | 3 | 0 | 0 |
| code-index-mcp 2.17.1 | 6 | 0 | 0 | 2 |
| Aider RepoMap 0.86.2 | 0 | 0 | 8 | 0 |
| claude-context 0.1.15 | 3 | 2 | 1 | 2 |
| code-review-graph 2.3.7 | 0 | 1 | 7 | 0 |
| Ripwire 0.6.8 | 3 | 1 | 4 | 0 |

These are text-truth grades for these eight tasks. The separate
[TypeScript parity run](docs/benchmarks/results/2026-12-20-typescript-reference-parity-0.11.0.md)
on pinned Nx reached sealed reference and test recall of 1.000 and 1.000 with DevScout 0.11.0 and again with 0.11.1,
0.652 and 0.333 with DevScout 0.9.0, and 0.478 and 0.222 with code-review-graph 2.3.7.
See the [Nx registration](bench/results/2026-12-20-0.11.0/parity-registration.json) and
[command templates](bench/truth/typescript/templates.tsv) for that comparison.

**Scripted peer grid, devscout 0.8.0.** The shipped `v0.8.0` tag on the pinned MassTransit
corpus, with each arm driven through its own documented interface. These are text-truth grades;
the [dated results](docs/benchmarks/results/2026-09-28-agent-outcome-0.8.0.md) also give compiler-oracle
grades for references and impact, raw precision and recall, exclusions and setup cost.

| Kind | devscout | rg | ast-grep | Serena | code-index-mcp | aider repo-map | claude-context |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Locate | 2 correct | 2 correct | 2 not attempted | 2 correct | 2 correct | 2 wrong | 1 correct; 1 wrong |
| References | 1 correct; 1 partial | 2 correct | 2 correct | 2 correct | 2 correct | 2 wrong | 2 partial |
| Impact | 2 partial | 2 partial | 2 not attempted | 2 partial | 2 not attempted | 2 wrong | 2 not attempted |
| End-to-end retrieval | 1 correct; 1 partial | 2 correct | 2 not attempted | 2 correct | 2 correct | 2 wrong | 2 correct |

**Agent outcome, devscout 0.8.0.** The 44-lane round used Opus 5.5 on four sealed MassTransit
tickets. Coverage measures how many of the reference fix's production files a run touched. Context
tokens are summed over turns. The headline leaves out nine runs under a registered path rule, so the
arms keep different numbers of runs and their pooled medians do not compare cost.

| Arm | Runs | Median file coverage | Median context tokens per run | Judge correct / partial / wrong |
| --- | ---: | ---: | ---: | ---: |
| index | 18 | 20.0% | 583,183.5 | 16 / 2 / 0 |
| none | 13 | 20.0% | 398,910 | 12 / 1 / 0 |

We did not observe an improvement in the index arm in this run. Both primary predictions missed,
and median coverage was the same on every ticket. See the [outcome and exclusions](docs/benchmarks/results/2026-09-28-agent-outcome-0.8.0.md#agent-outcome)
and the [0.8.0 progress card](docs/benchmarks/progress/0.8.0.md).

**Agent outcome, devscout 0.11.0.** No agent round ran on 0.11.1.
We did not observe the preregistered improvement for the
index arm on the four MassTransit tickets. Median file coverage was equal on every ticket, and
the index arm used fewer median context tokens on one of the four.

| Version | Arm | Runs | Pooled median file coverage | Pooled median context tokens per run | Judge correct / partial / wrong |
| --- | --- | ---: | ---: | ---: | ---: |
| 0.11.0 | index | 20 | 20.0% | 488,725 | 18 / 2 / 0 |
| 0.11.0 | none | 20 | 22.5% | 558,545.5 | 19 / 0 / 1 |

See the [0.11.0 results](docs/benchmarks/results/2026-12-20-agent-outcome-0.11.0.md#agent-outcome)
and the [0.11.0 progress card](docs/benchmarks/progress/0.11.0.md).

## Agent hooks

Optional. `devscout init` without `--no-hooks` backs up the agent settings file
(`~/.claude/settings.json`), then adds two `PostToolUse` hooks that replace a repeated file read
with a one-line marker. The index works the same without them.
[What they do and how to remove them](docs/guides/agent-hooks.md).

## Documentation

| I want to | Read |
| --- | --- |
| Learn the tool on a sample | [Getting started](docs/getting-started.md) |
| Find the right page | [Documentation map](docs/README.md) |
| Work with a coding agent | [Agent guide](docs/agent-guide.md) |
| Understand the graph, edges, tiers and seeds | [Concepts](docs/concepts.md) |
| Look up a command, flag or variable | [Reference](docs/README.md#reference) |
| Enrich C# with compiler-verified facts | [Compiler facts](docs/guides/compiler-facts.md) |
| Read the whole fact set as a versioned stream | [Fact export](docs/reference/fact-export.md) |
| Connect impact across repositories | [Cross-repo impact](docs/guides/cross-repo-impact.md) |
| Upgrade from an earlier version | [Upgrading](docs/guides/upgrading.md) |
| Fix a stale, empty or ambiguous answer | [Troubleshooting](docs/guides/troubleshooting.md) |
| See the evidence behind accuracy claims | [Benchmarks](docs/benchmarks/README.md) |
| Contribute | [CONTRIBUTING.md](CONTRIBUTING.md), [ARCHITECTURE.md](ARCHITECTURE.md) |

## Project status

devscout is pre-1.0 and follows semantic versioning; releases are cut from `v*` tags, and
each documented surface has one of four stability tiers
([Stability policy](docs/reference/stability.md)). Changes:
[CHANGELOG.md](CHANGELOG.md). Security reports: [SECURITY.md](SECURITY.md). How the project is
run: [GOVERNANCE.md](GOVERNANCE.md), [MAINTAINERS.md](MAINTAINERS.md) and the
[Code of Conduct](CODE_OF_CONDUCT.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion
in this crate by you, as defined in the Apache-2.0 license, shall be dual licensed as above,
without any additional terms or conditions.
