# Release run

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](contact.md).

How a release measures its final tree with the peer grid, the agent-outcome lanes and the
progress card. The instrument is in [`bench/`](../../bench/README.md); the first round that used
it is [`results/2026-09-28-agent-outcome-0.8.0.md`](results/2026-09-28-agent-outcome-0.8.0.md).
Every step below runs by hand, from `bench/`, with a bench root outside every repository.

## Order

Predictions come first, and each harness refuses to measure until they are committed.

1. **Build the tree.** A `git archive` export of the release commit, built with
   `cargo build --release --locked --offline` in the bench root. The oracle
   (`tools/scout-semantic`) comes from the same export.
2. **Oracle sets.** Run the oracle at the corpus pin, then
   `python3 -m grid oracle --round <round> --refs <refs.jsonl> --pin <corpus sha> --source-tree <tree sha>`.
   It refuses an empty set.
3. **Register the grid.** Write `bench/results/<round>/registration.json`: the arms with their
   pinned versions, every task x arm invocation, every cell's predicted text and oracle grade,
   the continuity expectations (the previous release run's published cells), and the card-line
   predictions. Commit it with the results document skeleton. `<round>` is
   `<registration date>-<version>`.
4. **Measure the grid.** `python3 -m grid setup` and `python3 -m grid run` per arm, then
   `python3 -m grid continuity` (the text grader must reproduce the previous run's cells before
   anything new is graded), `python3 -m grid grade`, `python3 -m grid render` and
   `python3 -m grid check`. The `vector` arm needs its vector store and embedding server running.
5. **Seal the lanes.** The sealed tickets and prompts in `bench/truth/agent-outcome/` are reused.
   In `bench/truth/agent-outcome-rounds/<round>/`, write `preregistration.json` and its
   Markdown twin (predictions as predicates, the
   falsification condition, the void threshold, caps, lane order, shuffle seed, model, effort,
   CLI version). For a new measured tree run `python3 -m lanes smoke --round <round> --before-seal`.
   Run `python3 -m lanes prompts --round <round>`, `python3 -m lanes seal --round <round> --date <date>`
   and `python3 -m lanes seal --round <round> --check`, and commit.
6. **Run the lanes.** The operator runs `python3 -m lanes batch` (44 lanes, at most five wide;
   re-running resumes), then `python3 -m lanes judge-batch`. Both start model sessions and need a
   credential in the environment. The batch runs the smoke gate before any ticket lane when
   the round has no passing receipt for the registered CLI and model. The isolated runtime
   directory is `<bench-root>/rounds/<round>/`.
7. **Headline.** `python3 -m lanes unblind`, then `python3 -m lanes headline --doc <results>` and
   `--check`.
8. **Card.** Write `docs/benchmarks/progress/<version>.json` (every line measured, carried or
   not measured, each measured line with its registered prediction), then `python3 -m card render`
   and `python3 -m card check`. Deltas are computed against the most recent earlier release that
   measured each line.

## Dry run

`python3 -m lanes plan --round <round> --tree <ref>` prints the measured tree and its build
command, the 44 lanes in registered order with each session's command line and the names (never
the values) of its environment, and the exact batch and judge commands. To preview the plan
against the 0.11.0 release line, run `python3 -m lanes plan --round <round> --tree release/0.11.0`.

## Rules

- Nothing measured is re-run silently: an interrupted lane is re-run under the registered attempt
  rule and every attempt is reported.
- Publish each round in a new dated document and keep sealed inputs intact. Apply contact
  updates, disputes, corrections and removals to earlier results under the
  [benchmark contact policy](contact.md), with dated entries recording the disposition.
- A lane setting (model, effort, toolsets, caps, prompts) cannot change after the first lane of a
  round; a change is a new round.

## Publication prerequisites

Before making peer results public, verify that the benchmark contact policy has landed on
the local release branch (for example, `release/0.11.0`) and that the operator has confirmed
receipt of an independent test message at the mailbox listed in the [policy](contact.md).
Local producer integration and offline fixture rendering can proceed before publication.

## Progress cards

After the grid and model sessions are graded, write `progress/<version>.json` with the graph,
reach, task-answer, agent-outcome and breadth lines. Cite each source and its registered
prediction; an unmeasured line says so. Run `python3 -m card render` and `python3 -m card check`
from `bench/`; both read the version from each JSON file in the progress directory. A delta
names the most recent earlier release that measured the line; a release that skipped it does
not become the baseline.
