# MassTransit peer grid, devscout 0.11.0 — 2026-12-20

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](../../../docs/benchmarks/contact.md).

Pre-registration for the pinned MassTransit corpus. No scores or measured timings have been recorded.

## Registered calls and predictions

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
| I1.astgrep | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | not_attempted / not_attempted |  |
| I1.serena | serena-impact-chain `src/MassTransit/JobService/JobService/IJobService.cs` | partial / partial | impact by chaining (capability matrix): get_symbols_overview of the seed, find_referencing_symbols per type, the same for each hop-1 file |
| I1.codeindex | not attempted: "search_code_advanced: Smart search with literal-by-default matching ...; find_files: Locate files using glob patterns; get_file_summary: Analyze file structure, functions, imports, and complexity" (its README, Available Tools) | not_attempted / not_attempted |  |
| I1.repomap | `get_repo_map` chat ['src/MassTransit/JobService/JobService/IJobService.cs'], idents [], token counter of model `gpt-4o`, aider's default map size for that model | partial / partial | the seed added to the chat, as aider does for a file being edited; the map ranks what relates to it; map size is aider's default for the model |
| I1.vector | not attempted: "Search the indexed codebase using natural language queries within a specified absolute path." (search_code, its only query tool, tools/list) | not_attempted / not_attempted |  |
| I2.devscout | `{devscout} -C {C} impact src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs --hops 2 --json` | partial / partial | the earlier rounds' command, unchanged |
| I2.rg | rg-impact-chain `src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs` | partial / partial | the earlier rounds' four-call rg chain: seed declarations, their word hits, those files' declarations, their word hits |
| I2.astgrep | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | not_attempted / not_attempted |  |
| I2.serena | serena-impact-chain `src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs` | partial / partial | impact by chaining (capability matrix): get_symbols_overview of the seed, find_referencing_symbols per type, the same for each hop-1 file |
| I2.codeindex | not attempted: "search_code_advanced: Smart search with literal-by-default matching ...; find_files: Locate files using glob patterns; get_file_summary: Analyze file structure, functions, imports, and complexity" (its README, Available Tools) | not_attempted / not_attempted |  |
| I2.repomap | `get_repo_map` chat ['src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs'], idents [], token counter of model `gpt-4o`, aider's default map size for that model | partial / partial | the seed added to the chat, as aider does for a file being edited; the map ranks what relates to it; map size is aider's default for the model |
| I2.vector | not attempted: "Search the indexed codebase using natural language queries within a specified absolute path." (search_code, its only query tool, tools/list) | not_attempted / not_attempted |  |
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
| L1.crg | `semantic_search_nodes_tool` `{"query": "urn:message:", "repo_root": "{root}"}` | wrong | Graph lookup uses the literal cue without a declaration hint. |
| L2.crg | `semantic_search_nodes_tool` `{"query": "override TimeSpan? Delay", "repo_root": "{root}"}` | wrong | The declaration fragment is passed to the default graph search. |
| R1.crg | `query_graph_tool` `{"pattern": "callers_of", "repo_root": "{root}", "target": "MessageUrn"}`; `query_graph_tool` `{"pattern": "inheritors_of", "repo_root": "{root}", "target": "MessageUrn"}` | wrong / partial | Ordered caller and inheritor queries cover part of the text reference surface. |
| R2.crg | `query_graph_tool` `{"pattern": "callers_of", "repo_root": "{root}", "target": "IJobService"}`; `query_graph_tool` `{"pattern": "inheritors_of", "repo_root": "{root}", "target": "IJobService"}` | partial / partial | Inheritor rows may cover some of the registered reference files. |
| I1.crg | `get_impact_radius_tool` `{"changed_files": ["src/MassTransit/JobService/JobService/IJobService.cs"], "max_depth": 2, "repo_root": "{root}"}` | partial / partial | The default graph impact rows may cover some two-hop dependents. |
| I2.crg | `get_impact_radius_tool` `{"changed_files": ["src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs"], "max_depth": 2, "repo_root": "{root}"}` | partial / partial | The seed file is the only input to graph impact. |
| E1.crg | `semantic_search_nodes_tool` `{"query": "inmemoryoutbox", "repo_root": "{root}"}` | correct | The search cue resembles a code name. |
| E2.crg | `semantic_search_nodes_tool` `{"query": "healthcheck", "repo_root": "{root}"}` | partial | Several declarations can use the retrieval cue. |
| L1.ripwire | `{ripwire} {root} --grep=urn:message: --grep-in=any` | correct | Literal search uses all indexed source spans. |
| L2.ripwire | `{ripwire} {root} --regex=override TimeSpan\? Delay --grep-in=any` | correct | The regex keeps the question mark literal. |
| R1.ripwire | `{ripwire} {root} --uses=MessageUrn` | partial / partial | Use sites can include resolved references outside the declaration. |
| R2.ripwire | `{ripwire} {root} --uses=IJobService` | partial / partial | Use sites can include interface relationships. |
| I1.ripwire | `{ripwire} {root} --graph-query=callers(file(all,"^src/MassTransit/JobService/JobService/IJobService[.]cs$"),2)` | partial / partial | Reverse calls cover part of the registered file relation. |
| I2.ripwire | `{ripwire} {root} --graph-query=callers(file(all,"^src/MassTransit/RetryPolicies/IntervalRetryPolicy[.]cs$"),2)` | partial / partial | The reverse closure starts at symbols of the seed file. |
| E1.ripwire | `{ripwire} {root} --for=inmemoryoutbox` | correct | The task lens uses the original search cue. |
| E2.ripwire | `{ripwire} {root} --for=healthcheck` | partial | The task lens may rank related signatures. |
<!-- /generated -->

## Environment

<!-- generated:grid-environment -->
<!-- /generated -->

## Setup

<!-- generated:grid-setup -->
<!-- /generated -->

## Cell observations

<!-- generated:grid-cells -->
<!-- /generated -->

## Totals

<!-- generated:grid-totals -->
<!-- /generated -->

## Bands

<!-- generated:grid-bands -->
<!-- /generated -->

## Predictions and actuals

<!-- generated:grid-predictions -->
<!-- /generated -->

## Where peers win

<!-- generated:where-peers-win -->
<!-- /generated -->


## Corrections

- 2026-12-20 — metadata: Pre-registered calls and comparison page.
