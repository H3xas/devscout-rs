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
   predictions. Commit it with the results document skeleton. Include the visible
   `Benchmark contact:` line with the project mailbox and a relative link to the
   [contact policy](contact.md), plus a `## Corrections` section with a dated
   entry for the added publication metadata. `<round>` is `<registration date>-<version>`.
   Release-mode grid and TypeScript parity registrations use the same archived release build.
   Freeze the grid oracle and report skeleton, and retain the TypeScript templates, sealed truth
   and historical control. Complete the synthetic rehearsal and verify the peer and service pins
   before admitting the timed window.
4. **Measure the grid.** Hold the shared benchmark-host lease from setup through capture and
   round-owned service teardown. Use a quiet host, with loopback service access confined to
   the vector arm. The operator owns service start and stop. `python3 -m grid setup` and `python3 -m grid run` per arm, then
   `python3 -m grid continuity` (the text grader must reproduce the previous run's cells before
   anything new is graded), `python3 -m grid grade`, `python3 -m grid render` and
   `python3 -m grid check`. The `vector` arm needs its vector store and embedding server running.
   Run the Nx parity arms under the same lease with a fresh origin-free clone per arm and the
   [frozen Nx command templates](../../bench/truth/typescript/templates.tsv). The API
   `ts_parity.run_arm(..., registration=..., build_receipt=..., admission=...)` requires the
   live lease, matching binaries and committed registration. Record the end of capture, the
   lease release and the disposition of the local services before the lanes start.
5. **Register, prove and seal the lanes.** The sealed tickets and prompts in
   `bench/truth/agent-outcome/` are reused. In `bench/truth/agent-outcome-rounds/<round>/`, write
   `preregistration.json` and its Markdown twin (predictions as predicates, the falsification
   condition, the void threshold, caps, lane order, a new shuffle seed, model, effort, CLI version,
   enforced tool policy with the digest of every lane module, classifier rule, and the replaced round
   with the reason), the two judge texts, and `judge-proof-packets.json`. Commit them.
   - `judge-proof-packets.json` names an earlier round with published verdicts and retained diffs, the
     packet on which its judge failed, the digest of each packet, and every earlier proof of this round.
   - The operator runs `python3 -m lanes judge-proof --round <round> --max-sessions <n> --max-price <dollars>`.
     It starts model sessions and stays within both limits. With `--status` it prints the next step and
     starts nothing. The proof has passed when that line ends in `passed`: exit code 0 alone can also
     mean that sessions are still to run. A pass writes `judge-proof.json`.
   - Run `python3 -m lanes prompts --round <round>`, `python3 -m lanes seal --round <round> --date <date>`
     and `python3 -m lanes seal --round <round> --check`, and commit. The seal refuses a round without a
     passing proof. Smoke needs the signed seal.
   - From the proof until the headline check passes, do not edit a module in `bench/lanes/`. An edit
     needs a new proof.
   - The [0.11.0 registration](../../bench/truth/agent-outcome-rounds/2026-12-20-0.11.0/preregistration.md)
     uses the subscription operator entry points. Run the same-pin peer comparison first.
     The reviewed proof uses a disposable profile and precedes the committed seal.
6. **Run the lanes.** The operator runs `python3 -m lanes batch` (44 lanes, at most five wide;
   re-running resumes), then `python3 -m lanes judge-batch`. Both start model sessions and need a
   credential in the environment. The batch runs the smoke gate before any ticket lane when
   the round has no passing receipt for its seal, CLI and enforcement identity. Keep the
   isolated runtime directory `<bench-root>/rounds/<round>/` owner-only and reuse it on resume.
   `python3 -m lanes status --round <round>` prints the seal, the final lanes and the valid judge
   groups. Exit code 0 is done, 3 is a pause at an account limit that the same command resumes, 1 is an
   outcome that needs a decision, and 2 is a refusal.
   The registered 0.11.0 operator command runs smoke, lanes and judges serially under one host
   admission. A subscription pause preserves completed work and resumes with the same receipt
   ledger and a fresh profile for each session.
