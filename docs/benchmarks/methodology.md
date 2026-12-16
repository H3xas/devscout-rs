# Methodology

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](contact.md).

How a benchmark run against this tool is constructed, what it measures, and how to rerun it.

## Task taxonomy

Four task kinds. A task is built from a public issue that states a **symptom without naming the
code** — no file path, no stack trace, no type name in the title — and that links to a merged
fix. The merged diff is the ground truth, recorded before any arm runs, so the target cannot
drift toward what this tool returns. The corpus is pinned to a commit predating every fix.

| Kind | Asked | Truth | Grading |
| --- | --- | --- | --- |
| `locate` | "This is the symptom. Which file has to change?" | files the merged fix touched | `correct`: names the primary fix file; `partial`: names another touched file, or the right type in the wrong file |
| `references` | "Which files reference `X`?" (`X` a symbol the fix touched) | an adjudicated reference set | `correct`: ≥75% of the core set with ≤2 files outside core ∪ admissible; `partial`: ≥40% |
| `impact` | "If `F` changes, what else must be looked at?" | fix-touched files beyond `F`, unioned with the adjudicated set | `correct`: every file in the graded set appears, under a precision cap; `partial`: at least half |
| `end-to-end` | ticket text only: "produce a patch" | the merged fix diff | `correct`: same site, behaviour-equivalent; `partial`: right site, incomplete |

**`end-to-end` has two forms and they are never compared to each other.** With a model in the
loop it grades a patch. Without one — a scripted tool invocation with no model — it can only
grade retrieval, and it is then named `e2e-retrieval` and reported under that name.

**Two known holes in this taxonomy, both stated because they cut against us.** An `impact` task
whose fix touches only the seed file has an empty beyond-seed set, and every band is then
vacuously satisfied; graded truth must be checked non-empty before the run. And a reference
truth set built by a text pass structurally cannot contain a reference that exists only through
type inference — a file that holds `var db = Helper.GetDbInstance();` references that type
without naming it. That biases `references` toward text-search arms by construction, because
the baseline's own method defines the target it is graded against.

## Metrics

- **Correctness** per band above, with raw recall and precision printed beside the grade so a
  reader can regrade under a different band.
- **Cost.** With a model in the loop: the harness per-agent token counter, one definition,
  every arm. Without one: payload bytes of captured stdout, reported as the proxy it is
  (`tokens = ceil(bytes / 4)`) and never mixed into the same table as counter figures.
- **Cost ratio is paired.** For each task divide the baseline's cost by this tool's, then take
  the median of the per-task ratios. A median of ratios is not a ratio of medians; both are
  published, and a disagreement between them is part of the result.
- **Wall time**, cold and warm. Cold is the first invocation after the index is built; warm is
  the median of three immediate repeats. Neither is dropped for being unflattering.
- **Tool-call count** per task.
- **Follow-up reach.** A row reaches when it carries all three of a repo-relative path, a
  1-based line on that path, and a reason token (matched symbol, edge kind, or the source line).
  One failing row fails the task. Reach is a property of an output format, not of a task.
- **Setup cost, separate and never amortised**: install wall time, index build wall time,
  on-disk bytes, and the break-even task count. It is never folded into a per-task figure.
- **`not_attempted` is never zero.** A task an arm cannot express is excluded from that arm's
  denominators, counted in its own column, with the reason quoted from that tool's own docs.

## Environment disclosure template

Every results document opens with this block, filled in. Absolute paths are rewritten
bench-relative and the host is not named beyond its architecture.

```
Date            YYYY-MM-DD
Corpus          <repo> @ <full SHA>   (<n> indexed files at the pin)
Tool version    devscout <version> (<git describe or crate version>)
Build           cargo build --release, rustc <version>, <target triple>
Host            <arch> workstation, otherwise idle; <cores> cores, <ram>
Baseline        ripgrep <version>
Bench root      bench/ (throwaway; nothing installed globally)
Isolation       SCOUT_REGISTRY and SCOUT_CONTENT_DB redirected under bench/state/
Network         setup only; offline for every measured invocation
Reps            <n> per cell
Deviations      <anything that differed from this document, or "none">
```

