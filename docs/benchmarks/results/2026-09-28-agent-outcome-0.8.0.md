# Results — agent outcome and the full peer round, devscout 0.8.0, 2026-09-28

> **Registered before measurement.** This document was committed with its predictions before any
> figure in it existed. Every table between `generated` markers is written by the harness from
> committed JSON and checked byte for byte (`python3 -m grid check`, `python3 -m lanes headline
> --check`); none is edited by hand. No earlier results document is edited.

> The December agent-outcome round is compromised. The release headline awaits a verified
> replacement round. The grid includes six September captures and the December vector capture.

## Agent outcome — original December output

The generated tables in this section reproduce the original detector and scorer output.

<!-- generated:agent-outcome-headline -->
Measured tree `v0.8.0`; included tickets: G1, G2, G3, G4.

| Arm | Runs | File coverage, median (range) | Hunk coverage | Graph-only coverage | Context tokens per run, median | Turns, median | Context tokens per turn, median | Judge correct / partial / wrong | Stopped |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `index` | 16 | 0.225 (0.200–0.750) | 0.074 | 0.000 | 544078.500 | 20 | 34484 | 15 / 0 / 1 | 0 |
| `none` | 14 | 0.325 (0.200–0.750) | 0.106 | 0.100 | 361682 | 16.500 | 28785 | 14 / 0 / 0 | 0 |
<!-- /generated -->

H1 (file coverage) and H2 (context cost) both missed. This meets the
[preregistered falsification condition](../../../bench/truth/agent-outcome-rounds/2026-12-16-0.8.0/preregistration.md)
for the claim that the index improves agent outcomes on graph-shaped tickets on this tree.

All 44 lanes completed, including the four void runs. The judge graded all 40 candidate diffs.
The original detector flagged ten candidates. Its exclusions removed all five `none` runs for
G1 from the paired comparison. The four void runs were below the exclusion threshold.

The [initial agent-outcome round](../../../bench/results/2026-09-28-0.8.0/agent-outcome-status.json)
ended incomplete after account-limit interruptions. The replacement round was sealed before its first
lane, using the same tickets, budgets and predictions. The original tables use the December round.
G1–G3 produced valid judge responses on the first attempt. G4 produced text resembling shell calls
and no verdicts on its first two attempts. Its third attempt returned all ten verdicts within the cap.
The judge streams recorded zero tool calls. The candidate diffs contained zero explicit references
to the index tool name.

<!-- generated:agent-outcome-per-ticket -->
| Ticket | Arm | File coverage, median (range) | Hunk coverage | Graph-only coverage | Context tokens per run, median (range) | Turns, median | Judge correct / partial / wrong | Stopped |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G1 | `index` | 0.200 (0.200–0.200) | 0.000 | 0.000 | 1141299 (678559–1407468) | 27 | 3 / 0 / 0 | 0 |
| G1 | `none` | — | — | — | — | — | 0 / 0 / 0 | 0 |
| G2 | `index` | 0.200 (0.200–0.200) | 0.074 | 0.200 | 230685 (217504–349430) | 14 | 5 / 0 / 0 | 0 |
| G2 | `none` | 0.200 (0.200–0.200) | 0.074 | 0.200 | 307187 (269028–418200) | 17 | 5 / 0 / 0 | 0 |
| G3 | `index` | 0.250 (0.250–0.750) | 0.138 | 0.000 | 1302769 (1029434–1922069) | 28 | 5 / 0 / 0 | 0 |
| G3 | `none` | 0.375 (0.250–0.750) | 0.086 | 0.250 | 1271830.500 (1084875–1380491) | 29.500 | 4 / 0 / 0 | 0 |
| G4 | `index` | 0.400 (0.400–0.400) | 0.286 | 0.000 | 369628 (264869–409598) | 16 | 2 / 0 / 1 | 0 |
| G4 | `none` | 0.400 (0.400–0.400) | 0.286 | 0.000 | 343655 (271913–374376) | 14 | 5 / 0 / 0 | 0 |

Paired per-ticket differences of medians, `index` minus `none`:

| Ticket | File coverage | Hunk coverage | Graph-only coverage | Context tokens per run |
| --- | --- | --- | --- | --- |
| G1 | — | — | — | — |
| G2 | 0.000 | 0.000 | 0.000 | -76502 |
| G3 | -0.125 | 0.052 | -0.250 | 30938.500 |
| G4 | 0.000 | 0.000 | 0.000 | 25973 |
<!-- /generated -->

<!-- generated:agent-outcome-judge -->
| Arm | Correct | Partial | Wrong | Stopped lanes (graded) |
| --- | --- | --- | --- | --- |
| `index` | 15 | 0 | 1 | 0 |
| `none` | 14 | 0 | 0 | 0 |
<!-- /generated -->

<!-- generated:agent-outcome-void -->
| Ticket | Void file coverage | Threshold | Outcome |
| --- | --- | --- | --- |
| G1 | 0.400 | 0.500 | in the headline |
| G2 | 0.000 | 0.500 | in the headline |
| G3 | 0.250 | 0.500 | in the headline |
| G4 | 0.200 | 0.500 | in the headline |

Integrity breaches (left out of every aggregate): G1-index-2, G1-index-4, G1-none-1, G1-none-2, G1-none-3, G1-none-4, G1-none-5, G3-none-3, G4-index-1, G4-index-3.
<!-- /generated -->