7. **Headline.** Verify the final lane and blind judge receipts. Run `python3 -m lanes unblind`
   and `python3 -m lanes headline --doc <results>` with the same `--round` and `--bench-root`,
   then repeat the headline command with `--check`. The check reads committed files only and needs no
   bench root.
8. **Card.** Write `docs/benchmarks/progress/<version>.json` (every line measured, carried or
   not measured, each measured line with its registered prediction), then `python3 -m card render`
   and `python3 -m card check`. Deltas are computed against the most recent earlier release that
   measured each line.

## Dry run

`python3 -m lanes plan --round <round> --tree <ref>` prints the measured tree and its build
command, the 44 lanes in registered order with each session's command line and the names (never
the values) of its environment, and the exact batch and judge commands. To preview the plan
against the 0.11.0 release line, run `python3 -m lanes plan --round <round> --tree release/0.11.0`.

## Check the 0.11.0 peer reports

The [MassTransit grid](results/2026-12-20-masstransit-peer-grid-0.11.0.md) links the pinned
commands and setup. The [Nx report](results/2026-12-20-typescript-reference-parity-0.11.0.md)
retains the historical control, both truth sets and the thresholds. From `bench/` the committed
summaries reproduce both reports without running the peers.

```sh
python3 -B -m grid check --round 2026-12-20-0.11.0 --all-sections \
  --doc ../docs/benchmarks/results/2026-12-20-masstransit-peer-grid-0.11.0.md
python3 -B ts_parity_report.py release truth/typescript \
  results/2026-12-20-0.11.0/parity-registration.json \
  results/2026-12-20-0.11.0/parity-score.json \
  ../docs/benchmarks/results/2026-12-20-typescript-reference-parity-0.11.0.md \
  2026-12-20 --check
```

Given the three retained capture directories, rerun `ts_parity.py score-release` with the
registration, truth directory, corpus root and output JSON, followed by
`devscout-base=<capture-dir> devscout-head=<capture-dir> crg=<capture-dir>`. The scorer verifies
the recorded calls and stream digests before using them.

## Two kinds of round check

- **Before work:** `judge-proof`, `seal`, `smoke`, `batch`, `judge-batch`, `status`, `unblind` and the
  headline write need a working tree whose lane modules equal the registered digests.
- **On the record:** `seal --check`, `plan` and `headline --check` compare the registered digests with the
  files at the round's own seal commit. A later edit of a lane module does not break them. Keep the seal
  commit reachable: a squash removes the evidence that these checks read.

## Rules

- Nothing measured is re-run silently: an interrupted lane is re-run under the registered attempt
  rule and every attempt is reported.
- Publish each round in a new dated document and keep sealed inputs intact. Apply contact
  updates, disputes, corrections and removals to earlier results under the
  [benchmark contact policy](contact.md), with dated entries recording the disposition.
- A lane setting (model, effort, toolsets, caps, prompts) cannot change after the first lane of a
  round; a change is a new round.


### Enforced arms and resuming a round

The index arm uses `devscout`, `ls`, Read, Edit and Write. The baseline uses `rg`, `ls`, Grep,
Glob, Read, Edit and Write. Void lanes and blind judges have no tools. The session guard checks
each Bash segment before execution. Only literal `/dev/null` output redirects in otherwise
permitted commands are exempt from the replacement's outside-path rule.

An account-limit rejection pauses the whole batch. Let in-flight attempts settle, wait for access
to return and check the same seal. Rerun the same batch or judge command with the same runtime
directory. A rejection with zero usage and no model turn is retained outside the cap. Partial
attempts, interrupted siblings and start-only receipts count. The judge has its own cap. Paused,
missing or exhausted work needs resolution before unblinding and headline generation.

A command that the path classifier cannot read flags its own lane, and the batch goes on. The
registered classifier rule says whether that lane is left out with a published count per arm
(`exclude`) or holds back judging and the headline (`stop`).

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