## Rerunning against the pinned corpus

Pins live in [`bench/corpus.lock`](../../bench/corpus.lock). The C# corpus is
`MassTransit/MassTransit` at `855cf1752c94ca9498e0c45ce8d09fdc9e957dd6`.

```sh
cargo build --release
bench/clone-corpus.sh csharp bench/clones/csharp   # shallow fetch at the pin, origin removed

export SCOUT_REGISTRY="$PWD/bench/state/repos.json"
export SCOUT_CONTENT_DB="$PWD/bench/state/content.db"
./target/release/devscout map bench/clones/csharp   # cold build; time and size go in the env block

./target/release/devscout refs <Symbol> --json
./target/release/devscout impact <path/to/File.cs> --hops 2 --json
```

`origin` is removed by the clone script on purpose: an arm that can fetch upstream can read the
answer instead of finding it. Re-run any query three times for the warm figure;
[`bench/README.md`](../../bench/README.md) has the timing harness.

## Resolver precision

A second, independent benchmark family: instead of grading retrieval on a task, it scores
devscout's `uses-member` edges against a **compiler** ground truth. The oracle is
[`tools/scout-semantic`](../../tools/scout-semantic/README.md), a Roslyn console tool that
walks a compiled C# solution and emits one record per member-access, conditional-access,
bare-invocation or bare-read site it finds. The scoring verb is `devscout audit --semantic <refs.jsonl>
--units <units.jsonl>`; [`bench/semantic.sh`](../../bench/semantic.sh) runs the oracle and the
audit in sequence against one corpus solution.

### Metric family

- **Per-edge precision by tier.** Every `uses-member` edge devscout emits is scored true- or
  false-positive against the oracle record at its site, broken out by the edge's resolution
  tier (`precise`, `ext`, `guess`, or the legacy `heuristic` bucket until the `tier` key
  lands).
- **Recall over in-tree member sites.** Denominator = oracle records with `shape == "access"`,
  `external == false`, and a target the graph already carries a definition for (an id in
  `defs.jsonl`, or an enum member's enum id). Reported for `precise`-only, `precise+ext`, and
  all tiers together, and broken down by `receiverKind` (`ident`, `qualified`, `this`, `base`,
  `call`).
- **External-receiver leak.** Sites where every `access` record is `external`, so no in-tree
  target could be correct for an access there. `silent` when devscout emits no edge at such a
  site, or only edges that a `bare` or `name` record of the same line confirms (the read of
  `_logger` in `_logger.LogInformation()`); `leak` when it emits any other edge: a guess-tier
  false positive that name-collision alone could never have produced a true positive for. An edge
  whose name the line also uses on an external receiver (`Write(); _log.Write();`) is never
  confirmed, because it can stand for either call.
  Results up to 0.11.0 used an earlier rule, which had no `name` records and counted every edge
  on a line where all oracle records are external.
- **Structural impossibility.** An edge whose target unit is unreachable from its source
  unit's project-reference closure (or, run without `--units`, whose target is a test-only
  definition referenced from non-test code): a guess that is wrong regardless of naming,
  reported separately from ordinary false positives.
- **Fan-out.** A histogram of candidate count per site (1 / 2 / 3 / 4+), plus the top
  false-positive targets by short name and the top missed targets by id — the shape of where
  precision and recall are actually being lost, not just the headline numbers.

### Join rule

An oracle record and a devscout edge are the same site when `(file, startLine)` match, where
`startLine` is the line the **whole member-access node starts on** — the first token of the
qualifier (`_logger` in `_logger.LogInformation(...)`), not the line of the member name token
itself. This is what devscout's own extractor records for a `uses-member` edge, so it is the
only join key that does not silently misalign a qualifier and member name split across lines.