<!-- generated:agent-outcome-predictions -->
| Id | Prediction | Verdict | Detail |
| --- | --- | --- | --- |
| H1 | Coverage: on at least 3 of the 4 tickets, the index arm's median file coverage is at least the none arm's plus 0.10. | **MISS** | 0 of 3 tickets hold |
| H2 | Cost: on at least 3 of the 4 tickets, the index arm's median context tokens are at most 0.80 of the none arm's. | **MISS** | 1 of 3 tickets hold |
| H3 | Graph-only sites: on at least 2 tickets, the index arm's median coverage of the change-site files the best single ticket term misses is at least the none arm's plus 0.20. | **MISS** | 0 of 3 tickets hold |
| H4 | Turns: on at least 3 tickets, the index arm's median turn count is below the none arm's. | **MISS** | 2 of 3 tickets hold |
| H5 | Judge: over the included tickets, the index arm has at least as many correct-or-partial runs as the none arm (pooled; stated as index >= 10 of 20 and none >= 8 of 20). | **HOLD** | actual 15 |
| H6 | Judge, none arm: at least 8 of 20 runs correct or partial. | **HOLD** | actual 14 |
| H7 | Magnitude: the index arm's median file coverage over all its runs is at least 0.50. | **MISS** | actual 0.225 |
| H8 | Magnitude: the none arm's median context tokens per run is at least 2,000,000. | **MISS** | actual 361682 |
<!-- /generated -->

[Lane records](../../../bench/results/2026-12-16-0.8.0/lanes/),
[unblinded verdicts](../../../bench/results/2026-12-16-0.8.0/judge.json) and
[aggregate data](../../../bench/results/2026-12-16-0.8.0/headline.json).

## December 17, 2026 correction

An offline replay of all 44 retained streams used the sealed integrity rule and original scorer,
truth, diffs and judge verdicts. The detector had mistaken a search pattern for a path, retained
shell punctuation in paths and resolved some relative paths against the wrong working directory.
This produced six mistaken flags (`G1-none-1` through `G1-none-4`, `G4-index-1` and `G4-index-3`).
The first three of those G1 lanes still fail integrity independently because they redirected
output to `/dev/null`.

The December rule counts explicit redirects outside the clone, including refused attempts.
Descriptor duplication such as `2>&1` names no path. The replay found 38 calls with a
`/dev/null` output redirect across 22 lanes, including two refused calls. It also found three
refused package-cache accesses (`G1-index-2`, `G1-index-4`, `G1-none-5`) and one executed
listing of a session directory (`G3-none-3`). Three of those four lanes also had null-device
redirects. The strict replay excludes 23 distinct candidates. The `index` arm also returned
recursive search results outside its registered tool policy. December remains compromised.

| December calculation | Candidate exclusions | Eligible runs, index / baseline | Median file coverage, index / baseline | Median context tokens per run, index / baseline |
| --- | ---: | --- | --- | --- |
| Original detector | 10 | 16 / 14 | 22.5% / 32.5% | 544,078.5 / 361,682 |
| Corrected, sealed rule | 23 | 8 / 9 | 30% / 40% | 363,177.5 / 348,988 |
| Four-breach sensitivity, ignoring null output redirects | 4 | 18 / 18 | 25% / 22.5% | 475,671.5 / 401,950.5 |

The corrected result restores the G1 comparison and removes the G3 comparison because all five
G3 `index` runs are excluded. H1 (coverage) remains MISS, with 0 of 3 paired tickets holding, and
H2 (context cost) remains MISS, with 1 of 3 holding. The falsification condition still holds.
H4 (turns) remains MISS, moving from 2 of 3 to 1 of 3, and H5 (judge outcomes) moves from HOLD
to MISS. The four-breach sensitivity analysis keeps all four pairs, reverses the direction of
the pooled median coverage difference and moves H4 to HOLD (3 of 4). Both primary predictions
still miss in that analysis. The sensitivity figures describe the effect of the null-device rule
on the December results.

## Measurement design

One measurement of the shipped `v0.8.0` tag against the pinned MassTransit corpus, in two parts
that never share a table:

