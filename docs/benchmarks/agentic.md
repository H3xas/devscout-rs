# Agentic lanes — protocol

> **Preliminary — 1 run.** Every agentic figure this project publishes today comes from a
> single repetition per cell. One rep cannot separate a small effect from run-to-run noise. The
> 5-run protocol will follow, and until it closes this out, every agentic table carries this
> banner at the top of its own document rather than in a footnote.

Protocol only. No lane has been run against a public corpus, and nothing here contains a
result.

## What the lanes measure

The peer comparison in [peers.md](peers.md) measures what a tool hands an agent for one
question — a scripted invocation, no model anywhere in it. That is deliberately not the same as
measuring what an agent *does* with the tool. These lanes measure the second thing: a model
solving a real open ticket end to end, with the index available and without it.

## The lanes

Two model lanes, both solving the same pre-registered open tickets against the same pinned
corpus, each run twice — once with the index, once without.

| Lane | Model | Reasoning effort |
| --- | --- | --- |
| A | Sonnet 5 | max |
| B | Opus 5 | xhigh |

| Arm | Toolset |
| --- | --- |
| `index` | this tool's CLI, plus read and listing |
| `none` | ripgrep, read, listing — no index |

Both lanes solve the same tickets independently; the two lanes are not averaged together and
are never reported as a single figure. Reasoning effort is pinned and identical across arms
inside a lane, and it is a strong-effort setting rather than a production default — these lanes
describe strong-effort agents, not typical ones, and the results document repeats that.

## Rules

- **Symmetric lanes.** One fresh worker per (ticket, lane, arm). Same template, same turn and
  tool-call budget, same task order. Only the tool section differs, written from that tool's own
  quickstart. All prompts published verbatim.
- **Budget.** 150k tokens per lane, hard stop. A lane that hits it is recorded as stopped, not
  retried.
- **The corpus predates the fix**, and each clone's `origin` is removed. Lanes get no web tool
  and no network: an arm that can open the upstream issue reads the answer instead of finding it.
- **Ground truth is the merged upstream fix**, recorded before any lane runs, sealed under
  `bench/truth/agentic/`.
- **2026-08-25 — ticket sourcing for run 1.** Maintainer-authored tickets are permitted in place
  of the open-issue-plus-merged-fix pipeline for this run; any results that use one disclose it.
  Real-issue, merged-fix sourcing remains the preferred pipeline starting with the next run.
- **Blind judging, run by Claude Fable 5.** A judge that ran no lane sees the ticket, the fix
  diff, and the lane outputs with arm labels stripped and order shuffled per ticket. The rubric
  is fixed first; arm identity is re-attached only after every verdict is in.
- **One clone per arm.** This tool writes artifacts into the git common directory, so worktrees
  of one clone share state and would void the run. Per-arm clone at the same commit, per-arm
  throwaway registry and content-store paths.
- **No commits inside lanes.** A lane may edit the tree; the diff is captured with `git diff`
  and the tree is reset. No lane commits, branches, or stashes.
- **Token accounting is harness accounting** — one per-agent counter for every cell, no
  byte-count proxy mixed in. Index build cost is reported separately with a break-even ticket
  count, never amortised into a per-ticket figure.
- **Misses are published**, including every ticket the `index` arm loses.

## Registered before the first lane

Written down before any lane starts, and published with the results whether or not they hold:

- Predicted median tokens per ticket and predicted correct-or-partial count, per lane per arm.
- The falsification condition — the specific cost margin and correctness margin whose failure
  refutes the claim under test.
- The void conditions. A `none`-with-no-repository control measures how much of the answer sits
  in model priors: if a no-repository arm scores near the index arm, the tickets were answerable
  without any tool and nothing is being measured. Public issues with public fixes may sit in
  training data; any ticket answered with no repository access is reported separately and
  excluded from the headline. This cannot be fully eliminated, and that stands.

## Scope of any claim these lanes can support

A lane result speaks to the ticket kinds it ran, at the effort it ran, on the corpus it ran, at
the repetition count it ran. It is not evidence about competing code-intelligence tools — those
are measured without a model in the loop, in [peers.md](peers.md), and the two sets of numbers
are never placed in the same table.

## Revision (2026-09-28): the agent-outcome protocol

Everything above stays as written and governs the 2026-08 preliminary round. From the
2026-09-28 round on, the lanes run under this revision; where it differs from the text above,
this revision governs.

