# Results — agent outcome and the full peer round, devscout 0.8.0, 2026-09-28

> **Registered before measurement.** This document was committed with its predictions before any
> figure in it existed. Every table between `generated` markers is written by the harness from
> committed JSON and checked byte for byte (`python3 -m grid check`, `python3 -m lanes headline
> --check`); none is edited by hand. No earlier results document is edited.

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
<!-- /generated -->

Setup cost, separate from every per-task figure and never amortised into one:

<!-- generated:grid-setup -->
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

### Agent outcome

Registered in the sealed
[`preregistration-0.8.0.md`](../../../bench/truth/agent-outcome/preregistration-0.8.0.md) before
the first lane; results against it are below.

## Agent outcome

<!-- generated:agent-outcome-headline -->
<!-- /generated -->

<!-- generated:agent-outcome-per-ticket -->
<!-- /generated -->

<!-- generated:agent-outcome-judge -->
<!-- /generated -->

<!-- generated:agent-outcome-void -->
<!-- /generated -->

<!-- generated:agent-outcome-predictions -->
<!-- /generated -->

## Peer grid

### Every cell

`Text grade` is the earlier rounds' grade against the text truth set; `Oracle grade` is the same
band against the oracle set, with hop-1 and hop-2 recall printed apart for impact. A
`not attempted` cell quotes the tool's own documentation; a `not run` cell gives the reason.
Neither counts as a miss or enters an arm's denominators.

<!-- generated:grid-cells -->
<!-- /generated -->

### Totals

<!-- generated:grid-totals -->
<!-- /generated -->

### Bands

Band figures are the mean of the band's two tasks. Payload bytes are the byte proxy
(`tokens = ceil(bytes / 4)`), never compared with the agent-outcome counter figures.

<!-- generated:grid-bands -->
<!-- /generated -->

### Where peers win

Generated from the grid: one line per band naming the arm that leads each metric.

<!-- generated:where-peers-win -->
<!-- /generated -->

### Grid predictions vs. actual

<!-- generated:grid-predictions -->
<!-- /generated -->