### Exclusions

- **External targets** (`external: true` in the oracle record) never enter the recall
  denominator — the graph cannot resolve to a definition it never indexed — and are scored
  separately, as silent-correct or leaked, never as an ordinary graph miss.
- **`conditional` (`?.`), `bare` (unqualified invocation) and `name` (bare read of a field,
  property or constant) shapes** are reported on their
  own, outside the headline recall figure, so that figure keeps one denominator across
  releases. Their edges do count in the precision of their tier. `bench/own_member_calls.py`
  compares two graphs and reports how many `bare` calls and `name` reads each one names, and
  which rows a change adds or loses. With `--facts`, `--names` and `--edges`, it judges each added
  row by the position of the reference that the row came from. `map` writes these positions to the
  path in `SCOUT_EDGE_PROVENANCE`. A row is right when the compiler binds a call or a read whose own
  name stands at that position to its member and to the declaration of its owner, in every project
  that compiles the file, and one occurrence proves one row. A write, another owner or no name there
  makes it wrong. A name that the compiler does not resolve, that two projects bind differently or
  that one of them does not report leaves the row undecided, which never counts as right. So does a
  call whose signature the type does not declare, because it binds a local function. This check never reads the `name` records.
  A `refs.jsonl` from before the `name` shape counts each right bare read as wrong; make the
  file again before you score a build that records them.
- **Failed units** (`status != "ok"` in `units.jsonl`) drop their files from the scored
  universe on both sides — an oracle that could not compile a project has no ground truth for
  edges inside it, and a graph edge into or out of it cannot be judged either.

### Two-run protocol

Predictions are registered before the numbers exist, same as everywhere else in this
directory. **Run 0** is the baseline: the current resolver, against the pinned corpus and
fixture, before the resolver changes the fixture was built to motivate land. Its per-tier
bucket sizes — edge counts, site counts — are the denominators every prediction is written
against, so a predicted precision or leak rate is a claim about Run 0's buckets, not about
whatever a later run happens to produce. **Run 1** runs after the resolver changes, same
corpus pin and same fixture, and is reported beside Run 0 rather than overwriting it, so a
regression in one tier alongside an improvement in another stays visible instead of netting
out.

### The oracle

The resolver-precision numbers come from a Roslyn oracle, [`tools/scout-semantic`](../../tools/scout-semantic/README.md),
that compiles a solution and records every member reference with its resolved target. The same
oracle has a second output mode, `--emit flowtrace-facts`, that writes the flow tracer's
per-repository fact set with compilation-resolved types where a text pass runs out (primary
constructors, locals, minimal-API lambdas). This cut emits eight fact kinds -- `message_class`,
`consume`, `publish`, `ctor_field`, `di_binding`, `iface_impl`, `route` and `method_span` --
under a header that names the producer, its version and the compilation; the facts carry no
provenance of their own, and a recognised site whose type does not resolve is counted on stderr
and fails the run under `--strict`. The fixture under `fixtures/csharp-flowtrace/` pins that
output byte-for-byte in CI. Roslyn stays in the sidecar -- the `devscout` binary never links it.

### Scoring with `audit --semantic`

The plumbing verb `devscout audit --semantic <refs.jsonl> [--units F] [--defs F] [--json]
[--assert F] [--fp-sites F]` scores an indexed repository's `uses-member` edges against those
oracle records: precision per tier, recall over in-graph member sites, external-receiver leaks,
structurally impossible edges, and fan-out. `--assert` reads a thresholds file and exits 1 on any
violated or missing key, reporting every one. `--fp-sites` writes one JSON Lines row per false
positive -- file, line, tier, class, the target the resolver bound, and the target(s) the oracle
expected -- for every tier, not only the precise one.