**What is measured.** The headline endpoint is the agent outcome on graph-shaped tickets:
coverage of the real change sites, and cost as the sum over turns of the context each turn
read. Definitions are in [methodology.md](methodology.md#agent-outcome-metrics-2026-09-28).

**Tickets.** Four sealed tickets, `G1`-`G4`, each a real upstream MassTransit issue with a merged
fix. A ticket's base is the fix's parent commit; its text states the symptom without the fix's
code names; its truth is the fix's production change-site files and hunks. A committed admission
test ([`bench/lanes/admission.py`](../../bench/lanes/admission.py)) admits a ticket only with at
least 4 production change-site files and a best single ticket-term recall of at most 0.60 over
them, terms above 3% document frequency excluded: no one search term recovers most of the sites.
Every drafted candidate's verdict is kept. A slot with no admissible real ticket may be filled by
a maintainer-authored ticket whose change sites come from the compiler oracle, under a dated
sourcing waiver added here and disclosed in the results; the 2026-09-28 round needed none.

**Lane.** One lane: Opus 5.5 at `xhigh` effort, for every run of both arms.

| Arm | Toolset |
| --- | --- |
| `index` | this tool's CLI, read, directory listing (`ls`), edit and write |
| `none` | the Grep and Glob tools, `rg`, read, directory listing (`ls`), edit and write |

Neither arm builds, runs tests, or has a web or network tool. Only the tool section of the
prompt differs between arms; every prompt is published verbatim in the sealed set.

**Runs.** 5 runs per ticket per arm, plus one void run per ticket: 44 lanes per measured tree.
The void run has no repository and no tools and names the files it would change; a ticket whose
void run reaches the registered void threshold is reported apart and left out of the headline.

**Budget.** A turn cap and a cumulative context-token cap, registered before the first lane and
enforced by the driver, plus a wall-clock hang guard. A lane that reaches a cap is recorded as
stopped, graded on its diff at the stop, and not retried. This replaces the 150k-token figure
above, which predates the turns x context cost.

**Isolation.** One clone per lane at the ticket base, from a local history source, with no
remote; opaque directory names outside every repository with no instruction file above them; a
fresh session configuration with no user settings, hooks or MCP servers. No lane commits,
branches or stashes: the final tree is staged and captured with `git diff`. A lane with no final
record (an interrupted batch, a transport error) is re-run from a fresh clone, at most three
attempts, every attempt counted.

**Judge.** Blind, Opus 5.5 at the lane's effort, a model session that runs no lane. One session
per ticket sees the ticket, the reference fix and that ticket's ten diffs under opaque labels,
order shuffled by a registered seed; lane notes are withheld. It grades each diff `correct`,
`partial` or `wrong` from a published prompt; arm labels are re-attached only after every
verdict is in. Coverage is mechanical and needs no judge.

**Registered before the first lane.** Predictions as machine-checkable predicates on per-ticket
medians, the falsification condition, the void threshold, the caps, the lane order and the
shuffle seed, sealed with a sha256 per file in `bench/truth/agent-outcome/manifest.json`. The
driver refuses to start unless the seal is committed and unchanged.

Peers stay in the scripted grid; no peer appears in an agentic table, and no byte proxy appears
beside a counter figure.

## Revision (2026-12-17): enforced arms and replacement rounds

Replace an incomplete or invalid round only for a documented reason independent of its scores.
Keep its captures, seal and results as separate historical evidence. The September agent-outcome
round ended incomplete after account-limit interruptions. The December round is compromised by
path-classification errors and recursive search outside the registered index tool policy. Its
[results and correction](results/2026-09-28-agent-outcome-0.8.0.md#december-17-2026-correction)
remain separate from the replacement headline.

The replacement seal binds the shared tickets, truth, prompts and predictions, the measured
commit, lane order, seed, caps, judge settings and the tool policy and its source hashes.
Before dispatch the session policy permits `devscout`, `ls`, Read, Edit and Write for the index
arm, and `rg`, `ls`, Grep, Glob, Read, Edit and Write for the baseline. Void and blind judge
sessions have empty tool sets. Each Bash command segment must satisfy the registered grammar.
Literal `/dev/null` output redirects in otherwise permitted commands are exempt from the
replacement's outside-path rule. Other file redirects are denied. Descriptor duplication names
no path. This exemption starts with the replacement round.

The operator runs smoke after the signed seal, then measures and judges under the same runtime
identity. A zero-usage account-limit rejection with no model turn is retained without consuming
an attempt. It pauses the whole batch and interrupts running siblings. A partial response, an
interrupted sibling and a start-only receipt each consume an attempt. Before opening an attempt,
the driver checks the remaining cap. The same classification applies under the judge's separate
cap. Resume with the same seal and round directory once access returns. A verified replacement
supplies the headline, README scorecard and progress card.