- **Agent outcome (the headline).** A model solves four sealed tickets, `G1`-`G4`, each a real
  upstream MassTransit issue with a merged fix, five times per arm: `index` (this tool's CLI) and
  `none` (grep, glob and `rg`), plus one no-repository void run per ticket. Coverage is the share
  of the fix's production change-site files the final diff touches; cost is the sum over turns of
  the context tokens each turn read. The protocol is the 2026-09-28 revision in
  [`agentic.md`](../agentic.md); the sealed set is
  [`bench/truth/agent-outcome/`](../../../bench/truth/agent-outcome/).
- **The peer grid (secondary).** The eight scripted tasks of [`2026-08.md`](2026-08.md) for all
  seven arms of [`peers.md`](../peers.md), no model in the loop. The references and impact tasks
  are graded twice: against the text truth set the earlier rounds used, and against a truth set
  built from the compiler oracle's `refs.jsonl` (the rule is in
  [`methodology.md`](../methodology.md#oracle-truth-sets-2026-09-28)).

## Environment

<!-- generated:grid-environment -->
```
Date            Six arms captured 2026-09-28; vector captured 2026-12-16
Corpus          MassTransit/MassTransit @ 855cf1752c94ca9498e0c45ce8d09fdc9e957dd6 (bench/corpus.lock, registered)
Tool version    devscout 0.8.0, tag v0.8.0 (e340fed508dc), built from a `git archive` export
Build           cargo build --release --locked -j 4 --offline, rustc 1.97.1 (8bab26f4f 2026-07-14), aarch64-apple-darwin
Oracle          tools/scout-semantic from the same export, SDK 9.0.305; refs.jsonl sha256 f9b579f0…c3a6
Host            macOS (Darwin 25.2.0), Apple M2 Max, arm64; 12 cores, 64 GiB RAM
Baseline        ripgrep 15.2.0; peers as the arm table below
Bench root      outside the repository, throwaway; one clone per arm, origin never added
Isolation       HOME and TMPDIR per arm; SCOUT_REGISTRY and SCOUT_CONTENT_DB for devscout; SERENA_HOME, TIKTOKEN_CACHE_DIR in the bench root; every proxy variable points at a closed local port
Network         setup only, under one named unlock (listed below); offline for every measured invocation
Reps            cold 1 + warm median of 5 per cell
Deviations      Vector used the registered calls against the same corpus pin in a later capture. MCP and library timing and payload use their documented call shapes.
```

| Arm | Project | Version | State |
| --- | --- | --- | --- |
| `devscout` | https://github.com/H3xas/devscout-rs | 0.8.0 (tag v0.8.0, e340fed508dc) | run |
| `rg` | https://github.com/BurntSushi/ripgrep | 15.2.0 | run |
| `astgrep` | https://github.com/ast-grep/ast-grep | 0.45.1 | run |
| `serena` | https://github.com/oraios/serena | 1.7.0 (C# language server roslyn-language-server 5.5.0-2.26078.4) | run |
| `codeindex` | https://github.com/johnhuang316/code-index-mcp | 2.17.1 | run |
| `repomap` | https://github.com/Aider-AI/aider | 0.86.2 (aider.repomap.RepoMap) | run |
| `vector` | https://github.com/zilliztech/claude-context | @zilliz/claude-context-mcp 0.1.15; Milvus v2.5.4 standalone; Ollama nomic-embed-text | run |

Network: one setup-only unlock: MassTransit history, the public issue and fix records of candidate agent-outcome tickets, and the pinned peers and their assets. Setup-only fetches, each before the measured invocations that needed it:

- dotnet-install.sh (dot.net), then the .NET runtime 10.0.12 into the bench root; serena's C# language server requires a 10.0 runtime and the host had 8.0 and 9.0 (2026-09-27T22:28:54Z to 2026-09-27T22:29:08Z)
- 15 public MassTransit issue records (api.github.com), to draft the agent-outcome tickets (2026-09-27T22:36:34Z to 2026-09-27T22:37:14Z)
- .NET SDK 10.0.401 installed into the bench root and corpus restore into a bench NuGet cache, to let the semantic peer load all 59 projects without restore failures (2026-09-27T23:03:13Z to 2026-09-27T23:04:31Z)
- Not fetched: MassTransit history (a local clone holds it); serena's language server, code-index-mcp, claude-context-mcp, aider and its tokenizer, the Milvus images and the Ollama model were already present and run offline.

Deviations:

- The first three-CLI-arm capture overwrote streams because suffix replacement dropped the arm name. It was set aside, the storage path fixed and unit-tested, and all three arms captured again; only the second capture is graded.
- The semantic peer first loaded a workspace with 26 of 59 projects failing restore because SDK 9 could not target net10.0. That partial capture was set aside. After the setup-only SDK install and restore, all 59 projects loaded without restore failures.
- The next semantic-peer capture used ambiguous bare type names. It was set aside, the documented symbol chain was corrected to use name paths and unit-tested, and a third capture completed with no tool errors. Only that third capture is graded.
- The setup unlock was used only before the invocations that needed its assets; the runtime install preceded every capture, and the SDK install/restore preceded the final semantic-peer capture. Other arms had already run offline when that setup was repeated.
- Host one-minute load was 10 to 28 during the original captures and fell from 17.23 to 13.88 during the later vector capture.
- Vector used local Milvus storage and the installed Ollama model under a loopback-only network sandbox. An initial capture used a partial index because the peer reported completion while its background build was still running. That capture was set aside. The fresh setup waited for background completion and confirmed 5,626 files and 33,700 chunks before the final capture.
- CLI arms time subprocess wall time and count stdout bytes; MCP arms time tool calls and count text content; the repository-map arm excludes interpreter startup and counts map bytes. These shapes are not directly interchangeable.
<!-- /generated -->

Setup cost, separate from every per-task figure and never amortised into one:

<!-- generated:grid-setup -->
| Arm | Setup step | Wall time | On-disk bytes | Break-even |
| --- | --- | --- | --- | --- |
| `devscout` | index build, median of 5 cold rebuilds | 3.072 s | 118,751,395 | never here (slower than rg per task) |
| `rg` | none | — | — | n/a |
| `astgrep` | none | — | — | n/a |
| `serena` | server start and readiness calls | 32.853 s | — | never here (slower than rg per task) |
| `codeindex` | server start and readiness calls | 9.343 s | — | never here (slower than rg per task) |
| `repomap` | first map (tag cache build) | 77.793 s | 9,927,087 | never here (slower than rg per task) |
| `vector` | server start and readiness calls | 602.375 s | — | never here (slower than rg per task) |
<!-- /generated -->

## Registered predictions (2026-09-28, before any measurement)

### Peer grid

Every invocation and every cell's predicted grade, as registered in
[`bench/results/2026-09-28-0.8.0/registration.json`](../../../bench/results/2026-09-28-0.8.0/registration.json).
devscout, `rg` and `ast-grep` cells are predicted to reproduce the 0.8.0 release run's cells
exactly (their oracle grades are that run's file sets graded against the committed
[`oracle.json`](../../../bench/results/2026-09-28-0.8.0/oracle.json)); the peer cells are stated
from each tool's shape before any peer ran. The rationale column records the same-knowledge rule
for each call: a peer gets the search string or symbol the task's skilled `rg` cell uses, through
its own documented tool.

<!-- generated:grid-registered -->
| Cell | Invocation (registered) | Predicted text / oracle | Rationale |
| --- | --- | --- | --- |
| L1.devscout | `{devscout} -C {C} find message urn` | correct | the earlier rounds' command, unchanged |
| L1.rg | `{rg} -n -g *.cs urn:message: {C}` | correct | the earlier rounds' skilled rg command |
| L1.astgrep | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | not_attempted |  |
| L1.serena | `search_for_pattern` `{"paths_include_glob": "**/*.cs", "substring_pattern": "urn:message:"}` | correct | the rg string as its regex search (search_for_pattern takes a regex; case-insensitive cells add (?i) as rg's -i) |
| L1.codeindex | `search_code_advanced` `{"file_pattern": "*.cs", "max_results": null, "pattern": "urn:message:", "regex": false}` | correct | the rg string through search_code_advanced; max_results null returns every match in one call (the server treats null as no limit) |
| L1.repomap | `get_repo_map` chat [], idents ['message', 'urn'], token counter of model `gpt-4o`, aider's default map size for that model | correct | the rg string's words as mentioned identifiers, split on non-word characters as aider splits a chat message; no chat files; map size is aider's default for the model |
| L1.vector | `search_code` `{"extensionFilter": [".cs"], "limit": 50, "path": "{root}", "query": "urn:message:"}` | correct | the rg string as the query; limit 50 is the documented maximum, the nearest it offers to every match |
| L2.devscout | `{devscout} -C {C} find interval retry` | correct | the earlier rounds' command, unchanged |
| L2.rg | `{rg} -n -g *.cs override TimeSpan\? Delay {C}` | correct | the earlier rounds' skilled rg command |
| L2.astgrep | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | not_attempted |  |
| L2.serena | `search_for_pattern` `{"paths_include_glob": "**/*.cs", "substring_pattern": "override TimeSpan\\? Delay"}` | correct | the rg string as its regex search (search_for_pattern takes a regex; case-insensitive cells add (?i) as rg's -i) |
| L2.codeindex | `search_code_advanced` `{"file_pattern": "*.cs", "max_results": null, "pattern": "override TimeSpan\\? Delay", "regex": true}` | correct | the rg string through search_code_advanced; max_results null returns every match in one call (the server treats null as no limit) |
| L2.repomap | `get_repo_map` chat [], idents ['Delay', 'TimeSpan', 'override'], token counter of model `gpt-4o`, aider's default map size for that model | correct | the rg string's words as mentioned identifiers, split on non-word characters as aider splits a chat message; no chat files; map size is aider's default for the model |
| L2.vector | `search_code` `{"extensionFilter": [".cs"], "limit": 50, "path": "{root}", "query": "override TimeSpan? Delay"}` | correct | the rg string as the query; limit 50 is the documented maximum, the nearest it offers to every match |
| R1.devscout | `{devscout} -C {C} refs MessageUrn --all --json` | correct / correct | the earlier rounds' command, unchanged |
| R1.rg | `{rg} -n -w -g *.cs MessageUrn {C}` | correct / correct | the earlier rounds' skilled rg command |
| R1.astgrep | `{astgrep} scan -r rule-R1.yml --color never {C}` | correct / correct | the earlier rounds' identifier rule |
| R1.serena | serena-refs-chain `MessageUrn` | correct / correct | its documented symbol flow: find_symbol for the name, then find_referencing_symbols at each type declaration it returns |
| R1.codeindex | `search_code_advanced` `{"file_pattern": "*.cs", "max_results": null, "pattern": "\\bMessageUrn\\b", "regex": true}` | correct / correct | the rg string through search_code_advanced; max_results null returns every match in one call (the server treats null as no limit) |
| R1.repomap | `get_repo_map` chat [], idents ['MessageUrn'], token counter of model `gpt-4o`, aider's default map size for that model | partial / partial | the rg string's words as mentioned identifiers, split on non-word characters as aider splits a chat message; no chat files; map size is aider's default for the model |
| R1.vector | `search_code` `{"extensionFilter": [".cs"], "limit": 50, "path": "{root}", "query": "MessageUrn"}` | partial / partial | the rg string as the query; limit 50 is the documented maximum, the nearest it offers to every match |
| R2.devscout | `{devscout} -C {C} refs IJobService --json` | partial / correct | the earlier rounds' command, unchanged |
| R2.rg | `{rg} -n -w -g *.cs IJobService {C}` | correct / partial | the earlier rounds' skilled rg command |
| R2.astgrep | `{astgrep} scan -r rule-R2.yml --color never {C}` | correct / partial | the earlier rounds' identifier rule |
| R2.serena | serena-refs-chain `IJobService` | correct / partial | its documented symbol flow: find_symbol for the name, then find_referencing_symbols at each type declaration it returns |
| R2.codeindex | `search_code_advanced` `{"file_pattern": "*.cs", "max_results": null, "pattern": "\\bIJobService\\b", "regex": true}` | correct / partial | the rg string through search_code_advanced; max_results null returns every match in one call (the server treats null as no limit) |
| R2.repomap | `get_repo_map` chat [], idents ['IJobService'], token counter of model `gpt-4o`, aider's default map size for that model | partial / partial | the rg string's words as mentioned identifiers, split on non-word characters as aider splits a chat message; no chat files; map size is aider's default for the model |
| R2.vector | `search_code` `{"extensionFilter": [".cs"], "limit": 50, "path": "{root}", "query": "IJobService"}` | partial / partial | the rg string as the query; limit 50 is the documented maximum, the nearest it offers to every match |
| I1.devscout | `{devscout} -C {C} impact src/MassTransit/JobService/JobService/IJobService.cs --hops 2 --json` | partial / partial | the earlier rounds' command, unchanged |
| I1.rg | rg-impact-chain `src/MassTransit/JobService/JobService/IJobService.cs` | partial / partial | the earlier rounds' four-call rg chain: seed declarations, their word hits, those files' declarations, their word hits |
| I1.astgrep | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | not_attempted |  |
| I1.serena | serena-impact-chain `src/MassTransit/JobService/JobService/IJobService.cs` | partial / partial | impact by chaining (capability matrix): get_symbols_overview of the seed, find_referencing_symbols per type, the same for each hop-1 file |
| I1.codeindex | not attempted: "search_code_advanced: Smart search with literal-by-default matching ...; find_files: Locate files using glob patterns; get_file_summary: Analyze file structure, functions, imports, and complexity" (its README, Available Tools) | not_attempted |  |
| I1.repomap | `get_repo_map` chat ['src/MassTransit/JobService/JobService/IJobService.cs'], idents [], token counter of model `gpt-4o`, aider's default map size for that model | partial / partial | the seed added to the chat, as aider does for a file being edited; the map ranks what relates to it; map size is aider's default for the model |
| I1.vector | not attempted: "Search the indexed codebase using natural language queries within a specified absolute path." (search_code, its only query tool, tools/list) | not_attempted |  |
| I2.devscout | `{devscout} -C {C} impact src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs --hops 2 --json` | partial / partial | the earlier rounds' command, unchanged |
| I2.rg | rg-impact-chain `src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs` | partial / partial | the earlier rounds' four-call rg chain: seed declarations, their word hits, those files' declarations, their word hits |
| I2.astgrep | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | not_attempted |  |
| I2.serena | serena-impact-chain `src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs` | partial / partial | impact by chaining (capability matrix): get_symbols_overview of the seed, find_referencing_symbols per type, the same for each hop-1 file |
| I2.codeindex | not attempted: "search_code_advanced: Smart search with literal-by-default matching ...; find_files: Locate files using glob patterns; get_file_summary: Analyze file structure, functions, imports, and complexity" (its README, Available Tools) | not_attempted |  |
| I2.repomap | `get_repo_map` chat ['src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs'], idents [], token counter of model `gpt-4o`, aider's default map size for that model | partial / partial | the seed added to the chat, as aider does for a file being edited; the map ranks what relates to it; map size is aider's default for the model |
| I2.vector | not attempted: "Search the indexed codebase using natural language queries within a specified absolute path." (search_code, its only query tool, tools/list) | not_attempted |  |
| E1.devscout | `{devscout} -C {C} find outbox` | partial | the earlier rounds' command, unchanged |
| E1.rg | `{rg} -l -g *.cs -i inmemoryoutbox {C}` | correct | the earlier rounds' skilled rg command |
| E1.astgrep | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | not_attempted |  |
| E1.serena | `search_for_pattern` `{"paths_include_glob": "**/*.cs", "substring_pattern": "(?i)inmemoryoutbox"}` | correct | the rg string as its regex search (search_for_pattern takes a regex; case-insensitive cells add (?i) as rg's -i) |
| E1.codeindex | `search_code_advanced` `{"case_sensitive": false, "file_pattern": "*.cs", "max_results": null, "pattern": "inmemoryoutbox", "regex": false}` | correct | the rg string through search_code_advanced; max_results null returns every match in one call (the server treats null as no limit) |
| E1.repomap | `get_repo_map` chat [], idents ['inmemoryoutbox'], token counter of model `gpt-4o`, aider's default map size for that model | wrong | the rg string's words as mentioned identifiers, split on non-word characters as aider splits a chat message; no chat files; map size is aider's default for the model |
| E1.vector | `search_code` `{"extensionFilter": [".cs"], "limit": 50, "path": "{root}", "query": "inmemoryoutbox"}` | correct | the rg string as the query; limit 50 is the documented maximum, the nearest it offers to every match |
| E2.devscout | `{devscout} -C {C} find health check` | correct | the earlier rounds' command, unchanged |
| E2.rg | `{rg} -l -g *.cs -i healthcheck {C}` | correct | the earlier rounds' skilled rg command |
| E2.astgrep | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | not_attempted |  |
| E2.serena | `search_for_pattern` `{"paths_include_glob": "**/*.cs", "substring_pattern": "(?i)healthcheck"}` | correct | the rg string as its regex search (search_for_pattern takes a regex; case-insensitive cells add (?i) as rg's -i) |
| E2.codeindex | `search_code_advanced` `{"case_sensitive": false, "file_pattern": "*.cs", "max_results": null, "pattern": "healthcheck", "regex": false}` | correct | the rg string through search_code_advanced; max_results null returns every match in one call (the server treats null as no limit) |
| E2.repomap | `get_repo_map` chat [], idents ['healthcheck'], token counter of model `gpt-4o`, aider's default map size for that model | wrong | the rg string's words as mentioned identifiers, split on non-word characters as aider splits a chat message; no chat files; map size is aider's default for the model |
| E2.vector | `search_code` `{"extensionFilter": [".cs"], "limit": 50, "path": "{root}", "query": "healthcheck"}` | correct | the rg string as the query; limit 50 is the documented maximum, the nearest it offers to every match |
<!-- /generated -->

Before any new cell is graded, the text grader, run over this round's devscout, `rg` and
`ast-grep` streams, must reproduce the grades, recall, precision and file counts the 0.8.0
release run published for those cells.

## Peer grid

### Every cell

`Text grade` is the earlier rounds' grade against the text truth set; `Oracle grade` is the same
band against the oracle set, with hop-1 and hop-2 recall printed apart for impact. A
`not attempted` cell quotes the tool's own documentation; a `not run` cell gives the reason.
Neither counts as a miss or enters an arm's denominators.

<!-- generated:grid-cells -->
| Task | Arm | Text grade rec/prec | Oracle grade rec/prec | Files | Payload bytes (tokens) | Cold / warm ms | Calls | Reach |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| L1 | `devscout` | correct | — | 10 | 2692 (673) | 217.0 / 183.8 | 1 | yes |
| L1 | `rg` | correct | — | 8 | 3340 (835) | 152.6 / 103.0 | 1 | yes |
| L1 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| L1 | `serena` | correct | — | 8 | 3171 (793) | 1427.4 / 1023.0 | 1 | no |
| L1 | `codeindex` | correct | — | 8 | 4337 (1085) | 109.2 / 102.4 | 1 | yes |
| L1 | `repomap` | wrong | — | 594 | 120236 (30059) | 3745.2 / 3660.6 | 1 | no |
| L1 | `vector` | correct | — | 22 | 30980 (7745) | 1125.7 / 404.0 | 1 | yes |
| L2 | `devscout` | correct | — | 7 | 1393 (349) | 177.7 / 174.7 | 1 | yes |
| L2 | `rg` | correct | — | 4 | 623 (156) | 106.0 / 101.5 | 1 | yes |
| L2 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| L2 | `serena` | correct | — | 4 | 591 (148) | 1163.6 / 1019.3 | 1 | no |
| L2 | `codeindex` | correct | — | 4 | 942 (236) | 107.6 / 100.3 | 1 | yes |
| L2 | `repomap` | wrong | — | 591 | 120079 (30020) | 3665.7 / 3679.9 | 1 | no |
| L2 | `vector` | wrong | — | 32 | 33136 (8284) | 678.0 / 396.2 | 1 | yes |
| R1 | `devscout` | correct 1.000/0.947 | correct 1.000/0.947 | 19 | 10172 (2543) | 279.9 / 279.1 | 1 | yes |
| R1 | `rg` | correct 1.000/0.947 | correct 1.000/0.947 | 19 | 9827 (2457) | 103.1 / 107.7 | 1 | yes |
| R1 | `astgrep` | correct 1.000/0.947 | correct 1.000/0.947 | 19 | 16574 (4144) | 456.9 / 350.4 | 1 | yes |
| R1 | `serena` | correct 1.000/0.947 | correct 1.000/0.947 | 19 | 20408 (5102) | 6793.5 / 2511.1 | 2 | no |
| R1 | `codeindex` | correct 1.000/0.947 | correct 1.000/0.947 | 19 | 12780 (3195) | 104.1 / 111.8 | 1 | yes |
| R1 | `repomap` | wrong 0.056/0.003 | wrong 0.056/0.003 | 358 | 92502 (23126) | 3660.2 / 3737.9 | 1 | no |
| R1 | `vector` | partial 0.500/0.409 | partial 0.500/0.409 | 22 | 23505 (5877) | 742.7 / 395.2 | 1 | yes |
| R2 | `devscout` | partial 1.000/0.667 | correct 1.000/0.917 | 12 | 5189 (1298) | 280.4 / 280.1 | 1 | yes |
| R2 | `rg` | correct 1.000/0.889 | partial 0.571/0.889 | 9 | 1859 (465) | 109.9 / 91.7 | 1 | yes |
| R2 | `astgrep` | correct 1.000/0.889 | partial 0.571/0.889 | 9 | 3065 (767) | 345.7 / 340.3 | 1 | yes |
| R2 | `serena` | correct 1.000/1.000 | partial 0.571/1.000 | 8 | 4601 (1151) | 2503.6 / 2516.7 | 2 | no |
| R2 | `codeindex` | correct 1.000/0.889 | partial 0.571/0.889 | 9 | 2559 (640) | 100.4 / 97.0 | 1 | yes |
| R2 | `repomap` | wrong 0.000/0.000 | wrong 0.000/0.000 | 692 | 134562 (33641) | 3257.0 / 3282.5 | 1 | no |
| R2 | `vector` | partial 1.000/0.250 | partial 0.714/0.281 | 32 | 44304 (11076) | 561.8 / 431.3 | 1 | yes |
| I1 | `devscout` | partial 1.000/0.157 | partial 0.875/0.216; hop 1 1.000, hop 2 0.000 | 51 | 15719 (3930) | 282.0 / 282.4 | 1 | no |
| I1 | `rg` | partial 1.000/0.051 | partial 1.000/0.077; hop 1 1.000, hop 2 1.000 | 156 | 16294 (4074) | 196.3 / 206.7 | 4 | no |
| I1 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| I1 | `serena` | partial 1.000/0.348 | partial 1.000/0.522; hop 1 1.000, hop 2 1.000 | 23 | 28963 (7241) | 11438.9 / 10517.9 | 18 | no |
| I1 | `codeindex` | not attempted: "search_code_advanced: Smart search with literal-by-default matching ...; find_files: Locate files using glob patterns; get_file_summary: Analyze file structure, functions, imports, and complexity" (its README, Available Tools) | — | — | — | — | — | — |
| I1 | `repomap` | wrong 0.000/0.000 | wrong 0.000/0.000; hop 1 0.000, hop 2 0.000 | 87 | 16442 (4111) | 2931.8 / 2848.4 | 1 | no |
| I1 | `vector` | not attempted: "Search the indexed codebase using natural language queries within a specified absolute path." (search_code, its only query tool, tools/list) | — | — | — | — | — | — |
| I2 | `devscout` | partial 1.000/0.098 | partial 1.000/0.098; hop 1 1.000, hop 2 — | 51 | 15959 (3990) | 281.8 / 283.7 | 1 | no |
| I2 | `rg` | partial 1.000/0.060 | partial 1.000/0.060; hop 1 1.000, hop 2 — | 84 | 9561 (2391) | 189.9 / 226.6 | 4 | no |
| I2 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| I2 | `serena` | partial 1.000/0.250 | partial 1.000/0.250; hop 1 1.000, hop 2 — | 20 | 13180 (3295) | 5873.6 / 6017.4 | 12 | no |
| I2 | `codeindex` | not attempted: "search_code_advanced: Smart search with literal-by-default matching ...; find_files: Locate files using glob patterns; get_file_summary: Analyze file structure, functions, imports, and complexity" (its README, Available Tools) | — | — | — | — | — | — |
| I2 | `repomap` | wrong 0.000/0.000 | wrong 0.000/0.000; hop 1 0.000, hop 2 — | 70 | 15851 (3963) | 2987.5 / 2909.5 | 1 | no |
| I2 | `vector` | not attempted: "Search the indexed codebase using natural language queries within a specified absolute path." (search_code, its only query tool, tools/list) | — | — | — | — | — | — |
| E1 | `devscout` | partial (carried) | — | 36 | 8341 (2086) | 176.6 / 174.1 | 1 | yes |
| E1 | `rg` | correct | — | 80 | 7368 (1842) | 107.1 / 89.7 | 1 | no |
| E1 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| E1 | `serena` | correct | — | 80 | 28226 (7057) | 1083.8 / 1184.5 | 1 | no |
| E1 | `codeindex` | correct | — | 80 | 52923 (13231) | 147.8 / 137.4 | 1 | yes |
| E1 | `repomap` | wrong | — | 599 | 120124 (30031) | 3839.0 / 3708.8 | 1 | no |
| E1 | `vector` | correct | — | 34 | 71357 (17840) | 606.2 / 399.9 | 1 | yes |
| E2 | `devscout` | correct | — | 22 | 6392 (1598) | 173.9 / 177.4 | 1 | yes |
| E2 | `rg` | correct | — | 16 | 1431 (358) | 83.7 / 88.6 | 1 | no |
| E2 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| E2 | `serena` | correct | — | 16 | 11049 (2763) | 1124.9 / 1080.5 | 1 | no |
| E2 | `codeindex` | correct | — | 16 | 19048 (4762) | 111.9 / 117.3 | 1 | yes |
| E2 | `repomap` | wrong | — | 600 | 120250 (30063) | 3699.8 / 3703.7 | 1 | no |
| E2 | `vector` | correct | — | 31 | 39409 (9853) | 555.0 / 417.1 | 1 | yes |
<!-- /generated -->

### Totals

<!-- generated:grid-totals -->
| Arm | Text: correct / partial / wrong | Oracle (references, impact): correct / partial / wrong | Not attempted | Not run |
| --- | --- | --- | --- | --- |
| `devscout` | 4 / 4 / 0 | 2 / 2 / 0 | 0 | 0 |
| `rg` | 6 / 2 / 0 | 1 / 3 / 0 | 0 | 0 |
| `astgrep` | 2 / 0 / 0 | 1 / 1 / 0 | 6 | 0 |
| `serena` | 6 / 2 / 0 | 1 / 3 / 0 | 0 | 0 |
| `codeindex` | 6 / 0 / 0 | 1 / 1 / 0 | 2 | 0 |
| `repomap` | 0 / 0 / 8 | 0 / 0 / 4 | 0 | 0 |
| `vector` | 3 / 2 / 1 | 0 / 2 / 0 | 2 | 0 |
<!-- /generated -->

### Bands

Band figures are the mean of the band's two tasks. Payload bytes are the byte proxy
(`tokens = ceil(bytes / 4)`), never compared with the agent-outcome counter figures.

<!-- generated:grid-bands -->
| Band | Arm | Mean warm ms | Mean payload bytes | Mean tool calls | Reach |
| --- | --- | --- | --- | --- | --- |
| locate | `devscout` | 179.2 | 2042 | 1.0 | 100% |
| locate | `rg` | 102.2 | 1982 | 1.0 | 100% |
| locate | `astgrep` | not attempted | — | — | — |
| locate | `serena` | 1021.1 | 1881 | 1.0 | 0% |
| locate | `codeindex` | 101.3 | 2640 | 1.0 | 100% |
| locate | `repomap` | 3670.2 | 120158 | 1.0 | 0% |
| locate | `vector` | 400.1 | 32058 | 1.0 | 100% |
| references | `devscout` | 279.6 | 7680 | 1.0 | 100% |
| references | `rg` | 99.7 | 5843 | 1.0 | 100% |
| references | `astgrep` | 345.4 | 9820 | 1.0 | 100% |
| references | `serena` | 2513.9 | 12504 | 2.0 | 0% |
| references | `codeindex` | 104.4 | 7670 | 1.0 | 100% |
| references | `repomap` | 3510.2 | 113532 | 1.0 | 0% |
| references | `vector` | 413.2 | 33904 | 1.0 | 100% |
| impact | `devscout` | 283.0 | 15839 | 1.0 | 0% |
| impact | `rg` | 216.6 | 12928 | 4.0 | 0% |
| impact | `astgrep` | not attempted | — | — | — |
| impact | `serena` | 8267.6 | 21072 | 15.0 | 0% |
| impact | `codeindex` | not attempted | — | — | — |
| impact | `repomap` | 2878.9 | 16146 | 1.0 | 0% |
| impact | `vector` | not attempted | — | — | — |
| e2e-retrieval | `devscout` | 175.8 | 7366 | 1.0 | 100% |
| e2e-retrieval | `rg` | 89.2 | 4400 | 1.0 | 0% |
| e2e-retrieval | `astgrep` | not attempted | — | — | — |
| e2e-retrieval | `serena` | 1132.5 | 19638 | 1.0 | 0% |
| e2e-retrieval | `codeindex` | 127.3 | 35986 | 1.0 | 100% |
| e2e-retrieval | `repomap` | 3706.2 | 120187 | 1.0 | 0% |
| e2e-retrieval | `vector` | 408.5 | 55383 | 1.0 | 100% |
<!-- /generated -->

### Where peers win

Generated from the grid: one line per band naming the arm that leads each metric.

<!-- generated:where-peers-win -->
- **locate** — correctness by text grade codeindex, devscout, rg, serena (tie); payload bytes serena; warm wall time codeindex; tool calls tie, every graded arm (codeindex, devscout, repomap, rg, serena, vector); reach codeindex, devscout, rg, vector (tie); not attempted: astgrep.
- **references** — correctness by text grade astgrep, codeindex, rg, serena (tie); correctness by oracle grade devscout; precision serena; payload bytes rg; warm wall time rg; tool calls astgrep, codeindex, devscout, repomap, rg, vector (tie); reach astgrep, codeindex, devscout, rg, vector (tie).
- **impact** — correctness by text grade devscout, rg, serena (tie); correctness by oracle grade devscout, rg, serena (tie); precision serena; payload bytes rg; warm wall time rg; tool calls devscout, repomap (tie); reach tie, every graded arm (devscout, repomap, rg, serena); not attempted: astgrep, codeindex, vector.
- **e2e-retrieval** — correctness by text grade codeindex, rg, serena, vector (tie); payload bytes rg; warm wall time rg; tool calls tie, every graded arm (codeindex, devscout, repomap, rg, serena, vector); reach codeindex, devscout, vector (tie); not attempted: astgrep.
<!-- /generated -->

### Grid predictions vs. actual

<!-- generated:grid-predictions -->
| Cell | Predicted text / oracle | Actual text / oracle | Verdict |
| --- | --- | --- | --- |
| L1.devscout | correct | correct | **HOLD** |
| L1.rg | correct | correct | **HOLD** |
| L1.astgrep | not_attempted | not_attempted | **HOLD** |
| L1.serena | correct | correct | **HOLD** |
| L1.codeindex | correct | correct | **HOLD** |
| L1.repomap | correct | wrong | **MISS** |
| L1.vector | correct | correct | **HOLD** |
| L2.devscout | correct | correct | **HOLD** |
| L2.rg | correct | correct | **HOLD** |
| L2.astgrep | not_attempted | not_attempted | **HOLD** |
| L2.serena | correct | correct | **HOLD** |
| L2.codeindex | correct | correct | **HOLD** |
| L2.repomap | correct | wrong | **MISS** |
| L2.vector | correct | wrong | **MISS** |
| R1.devscout | correct / correct | correct / correct | **HOLD** |
| R1.rg | correct / correct | correct / correct | **HOLD** |
| R1.astgrep | correct / correct | correct / correct | **HOLD** |
| R1.serena | correct / correct | correct / correct | **HOLD** |
| R1.codeindex | correct / correct | correct / correct | **HOLD** |
| R1.repomap | partial / partial | wrong / wrong | **MISS** |
| R1.vector | partial / partial | partial / partial | **HOLD** |
| R2.devscout | partial / correct | partial / correct | **HOLD** |
| R2.rg | correct / partial | correct / partial | **HOLD** |
| R2.astgrep | correct / partial | correct / partial | **HOLD** |
| R2.serena | correct / partial | correct / partial | **HOLD** |
| R2.codeindex | correct / partial | correct / partial | **HOLD** |
| R2.repomap | partial / partial | wrong / wrong | **MISS** |
| R2.vector | partial / partial | partial / partial | **HOLD** |
| I1.devscout | partial / partial | partial / partial | **HOLD** |
| I1.rg | partial / partial | partial / partial | **HOLD** |
| I1.astgrep | not_attempted | not_attempted | **HOLD** |
| I1.serena | partial / partial | partial / partial | **HOLD** |
| I1.codeindex | not_attempted | not_attempted | **HOLD** |
| I1.repomap | partial / partial | wrong / wrong | **MISS** |
| I1.vector | not_attempted | not_attempted | **HOLD** |
| I2.devscout | partial / partial | partial / partial | **HOLD** |
| I2.rg | partial / partial | partial / partial | **HOLD** |
| I2.astgrep | not_attempted | not_attempted | **HOLD** |
| I2.serena | partial / partial | partial / partial | **HOLD** |
| I2.codeindex | not_attempted | not_attempted | **HOLD** |
| I2.repomap | partial / partial | wrong / wrong | **MISS** |
| I2.vector | not_attempted | not_attempted | **HOLD** |
| E1.devscout | partial | partial | **HOLD** |
| E1.rg | correct | correct | **HOLD** |
| E1.astgrep | not_attempted | not_attempted | **HOLD** |
| E1.serena | correct | correct | **HOLD** |
| E1.codeindex | correct | correct | **HOLD** |
| E1.repomap | wrong | wrong | **HOLD** |
| E1.vector | correct | correct | **HOLD** |
| E2.devscout | correct | correct | **HOLD** |
| E2.rg | correct | correct | **HOLD** |
| E2.astgrep | not_attempted | not_attempted | **HOLD** |
| E2.serena | correct | correct | **HOLD** |
| E2.codeindex | correct | correct | **HOLD** |
| E2.repomap | wrong | wrong | **HOLD** |
| E2.vector | correct | correct | **HOLD** |

49 HOLD, 7 MISS.
<!-- /generated -->
