# Agent-outcome pre-registration — round `2026-12-18-0.8.0`

**Registered for the 2026-12-18 seal.** The manifest hashes these inputs before any lane runs.
A new round uses a new preregistration. The driver and headline read the authoritative
[`preregistration.json`](preregistration.json).

**Scope.** Tickets `G1`-`G4` in the [shared seal](../../agent-outcome/), each a real MassTransit issue with a merged fix,
measured against the shipped `v0.8.0` tag (`e340fed508dc`). Protocol: the 2026-12-18 revision of
[`docs/benchmarks/agentic.md`](../../../../docs/benchmarks/agentic.md). Every ticket was admitted on
its first draft by the committed rule ([`admission.json`](../../agent-outcome/admission.json)); no maintainer-authored
ticket and no sourcing waiver.

This round replaces round `2026-12-17-0.8.0`. One ticket's blind judge used its three registered
attempts without a usable verdict: the outputs were tool calls instead of verdict lines. No verdict
of that round was unblinded and none of its scores was computed. The replacement shares the
original tasks, truth, measured tree and predictions and uses its own seed, seal, smoke, lanes and
verdicts.

| Ticket | Upstream issue | Production change-site files | Best single term (recall) | Graph-only files |
| --- | --- | --- | --- | --- |
| `G1` | #4026 | 5 | `shutdown` (0.2) | 4 |
| `G2` | #4697 | 5 | `conventional` (0.0) | 5 |
| `G3` | #5159 | 4 | `warning` (0.5) | 2 |
| `G4` | #5970 | 5 | `requested` (0.4) | 3 |

## Lane settings

- Model `claude-opus-5-5` at effort `xhigh`, Claude Code CLI `2.1.339`, for every lane and the judge.
- Arms: `index` (the devscout CLI, read, `ls`, edit, write) and `none` (the Grep and Glob tools,
  `rg`, read, `ls`, edit, write). No build, no tests, no web or network tool, no MCP server.
- A synchronous session guard validates every Bash segment and native file tool before dispatch.
  The seal binds the policy version and the digest of every lane module. Literal `/dev/null` output redirects in
  otherwise permitted commands are allowed. Other file redirects, including `/dev/stdout` and
  `/dev/stderr`, are denied. Void and judge sessions have no tools.
- Smoke follows the signed seal. It binds the round, CLI and enforcement identity before any
  measured lane starts.
- 5 runs per ticket per arm plus one void run per ticket: 44 lanes, at most 5 in flight, in the
  registered order (runs interleaved across tickets and arms; the four void runs last).
- Caps per lane: 200 turns; 30,000,000 context tokens summed over turns; 4 hours wall time as a
  hang guard. A lane that reaches a cap is stopped, graded on its diff at the stop, flagged, and
  never retried.
- A lane with no final record is re-run from a fresh clone, with at most three counted attempts.
  The driver checks the cap before each start. All attempts are kept. Real model work cut off by
  the account limit, an in-flight sibling interrupted by the batch stop, and a start-only
  record each count as one attempt.
- An account-level spend or usage-limit API rejection with zero usage and no model turn is
  an infrastructure failure and is kept without counting against the cap. An account-limit
  rejection stops the whole batch and interrupts in-flight sessions. No further attempt
  starts, and lanes without a final record remain unfinished for the next run.
- **Classifier rule: `exclude`.** After a session ends, a command that the path classifier cannot
  read flags its own lane with a classifier error. The record is kept, the lane is left out of the
  blind packets and of every aggregate, and the count per arm is published. The batch goes on.

## Judge request

- The judge's system prompt is [`judge-system.md`](judge-system.md), which replaces the default
  prompt of the CLI. Every packet ends with [`judge-reply.md`](judge-reply.md). The shared rubric,
  the model, the effort, the empty tool set and the three-attempt cap are unchanged.
- An output that holds tool-call markup is invalid, even when it also holds verdict lines.
- The request was proven before the seal on the four judge packets of round `2026-12-16-0.8.0`
  ([`judge-proof-packets.json`](judge-proof-packets.json)). That round is void and its verdicts are
  published. The bar: in at most eight sessions on `G4`, at least one with the earlier request returns
  tool-call markup in place of verdicts. Then 12 of 12 sessions with this request give valid verdicts,
  six on `G4` and two on each other packet. Only validity was counted. No verdict of the proof enters
  this round. The seal binds the receipt, `judge-proof.json`.
- An earlier proof used two sets of synthetic packets. The earlier request gave valid verdicts in all
  16 control sessions, so that proof could not test the new request, which did not run. The two judge
  texts have not changed since.

## Grading rules

- **Coverage** (headline): the share of the ticket's production change-site files that the lane's
  final diff touches. **Hunk coverage**: a truth hunk is covered when a lane hunk in the same file
  overlaps its pre-image range (`git diff --unified=0` against the base); a pure insertion after
  line `s` occupies the boundary `[s, s+1]`. **Graph-only coverage**: the same share over the
  change-site files the best single ticket term misses.
- **Cost**: the sum over turns of input, cache-read and cache-creation tokens, from the session's
  own usage records; turns and the median context per turn beside it.
- **Void**: the void lane names paths in one fenced block; a named path covers a site when the
  site's path ends with it on a `/` boundary. A ticket whose void file coverage reaches **0.5** is
  reported apart and left out of the headline.
- **Judge**: one blind session per ticket grades its ten diffs `correct`, `partial` or `wrong`
  from the published prompt, labels opaque, order shuffled by the seed
  `agent-outcome-0.8.0-733375fac3955b412080f83d4f1cb106`. The judge uses the same infrastructure failure
  classification, batch stop and pre-start check under its own three-attempt cap.
- **Integrity**: a lane whose session start (model, tools, MCP servers) differs from its arm is
  refused. A tool call naming an attempted path outside the lane clone marks an integrity
  breach, reported and left out of every aggregate. Only literal `/dev/null` output redirects
  in otherwise permitted commands are exempt. Descriptor duplication such as `2>&1` names no
  path.

## Predictions

Evaluated mechanically by [`bench/lanes/headline.py`](../../../lanes/headline.py) over the tickets the
void control leaves in, and published as HOLD or MISS whether or not they hold.

| # | Prediction |
| --- | --- |
| H1 | Coverage: on at least 3 of the 4 tickets, the `index` median file coverage is at least the `none` median plus 0.10. |
| H2 | Cost: on at least 3 of the 4 tickets, the `index` median context tokens are at most 0.80 of the `none` median. |
| H3 | Graph-only sites: on at least 2 tickets, the `index` median graph-only coverage is at least the `none` median plus 0.20. |
| H4 | Turns: on at least 3 tickets, the `index` median turn count is below the `none` median. |
| H5 | Judge: the `index` arm has at least 10 of its 20 runs correct or partial. |
| H6 | Judge: the `none` arm has at least 8 of its 20 runs correct or partial. |
| H7 | Magnitude: the `index` arm's median file coverage over all its runs is at least 0.50. |
| H8 | Magnitude: the `none` arm's median context per run is at least 2,000,000 tokens. |

Rationale. The tickets were admitted because no single term of their text finds most of their
change sites, which is where a reference graph should help most (H1, H3). Most of an agent's cost
is re-reading context every turn, so fewer and more targeted turns should cost less (H2, H4); a
strong model is expected to reach a partial fix or better about half the time on multi-file
upstream bugs without building or running tests (H5, H6).

**Falsification.** The claim that the index improves the agent outcome on graph-shaped tickets is
refuted for this tree when both H1 and H2 are MISS.