With `--json` anywhere in its arguments, `audit` writes every error (a bad argument, no
repository, no or unreadable `graph.json`, an unreadable input, an `--fp-sites` file it cannot
write, an `--assert` file it cannot read or parse) to stderr, exits 1 and prints nothing on
stdout, so stdout only ever holds the one JSON report. `--assert` violations still go to stderr
after the report. In text mode errors stay on stdout.

### Fixture thresholds

Two fixture solutions carry an oracle snapshot and a thresholds file of their own:
`fixtures/csharp-semantic/` holds the per-tier precision and recall numbers, and
`fixtures/csharp-direction/` holds the base-and-interface direction shapes, including the one
known false positive named in
[How names resolve](../explanation/resolution.md#declaring-type-binding). CI regenerates each
snapshot from the oracle, diffs it against the committed one, then indexes an isolated copy of the
fixture and asserts its thresholds.

## Rust edges

A third benchmark family scores devscout's Rust edges against the references
[`rust-analyzer lsif`](https://rust-analyzer.github.io/) writes for this repository itself.
[`bench/rust_edges.py`](../../bench/rust_edges.py) runs it (see
[`bench/README.md`](../../bench/README.md#rust-edges-rust-analyzer-oracle)); it is standard-library
Python with unit tests on a hand-written LSIF sample.

### Oracle and universe

- A pinned commit is exported with `git archive` into a scratch directory outside every git work
  tree. `rust-analyzer lsif`, `cargo test --offline --all-targets -- --list` and `devscout init
  --no-hooks` all run on that export, offline (`CARGO_NET_OFFLINE=true`) with a scratch
  `CARGO_TARGET_DIR`, and the devscout binary is a release build of the same commit.
- The scored universe is the files of the cargo package's targets: the LSIF documents under the
  export root. `fixtures/`, `bench/` and every other file no target reaches are excluded on both
  sides.
- An LSIF reference is a range whose definition result names ranges other than itself. Its
  target maps to the devscout def with the same file, name and name line (through `graph.names`,
  then the def of that file and name whose span holds the line). A target in no export file is
  external; a target with no such def (a local, a field, a variant, an item inside a function
  body) is "not a recorded item".

### Site classes

Every oracle reference gets a context and a shape from the script's own lexer (string,
raw-string, char and nested-comment aware), read off the source at the reference's position:

- **Context:** plain, macro argument, `macro_rules!` body, attribute or derive, `use` tree.
- **Shape:** path call (a name followed, past an optional turbofish, by `(` and not preceded by
  `.`), method call, path qualifier (followed by `::`), struct literal, type position, macro name,
  other value reference, and the positions rust-analyzer resolves without a name: operator,
  literal, lifetime and whitespace inside an expression.
- **Target:** recorded fn, recorded type, recorded other item, not a recorded item, external.

The split between type positions and value references is lexical and approximate (a unit enum
variant counts as a type position); it never touches the call population.

### Metrics

- **Call edges.** Population: oracle references of shape path call in a plain or macro-argument
  context whose target is a recorded `fn`. Recall: the share of the population that devscout's
  `uses-member` edges match on file, line and target, as multisets. Precision: over every Rust
  `uses-member` edge in the universe, the share with an oracle reference at its file and line
  to its target.
- **Test edges.** Pairs of a test function and a recorded `fn` called at a population site
  inside the test's span. Oracle-side tests come from the script's own `#[test]` scan; devscout's
  are the defs carrying `testMethods`. Precision and recall over the two pair sets.
- **Verdicts.** Every Rust edge of any kind is `match`, `wrong-target` (the oracle resolves the
  same name on that line to something else) or `unconfirmed` (no oracle reference of that name
  there); every non-match is listed and classified. `ambiguous` edges are reported with whether
  the oracle's target is among the candidates.
- **Test sets.** The script's `#[test]` scan is checked per target against the compiler's
  `--list`, by qualified name derived from the module tree, and devscout's recognized tests
  against the scan; every difference is classified. The scan also counts a `test` carried by
  `cfg_attr`, with the predicate unevaluated, and the module tree follows a plain
  `#[path = "..."]` on a `mod x;` declaration to the file it names.
- **Definition mapping.** The share of item-shaped LSIF definitions (a name after `fn`, `struct`,
  `enum`, `union`, `trait`, `mod`, `const`, `static`, `type` or `macro_rules!`) that map to a
  devscout def, with every miss listed.

### Thresholds and protocol

Thresholds were registered before the first measurement: call-edge precision ≥ 0.98 and recall
≥ 0.85; test-edge precision ≥ 0.98 and recall ≥ 0.85. **Run 0** scores the base, mapped by the
base build, before any Rust edge exists: its population is the denominator every later run is
read against, and its site classes check that the oracle sees calls inside macro arguments and
that its definitions map to devscout ids. A **head run** scores a commit carrying the edges; a
defect it exposes is fixed inside the resolver's model and the head run repeats on the new
commit. Both runs are published side by side in `results/`.

## TypeScript reference parity

A scripted run, no model in the loop, asking whether `refs`, `tests` and `impact` answer for
TypeScript symbols, against the `[typescript]` corpus (nrwl/nx at the pin in
[`bench/corpus.lock`](../../bench/corpus.lock)) and one TypeScript-capable peer. The seed rule,
truth rule, adjudication, metrics, gate, arms, isolation rules and predictions are fixed in
[`bench/truth/typescript/preregistration.md`](../../bench/truth/typescript/preregistration.md)
before any arm runs, and `manifest.json` beside it hashes every input.

Rerun, with `$BENCH` the absolute path of a scratch directory outside any checkout and outside your
home directory, where the corpus copies, the arm state and the peer install live, and `$STORE` a
private directory outside every checkout that keeps the pristine clone, each arm's stored outputs,
the transcripts and the scores after the scratch directory is gone. Each arm runs once; its output
directory is copied into `$STORE` as soon as it finishes:

```sh
python3 -B -m unittest discover -s bench -p 'test_ts_parity*.py'

bench/clone-corpus.sh typescript "$STORE/nx-pristine"      # the one network fetch of the corpus
for arm in devscout-base devscout-head crg; do cp -a "$STORE/nx-pristine" "$BENCH/nx-$arm"; done

# the peer, from PyPI only, into an empty cache and a scratch HOME
mkdir -p "$BENCH/install-home"
env -i PATH="$PATH" HOME="$BENCH/install-home" UV_CACHE_DIR="$BENCH/uv-cache" \
  bench/peers/code-review-graph/install.sh "$BENCH/crg-venv"

# each arm from an empty environment; the runner refuses on any guard
bench/ts-parity.sh devscout-base <devscout built from the base commit> "$BENCH/nx-devscout-base" "$BENCH" "$BENCH/out-base"
bench/ts-parity.sh devscout-head <devscout built from the head commit> "$BENCH/nx-devscout-head" "$BENCH" "$BENCH/out-head"
bench/ts-parity.sh crg "$BENCH/crg-venv/bin/code-review-graph" "$BENCH/nx-crg" "$BENCH" "$BENCH/out-crg"
mkdir -p "$STORE/runs" && for out in out-base out-head out-crg; do cp -a "$BENCH/$out" "$STORE/runs/$out"; done

# the scorer as pre-registered (the bench/ts_parity.py whose sha256 manifest.json records) and the
# committed scorer, on the same stored outputs; the corpus root is spelled as the crg arm recorded
# it and holds the pin's files
git show 5f26493:bench/ts_parity.py > "$BENCH/ts_parity_preregistered.py"
python3 -B "$BENCH/ts_parity_preregistered.py" score bench/truth/typescript "$BENCH/nx-crg" \
  "$STORE/scores-preregistered.json" \
  "devscout-base=$STORE/runs/out-base" "devscout-head=$STORE/runs/out-head" "crg=$STORE/runs/out-crg"
python3 -B bench/ts_parity.py score bench/truth/typescript "$BENCH/nx-crg" "$STORE/scores.json" \
  "devscout-base=$STORE/runs/out-base" "devscout-head=$STORE/runs/out-head" "crg=$STORE/runs/out-crg"

# the whole results document, from the two score files and the pre-registered files
python3 -B bench/ts_parity_report.py bench/truth/typescript "$STORE/scores-preregistered.json" "$STORE/scores.json" \
  docs/benchmarks/results/<run date>-typescript-reference-parity.md <run date> <devscout base commit> <devscout head commit>
```

Rendering the same score files again writes the same bytes, so a committed results document is
checked by rerendering it and comparing.

The truth files are regenerated, for audit only, with `ts_parity.py seeds`, `truth`, `flags`
and `seal` against the pristine clone and ripgrep; a regenerated file that differs from the
committed one is a finding, never a replacement. The dated results document reports every
arm's stored commands and outputs, per-seed and pooled figures against the sealed and the raw
truth, every miss and extra classified by the scorer's evidence, the generated where-peers-win
section, the manifest check and the scorer-fix disclosure; no part of it is edited by hand.

## TypeScript module resolution

The [second registration](../../bench/truth/module-resolution-2/preregistration.md) scores the
module-naming sites devscout records against TypeScript 5.9.3. It keeps the first registration's
public repositories, pins, prefixes, TypeScript options and thresholds. Its classifier removes
the documented `outside-envelope` sites before either binary's graph is read. The first
registration and [its result](results/2026-10-15-typescript-module-resolution.md) can be
reproduced from their own registration commit with `bench/truth/module-resolution/`; this run
leaves those inputs and results unchanged.

Run from the repository worktree. `SCRATCH` and `STORE` are separate absolute directories outside
any checkout; `TS` names the installed TypeScript 5.9.3 `typescript.js`. Use one pristine copy per
fixture and arm, at the exact `fixtures.json` and `corpus.lock` pin. First produce truth and its
classification on the pristine fixture, before either arm runs:

```sh
REG=bench/truth/module-resolution-2
python3 -B bench/ts_resolution_envelope.py verify "$REG"
python3 -B bench/ts_resolution.py verify bench/truth/module-resolution
node bench/ts_resolution_sites.cjs "$TS" "$SCRATCH/nx-pristine" nx packages/nx/ "$STORE/nx-truth.tsv"
python3 -B bench/ts_resolution_envelope.py classify "$SCRATCH/nx-pristine" \
  "$STORE/nx-truth.tsv" "$STORE/nx-classified.tsv"
python3 -B bench/ts_resolution_envelope.py count "$STORE"/*-classified.tsv
```

Repeat truth and classification for Pyright (`packages/pyright-internal/`), Schematics
(`src/lib/`) and Vite (`packages/vite/`). The classified files and their hashes precede the first
arm. Build one `devscout` binary from the recorded base commit and another from the registered
head. Run all base fixtures first, then all head fixtures, with fresh copies and isolated state:

```sh
sh bench/ts-resolution.sh "$BASE_BIN" "$SCRATCH/nx-base" "$NX_PIN" \
  "$SCRATCH/nx-base-state" "$STORE/base/nx"
python3 -B bench/ts_resolution_envelope.py score "$REG" nx base \
  "$STORE/nx-classified.tsv" "$STORE/base/nx/graph.json" "$STORE/base/nx/score.json"
sh bench/ts-resolution.sh "$HEAD_BIN" "$SCRATCH/nx-head" "$NX_PIN" \
  "$SCRATCH/nx-head-state" "$STORE/head/nx"
python3 -B bench/ts_resolution_envelope.py score "$REG" nx head \
  "$STORE/nx-classified.tsv" "$STORE/head/nx/graph.json" "$STORE/head/nx/score.json"
```

For each binary, copy and map every directory under `fixtures/module-resolution/` into a separate
scratch case directory with its own HOME, registry and content DB. Keep each case's `graph.json`
at `$STORE/synthetic/<arm>/<case>/graph.json`, then run
`python3 -B bench/ts_resolution_envelope.py synthetic "$REG" <arm>
"$STORE/synthetic/<arm>" "$STORE/synthetic/<arm>-score.json"`. The head must match all 65
registered rows, target or unresolved reason included. After scoring all eight public fixture
graphs, render both arms and both synthetic scores with
`bench/ts_resolution_envelope_report.py <date> <base-commit> <head-commit> <new-results-file>
<eight-score-files> --synthetic <base-score> <head-score>`. Render again to a new scratch path and
compare bytes. The renderer refuses an existing output file.

## Additions (2026-09-28)

Added for the agent-outcome and full peer round
([`results/2026-09-28-agent-outcome-0.8.0.md`](results/2026-09-28-agent-outcome-0.8.0.md)).
Nothing above is changed; earlier results keep their meaning.

### Oracle truth sets (2026-09-28)

The `references` and `impact` tasks gain a second truth set, built by
[`bench/grid/oracle.py`](../../bench/grid/oracle.py) from the `refs.jsonl` that
[`tools/scout-semantic`](../../tools/scout-semantic/README.md) writes for the corpus pin. It
answers the second known hole above: a text-built set cannot hold a reference that exists only
through type inference.

- A record counts only when `ambiguous` is false and `external` is false.
- **references core**: the files, other than the task type's declaring file(s), holding a counted
  record whose `target` is the task type.
- **impact**: hop 1 is the files other than the seed holding a counted record whose `targetFile`
  is the seed; hop 2 is the same relation applied to the hop-1 files, minus the seed and hop 1.
  The graded set is hop 1 plus hop 2, because the task asks `--hops 2`; hop-1 and hop-2 recall
  are printed apart.
- Bands are unchanged. The admissible set is the text truth set, so a file either set holds is
  never counted outside; oracle precision counts files in the core or the admissible set.
- The builder uses the member accesses and calls of `refs.jsonl` and leaves out its `name`
  records of bare reads, so the oracle set is a member-use set: a file
  that names a type only as a type has no record. That is why both grades are published side by
  side, and why neither replaces the other.
- The builder records the input's sha256 and refuses an empty set or a type no record targets.

### Cell states (2026-09-28)

A grid cell is `graded`, `not_attempted` (the tool's own documentation says it cannot express the
task; quoted, per the capability matrix in [peers.md](peers.md)) or `not_run` (the arm could not
be run: install, network, workspace load, service; the reason is stated). The last two are
excluded from the arm's denominators and counted in their own columns.

### Payload and time for MCP and library arms (2026-09-28)

- Payload: CLI arms, stdout bytes (a chain's outputs joined by `----\n`, as before); MCP arms,
  the utf8 bytes of every `content[].text` of every `tools/call` in the cell; repomap, the map's
  bytes. `tokens = ceil(bytes / 4)` for all, and never beside a counter figure.
- Time: CLI arms, wall time around each process; MCP arms, request-to-response time of each
  `tools/call`, summed over a chain, with the server started and ready; repomap, in-process time
  around `get_repo_map`, interpreter start excluded.
- Reach: a tool whose own documentation gives 0-based line numbers does not carry a 1-based line,
  so its rows do not reach.

### Agent-outcome metrics (2026-09-28)

- **Coverage**: the share of the sealed change-site files (the merged fix's production `.cs`
  files) that the lane's final diff touches. Hunk coverage and the graph-only subset (change-site
  files the best single ticket term misses) are printed beside it.
- **Cost**: the sum over the lane's turns of the context tokens each turn read (input, cache read
  and cache creation), from the session's own usage records, with the turn count and the median
  context per turn beside it. Output tokens are reported apart.
- Per ticket and arm: the median and range over five runs; the paired difference is the
  per-ticket `index` median minus the `none` median.
