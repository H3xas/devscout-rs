# MassTransit peer grid, devscout 0.11.0 — 2026-12-20

The original tables record the earlier build. The [final 0.11.0 remeasurement](#final-0110-remeasurement) used the 0.11.0 build from `e1e311f9b2ec`.

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](../contact.md).

The nine arms ran on MassTransit at `855cf1752c94ca9498e0c45ce8d09fdc9e957dd6` using
the [committed calls and predictions](../../../bench/results/2026-12-20-0.11.0/registration.json).
DevScout 0.11.0 was built from `8f5f938bf1decf39d51d46fa5349048abffeb9d2`. The two
corpora ran in the same 25m 58s exclusive window. This page reports the C# cells and separate
plain `R1n` control. The [Nx parity report](2026-12-20-typescript-reference-parity-0.11.0.md)
uses the same DevScout build.

## Observations

- Across eight tasks, ripgrep 15.2.0 recorded six correct and two partial text-truth grades.
  Code-index-mcp 2.17.1 recorded six correct grades on the six tasks it attempted. Serena 1.7.0
  recorded five correct and three partial. DevScout 0.11.0 recorded four correct and four partial.
  On R2, DevScout 0.11.0 moves from partial on text truth to correct against the compiler oracle.
  Ripgrep 15.2.0, ast-grep 0.45.1, Serena 1.7.0 and code-index-mcp 2.17.1 move from correct to
  partial. Both truth sets remain visible below.
- Ripwire 0.6.8 returned the credited locate files on L1 and L2 with its literal and regex calls.
  Its task retrieval returned the credited file on E2. Its I2 reverse-call query returned 15 files
  and earned a partial grade against both truth sets. Ripwire labels the graph counts as floors
  and reports unresolved and ambiguous edges.
- We did not observe answer rows from Ripwire 0.6.8 for I1 or E1 in this run. I1 reported zero shown
  graph rows for the registered reverse-call expression. E1 reported `no_candidates` for the
  registered task cue. These were tool answers from a ready map. The two impact arguments use
  the pre-capture `file(all, ...)` correction, with the original anchored seed paths and hop count.
- We did not observe matching graph search nodes for code-review-graph 2.3.7 on L1 or L2 in this run.
  Its reference calls reported tool-level ambiguity on R1 and R2, so the candidate declarations
  did not earn answer-row credit. Both impact responses reported truncation. Its E1 response
  returned 20 distinct files and earned a partial grade.
- We graded 62 of 72 cells. The ten `not_attempted` cells follow the registered call scope.
  All nine arms finished setup and every attempted grid call yielded a gradable response.
  A tool-produced empty answer has a grade and zero answer files. A refused, failed or unavailable
  invocation would be `not_run`, with the reason retained separately.

## Scope

The four bands test registered retrieval, references and file-impact calls on one pinned C#
repository. Grades depend on the task cues, answer parser and the two stated truth sets.
Timings and payload sizes describe these commands and this host. Whole-workflow costs,
editing and refactoring quality, other versions and repositories, and general tool capability
are outside this comparison. Impact counts from reverse call graphs, lexical searches and
compiler references cover different relationships, so a larger result is not necessarily more precise.

## Reproduce the setup and calls

Use fresh origin-free copies at the registered commit. Substitute the absolute clone root for
`{root}`, its C# scope for `{C}`, and the verified local binary for each binary placeholder. The
[registration JSON](../../../bench/results/2026-12-20-0.11.0/registration.json) preserves CLI argument arrays, ordered MCP
calls and readiness arguments. The [grid adapters](../../../bench/grid/arms.py) expand the registered
rg impact and Serena reference chains. The [capture code](../../../bench/grid/capture.py) defines
the environment, AST rules, setup timing and output accounting.

| Arm | Build or package | Setup command or MCP call |
| --- | --- | --- |
| DevScout | 0.11.0 | `devscout -C {C} map .`, five fresh index builds |
| ripgrep | 15.2.0 | No index setup |
| ast-grep | 0.45.1 | No index setup. The capture code writes `rule-R1.yml` and `rule-R2.yml` for `scan` |
| Serena | 1.7.0, Roslyn language server 5.5.0-2.26078.4 | `serena start-mcp-server --project {root} --context agent --transport stdio --enable-web-dashboard False --open-web-dashboard False --enable-gui-log-window False`, then `get_symbols_overview` |
| code-index-mcp | 2.17.1 | `uvx --offline code-index-mcp==2.17.1`, then `set_project_path` and `build_deep_index` |
| Aider RepoMap | 0.86.2 | Run the [RepoMap shim](../../../bench/grid/repomap_shim.py) with the Aider Python environment and `get_repo_map`, no chat files, and the local token budget for `gpt-4o` |
| claude-context | `@zilliz/claude-context-mcp` 0.1.15 | `node` with the installed package's `dist/index.js`, then `index_codebase` and `get_indexing_status` through completion |
| code-review-graph (CRG) | 2.3.7, locked wheel | `crg serve --repo {root}` with an isolated `CRG_DATA_DIR`, then `build_or_update_graph_tool` with `full_rebuild=true` and `postprocess="minimal"` |
| Ripwire | 0.6.8, macOS arm64, build `cd11226a6` | `ripwire --help` and `ripwire {root}` under an isolated `TMPDIR` |

The setup receipts record the MCP servers' self-reported versions separately from package
versions: Serena 1.28.1, CodeIndexer 1.30.0, Context MCP Server 1.0.0, and code-review-graph
3.2.4. The CRG binary and wheel identities are in the registration. The vector arm used
Milvus v2.5.4 with local storage, etcd v3.5.16, and the loopback Ollama
`nomic-embed-text` model with SHA256 digest
`0a109f422b47e3a30ba2b10eca18548e944e8a23073ee3f3e947efcf3c45e59f`.
The Ollama version endpoint returned 0.31.1 when checked after the run. The readiness receipt
records completed background indexing before vector queries. No generative model was launched.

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
```
Date            2026-12-20
Corpus          MassTransit/MassTransit 855cf1752c94ca9498e0c45ce8d09fdc9e957dd6
Release         8f5f938bf1decf39d51d46fa5349048abffeb9d2
Runtime         macOS arm64, Python 3.12.9
Repetitions     1 cold and 5 warm per cell; setup timed separately
```

| Arm | Project | Version | State |
| --- | --- | --- | --- |
| `devscout` | https://github.com/H3xas/devscout-rs | 0.11.0 | run |
| `rg` | https://github.com/BurntSushi/ripgrep | 15.2.0 | run |
| `astgrep` | https://github.com/ast-grep/ast-grep | 0.45.1 | run |
| `serena` | https://github.com/oraios/serena | 1.7.0 (C# language server roslyn-language-server 5.5.0-2.26078.4) | run |
| `codeindex` | https://github.com/johnhuang316/code-index-mcp | 2.17.1 | run |
| `repomap` | https://github.com/Aider-AI/aider | 0.86.2 (aider.repomap.RepoMap) | run |
| `vector` | https://github.com/zilliztech/claude-context | @zilliz/claude-context-mcp 0.1.15; Milvus v2.5.4 standalone; Ollama nomic-embed-text | run |
| `crg` | https://github.com/tirth8205/code-review-graph | 2.3.7 | run |
| `ripwire` | https://github.com/redhat-et/ripwire | 0.6.8 | run |

devscout 0.11.0 at 8f5f938bf1decf39d51d46fa5349048abffeb9d2, on MassTransit 855cf1752c94ca9498e0c45ce8d09fdc9e957dd6.
CRG references report callers and inheritors. Ripwire impact reports the two-hop reverse call graph from symbols in the seed file. The calls use the peer defaults.
Caps, ambiguous targets and explicit empty results are recorded per cell.

Network: Pinned setup assets only; measured subprocesses restrict outbound traffic. Setup-only fetches, each before the measured invocations that needed it:

- Nx history at 1ce5e91f5ec13cf8812f3e67e1fae33079336876 (19:12:53–19:13:53 UTC)
- Milvus v2.5.4 (Linux arm64) (19:12:58–19:15:15 UTC)
- Not fetched: The registered vector window reuses etcd v3.5.16 and the existing local Ollama model. Milvus uses local storage as in the retained prior vector run..

Deviations:

- The pinned MinIO image pull was denied during setup. This round used the earlier run's local-storage recipe with the same registered Milvus and etcd versions.
- The two Ripwire impact calls used the file(all, ...) grammar verified before registration. The timed calls used the committed argv.
- The operator retained the local vector services after capture. No arm was repeated.
<!-- /generated -->

## Setup

Break-even uses the mean warm-time saving against ripgrep 15.2.0 across tasks shared with that
arm. Code-review-graph 2.3.7 was faster than ripgrep 15.2.0 on six of the eight shared tasks in
this run. Across all eight, it averaged 146.7 ms more per task.

<!-- generated:grid-setup -->
| Arm | Setup step | Wall time | On-disk bytes | Break-even (average across shared tasks) |
| --- | --- | --- | --- | --- |
| `devscout` | index build, median of 5 cold rebuilds | 12.859 s | 134,427,660 | No break-even at the observed mean |
| `rg` | none | — | — | n/a |
| `astgrep` | none | — | — | n/a |
| `serena` | server start and readiness calls | 34.681 s | — | No break-even at the observed mean |
| `codeindex` | server start and readiness calls | 12.957 s | — | No break-even at the observed mean |
| `repomap` | first map (tag cache build) | 89.410 s | 12,573,239 | No break-even at the observed mean |
| `vector` | server start and readiness calls | 541.996 s | — | No break-even at the observed mean |
| `crg` | server start and readiness calls | 44.258 s | — | No break-even at the observed mean |
| `ripwire` | first map (isolated cache) | 1.286 s | 19,153,185 | No break-even at the observed mean |
<!-- /generated -->

## Cell observations

The payload column counts bytes as returned, including absolute paths from the harness.
Code-review-graph 2.3.7 repeated the 180-character scratch root in its answer paths.
That made its returned byte counts and byte-based token estimates about 2.0 to 2.5 times the counts
with the root shortened to a 6-character placeholder. I1 returned 599,877 bytes versus 244,221, and
E2 9,829 versus 4,957.
Using the placeholder counts gives the same payload leaders in all four bands.

<!-- generated:grid-cells -->
| Task | Arm | Text grade rec/prec | Oracle grade rec/prec | Files | Payload bytes (tokens) | Cold / warm ms | Calls | Reach |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| L1 | `devscout` | correct | — | 10 | 2744 (686) | 799.4 / 799.6 | 1 | yes |
| L1 | `rg` | correct | — | 8 | 3340 (835) | 190.5 / 158.4 | 1 | yes |
| L1 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| L1 | `serena` | correct | — | 8 | 3171 (793) | 1605.5 / 1221.9 | 1 | no |
| L1 | `codeindex` | correct | — | 8 | 4337 (1085) | 123.1 / 132.9 | 1 | yes |
| L1 | `repomap` | wrong | — | 591 | 119362 (29841) | 4907.2 / 4736.4 | 1 | no |
| L1 | `vector` | correct | — | 20 | 27585 (6897) | 743.1 / 398.6 | 1 | yes |
| L1 | `crg` | wrong (We did not observe a matching answer in this run.) | — | 0 | 650 (163) | 62.5 / 63.5 | 1 | no |
| L1 | `ripwire` | correct | — | 9 | 6960 (1740) | 669.6 / 555.8 | 1 | yes |
| L2 | `devscout` | correct | — | 7 | 1462 (366) | 850.4 / 890.8 | 1 | yes |
| L2 | `rg` | correct | — | 4 | 623 (156) | 138.0 / 117.2 | 1 | yes |
| L2 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| L2 | `serena` | correct | — | 4 | 591 (148) | 1425.0 / 1209.0 | 1 | no |
| L2 | `codeindex` | correct | — | 4 | 942 (236) | 131.5 / 125.5 | 1 | yes |
| L2 | `repomap` | wrong | — | 480 | 92707 (23177) | 3818.9 / 3988.9 | 1 | no |
| L2 | `vector` | wrong | — | 31 | 34576 (8644) | 619.8 / 528.4 | 1 | yes |
| L2 | `crg` | wrong (We did not observe a matching answer in this run.) | — | 0 | 674 (169) | 278.0 / 83.7 | 1 | no |
| L2 | `ripwire` | correct | — | 4 | 2801 (701) | 518.6 / 563.7 | 1 | yes |
| R1 | `devscout` | correct 1.000/0.947 | correct 1.000/0.947 | 19 | 10272 (2568) | 909.3 / 824.7 | 1 | yes |
| R1 | `rg` | correct 1.000/0.947 | correct 1.000/0.947 | 19 | 9827 (2457) | 180.0 / 128.9 | 1 | yes |
| R1 | `astgrep` | correct 1.000/0.947 | correct 1.000/0.947 | 19 | 16574 (4144) | 698.0 / 620.9 | 1 | yes |
| R1 | `serena` | partial 0.444/0.889 | partial 0.444/0.889 | 9 | 7020 (1755) | 31687.6 / 4594.7 | 2 | no |
| R1 | `codeindex` | correct 1.000/0.947 | correct 1.000/0.947 | 19 | 12780 (3195) | 127.7 / 134.4 | 1 | yes |
| R1 | `repomap` | wrong 0.111/0.004 | wrong 0.111/0.004 | 481 | 134213 (33554) | 3863.6 / 3901.0 | 1 | no |
| R1 | `vector` | partial 0.500/0.409 | partial 0.500/0.409 | 22 | 22893 (5724) | 395.3 / 402.1 | 1 | yes |
| R1 | `crg` | wrong 0.000/0.000 (ambiguous target, We did not observe a matching answer in this run.) | wrong 0.000/0.000 | 0 | 38074 (9519) | 131.0 / 106.5 | 2 | no |
| R1 | `ripwire` | wrong 0.000/0.000 (counts are a floor, graph ambiguity, unresolved graph edges) | wrong 0.000/0.000 | 1 | 1069 (268) | 1033.3 / 544.9 | 1 | yes |
| R2 | `devscout` | partial 1.000/0.667 | correct 1.000/0.917 | 12 | 5311 (1328) | 808.3 / 807.3 | 1 | yes |
| R2 | `rg` | correct 1.000/0.889 | partial 0.571/0.889 | 9 | 1859 (465) | 128.5 / 119.0 | 1 | yes |
| R2 | `astgrep` | correct 1.000/0.889 | partial 0.571/0.889 | 9 | 3065 (767) | 615.1 / 599.1 | 1 | yes |
| R2 | `serena` | correct 1.000/1.000 | partial 0.571/1.000 | 8 | 4601 (1151) | 5124.0 / 4486.7 | 2 | no |
| R2 | `codeindex` | correct 1.000/0.889 | partial 0.571/0.889 | 9 | 2559 (640) | 142.2 / 149.3 | 1 | yes |
| R2 | `repomap` | wrong 0.000/0.000 | wrong 0.000/0.000 | 607 | 112490 (28123) | 3484.3 / 3625.5 | 1 | no |
| R2 | `vector` | partial 1.000/0.242 | partial 0.714/0.273 | 33 | 43935 (10984) | 439.6 / 409.3 | 1 | yes |
| R2 | `crg` | wrong 0.000/0.000 (ambiguous target, We did not observe a matching answer in this run.) | wrong 0.000/0.000 | 0 | 34216 (8554) | 86.8 / 85.5 | 2 | no |
| R2 | `ripwire` | wrong 0.125/1.000 (counts are a floor, graph ambiguity, unresolved graph edges) | wrong 0.000/1.000 | 1 | 1076 (269) | 551.7 / 545.1 | 1 | yes |
| I1 | `devscout` | partial 1.000/0.157 | partial 0.875/0.216; hop 1 1.000, hop 2 0.000 | 51 | 15774 (3944) | 1648.7 / 1236.9 | 1 | no |
| I1 | `rg` | partial 1.000/0.051 | partial 1.000/0.077; hop 1 1.000, hop 2 1.000 | 156 | 16294 (4074) | 244.5 / 311.2 | 4 | no |
| I1 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| I1 | `serena` | partial 1.000/0.348 | partial 1.000/0.522; hop 1 1.000, hop 2 1.000 | 23 | 28963 (7241) | 14435.4 / 11438.2 | 18 | no |
| I1 | `codeindex` | not attempted: "search_code_advanced: Smart search with literal-by-default matching ...; find_files: Locate files using glob patterns; get_file_summary: Analyze file structure, functions, imports, and complexity" (its README, Available Tools) | — | — | — | — | — | — |
| I1 | `repomap` | wrong 0.000/0.000 | wrong 0.000/0.000; hop 1 0.000, hop 2 0.000 | 67 | 13419 (3355) | 3458.7 / 3127.4 | 1 | no |
| I1 | `vector` | not attempted: "Search the indexed codebase using natural language queries within a specified absolute path." (search_code, its only query tool, tools/list) | — | — | — | — | — | — |
| I1 | `crg` | wrong 0.000/0.000 (truncated) | wrong 0.000/0.000; hop 1 0.000, hop 2 0.000 | 500 | 599877 (149970) | 1985.0 / 978.4 | 1 | no |
| I1 | `ripwire` | wrong 0.000/0.000 (counts are a floor, graph ambiguity, unresolved graph edges, We did not observe a matching answer in this run.) | wrong 0.000/0.000; hop 1 0.000, hop 2 0.000 | 0 | 1008 (252) | 532.6 / 551.9 | 1 | no |
| I2 | `devscout` | partial 1.000/0.098 | partial 1.000/0.098; hop 1 1.000, hop 2 — | 51 | 16026 (4007) | 1267.7 / 907.1 | 1 | no |
| I2 | `rg` | partial 1.000/0.060 | partial 1.000/0.060; hop 1 1.000, hop 2 — | 84 | 9561 (2391) | 266.4 / 244.8 | 4 | no |
| I2 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| I2 | `serena` | partial 0.800/0.200 | partial 1.000/0.200; hop 1 1.000, hop 2 — | 20 | 12910 (3228) | 7134.1 / 6585.4 | 10 | no |
| I2 | `codeindex` | not attempted: "search_code_advanced: Smart search with literal-by-default matching ...; find_files: Locate files using glob patterns; get_file_summary: Analyze file structure, functions, imports, and complexity" (its README, Available Tools) | — | — | — | — | — | — |
| I2 | `repomap` | wrong 0.000/0.000 | wrong 0.000/0.000; hop 1 0.000, hop 2 — | 68 | 15638 (3910) | 3223.7 / 3406.5 | 1 | no |
| I2 | `vector` | not attempted: "Search the indexed codebase using natural language queries within a specified absolute path." (search_code, its only query tool, tools/list) | — | — | — | — | — | — |
| I2 | `crg` | wrong 0.200/0.003 (truncated) | wrong 0.000/0.003; hop 1 0.000, hop 2 — | 327 | 617433 (154359) | 1063.1 / 1073.0 | 1 | no |
| I2 | `ripwire` | partial 0.800/0.267 (counts are a floor, graph ambiguity, unresolved graph edges) | partial 1.000/0.267; hop 1 1.000, hop 2 — | 15 | 4403 (1101) | 549.3 / 550.6 | 1 | no |
| E1 | `devscout` | partial | — | 36 | 8432 (2108) | 1048.0 / 1005.4 | 1 | yes |
| E1 | `rg` | correct | — | 80 | 7368 (1842) | 108.7 / 109.2 | 1 | no |
| E1 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| E1 | `serena` | correct | — | 80 | 28226 (7057) | 1441.9 / 1316.3 | 1 | no |
| E1 | `codeindex` | correct | — | 80 | 52923 (13231) | 167.5 / 176.8 | 1 | yes |
| E1 | `repomap` | wrong | — | 489 | 93940 (23485) | 4396.1 / 4052.2 | 1 | no |
| E1 | `vector` | correct | — | 35 | 68472 (17118) | 677.7 / 414.5 | 1 | yes |
| E1 | `crg` | partial | — | 20 | 24958 (6240) | 47.1 / 44.7 | 1 | yes |
| E1 | `ripwire` | wrong (We did not observe a matching answer in this run.) | — | 0 | 1334 (334) | 828.7 / 813.8 | 1 | no |
| E2 | `devscout` | correct | — | 22 | 6456 (1614) | 1035.3 / 936.7 | 1 | yes |
| E2 | `rg` | correct | — | 16 | 1431 (358) | 101.4 / 107.3 | 1 | no |
| E2 | `astgrep` | not attempted: "Search and Rewrite code at large scale using AST pattern." (ast-grep --help) | — | — | — | — | — | — |
| E2 | `serena` | correct | — | 16 | 11049 (2763) | 1536.5 / 1237.2 | 1 | no |
| E2 | `codeindex` | correct | — | 16 | 19048 (4762) | 135.8 / 141.9 | 1 | yes |
| E2 | `repomap` | wrong | — | 477 | 94046 (23512) | 4422.4 / 4036.3 | 1 | no |
| E2 | `vector` | correct | — | 31 | 39732 (9933) | 427.4 / 443.8 | 1 | yes |
| E2 | `crg` | wrong | — | 4 | 9829 (2458) | 34.6 / 34.2 | 1 | yes |
| E2 | `ripwire` | correct | — | 3 | 7904 (1976) | 825.5 / 823.9 | 1 | yes |
<!-- /generated -->

## Totals

<!-- generated:grid-totals -->
| Arm | Text: correct / partial / wrong | Oracle (references, impact): correct / partial / wrong | Not attempted | Not run |
| --- | --- | --- | --- | --- |
| `devscout` | 4 / 4 / 0 | 2 / 2 / 0 | 0 | 0 |
| `rg` | 6 / 2 / 0 | 1 / 3 / 0 | 0 | 0 |
| `astgrep` | 2 / 0 / 0 | 1 / 1 / 0 | 6 | 0 |
| `serena` | 5 / 3 / 0 | 0 / 4 / 0 | 0 | 0 |
| `codeindex` | 6 / 0 / 0 | 1 / 1 / 0 | 2 | 0 |
| `repomap` | 0 / 0 / 8 | 0 / 0 / 4 | 0 | 0 |
| `vector` | 3 / 2 / 1 | 0 / 2 / 0 | 2 | 0 |
| `crg` | 0 / 1 / 7 | 0 / 0 / 4 | 0 | 0 |
| `ripwire` | 3 / 1 / 4 | 0 / 1 / 3 | 0 | 0 |
<!-- /generated -->

## Bands

<!-- generated:grid-bands -->
| Band | Arm | Mean warm ms | Mean payload bytes | Mean tool calls | Reach |
| --- | --- | --- | --- | --- | --- |
| locate | `devscout` | 845.2 | 2103 | 1.0 | 100% |
| locate | `rg` | 137.8 | 1982 | 1.0 | 100% |
| locate | `astgrep` | not attempted | — | — | — |
| locate | `serena` | 1215.5 | 1881 | 1.0 | 0% |
| locate | `codeindex` | 129.2 | 2640 | 1.0 | 100% |
| locate | `repomap` | 4362.6 | 106034 | 1.0 | 0% |
| locate | `vector` | 463.5 | 31080 | 1.0 | 100% |
| locate | `crg` | 73.6 | 662 | 1.0 | 0% |
| locate | `ripwire` | 559.8 | 4880 | 1.0 | 100% |
| references | `devscout` | 816.0 | 7792 | 1.0 | 100% |
| references | `rg` | 124.0 | 5843 | 1.0 | 100% |
| references | `astgrep` | 610.0 | 9820 | 1.0 | 100% |
| references | `serena` | 4540.7 | 5810 | 2.0 | 0% |
| references | `codeindex` | 141.9 | 7670 | 1.0 | 100% |
| references | `repomap` | 3763.2 | 123352 | 1.0 | 0% |
| references | `vector` | 405.7 | 33414 | 1.0 | 100% |
| references | `crg` | 96.0 | 36145 | 2.0 | 0% |
| references | `ripwire` | 545.0 | 1072 | 1.0 | 100% |
| impact | `devscout` | 1072.0 | 15900 | 1.0 | 0% |
| impact | `rg` | 278.0 | 12928 | 4.0 | 0% |
| impact | `astgrep` | not attempted | — | — | — |
| impact | `serena` | 9011.8 | 20936 | 14.0 | 0% |
| impact | `codeindex` | not attempted | — | — | — |
| impact | `repomap` | 3266.9 | 14528 | 1.0 | 0% |
| impact | `vector` | not attempted | — | — | — |
| impact | `crg` | 1025.7 | 608655 | 1.0 | 0% |
| impact | `ripwire` | 551.2 | 2706 | 1.0 | 0% |
| e2e-retrieval | `devscout` | 971.0 | 7444 | 1.0 | 100% |
| e2e-retrieval | `rg` | 108.2 | 4400 | 1.0 | 0% |
| e2e-retrieval | `astgrep` | not attempted | — | — | — |
| e2e-retrieval | `serena` | 1276.8 | 19638 | 1.0 | 0% |
| e2e-retrieval | `codeindex` | 159.4 | 35986 | 1.0 | 100% |
| e2e-retrieval | `repomap` | 4044.2 | 93993 | 1.0 | 0% |
| e2e-retrieval | `vector` | 429.1 | 54102 | 1.0 | 100% |
| e2e-retrieval | `crg` | 39.5 | 17394 | 1.0 | 100% |
| e2e-retrieval | `ripwire` | 818.8 | 4619 | 1.0 | 50% |
<!-- /generated -->

## Predictions and actuals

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
| L1.crg | wrong | wrong | **HOLD** |
| L1.ripwire | correct | correct | **HOLD** |
| L2.devscout | correct | correct | **HOLD** |
| L2.rg | correct | correct | **HOLD** |
| L2.astgrep | not_attempted | not_attempted | **HOLD** |
| L2.serena | correct | correct | **HOLD** |
| L2.codeindex | correct | correct | **HOLD** |
| L2.repomap | correct | wrong | **MISS** |
| L2.vector | correct | wrong | **MISS** |
| L2.crg | wrong | wrong | **HOLD** |
| L2.ripwire | correct | correct | **HOLD** |
| R1.devscout | correct / correct | correct / correct | **HOLD** |
| R1.rg | correct / correct | correct / correct | **HOLD** |
| R1.astgrep | correct / correct | correct / correct | **HOLD** |
| R1.serena | correct / correct | partial / partial | **MISS** |
| R1.codeindex | correct / correct | correct / correct | **HOLD** |
| R1.repomap | partial / partial | wrong / wrong | **MISS** |
| R1.vector | partial / partial | partial / partial | **HOLD** |
| R1.crg | wrong / partial | wrong / wrong | **MISS** |
| R1.ripwire | partial / partial | wrong / wrong | **MISS** |
| R2.devscout | partial / correct | partial / correct | **HOLD** |
| R2.rg | correct / partial | correct / partial | **HOLD** |
| R2.astgrep | correct / partial | correct / partial | **HOLD** |
| R2.serena | correct / partial | correct / partial | **HOLD** |
| R2.codeindex | correct / partial | correct / partial | **HOLD** |
| R2.repomap | partial / partial | wrong / wrong | **MISS** |
| R2.vector | partial / partial | partial / partial | **HOLD** |
| R2.crg | partial / partial | wrong / wrong | **MISS** |
| R2.ripwire | partial / partial | wrong / wrong | **MISS** |
| I1.devscout | partial / partial | partial / partial | **HOLD** |
| I1.rg | partial / partial | partial / partial | **HOLD** |
| I1.astgrep | not_attempted / not_attempted | not_attempted / not_attempted | **HOLD** |
| I1.serena | partial / partial | partial / partial | **HOLD** |
| I1.codeindex | not_attempted / not_attempted | not_attempted / not_attempted | **HOLD** |
| I1.repomap | partial / partial | wrong / wrong | **MISS** |
| I1.vector | not_attempted / not_attempted | not_attempted / not_attempted | **HOLD** |
| I1.crg | partial / partial | wrong / wrong | **MISS** |
| I1.ripwire | partial / partial | wrong / wrong | **MISS** |
| I2.devscout | partial / partial | partial / partial | **HOLD** |
| I2.rg | partial / partial | partial / partial | **HOLD** |
| I2.astgrep | not_attempted / not_attempted | not_attempted / not_attempted | **HOLD** |
| I2.serena | partial / partial | partial / partial | **HOLD** |
| I2.codeindex | not_attempted / not_attempted | not_attempted / not_attempted | **HOLD** |
| I2.repomap | partial / partial | wrong / wrong | **MISS** |
| I2.vector | not_attempted / not_attempted | not_attempted / not_attempted | **HOLD** |
| I2.crg | partial / partial | wrong / wrong | **MISS** |
| I2.ripwire | partial / partial | partial / partial | **HOLD** |
| E1.devscout | partial | partial | **HOLD** |
| E1.rg | correct | correct | **HOLD** |
| E1.astgrep | not_attempted | not_attempted | **HOLD** |
| E1.serena | correct | correct | **HOLD** |
| E1.codeindex | correct | correct | **HOLD** |
| E1.repomap | wrong | wrong | **HOLD** |
| E1.vector | correct | correct | **HOLD** |
| E1.crg | correct | partial | **MISS** |
| E1.ripwire | correct | wrong | **MISS** |
| E2.devscout | correct | correct | **HOLD** |
| E2.rg | correct | correct | **HOLD** |
| E2.astgrep | not_attempted | not_attempted | **HOLD** |
| E2.serena | correct | correct | **HOLD** |
| E2.codeindex | correct | correct | **HOLD** |
| E2.repomap | wrong | wrong | **HOLD** |
| E2.vector | correct | correct | **HOLD** |
| E2.crg | partial | wrong | **MISS** |
| E2.ripwire | partial | correct | **MISS** |

53 HOLD, 19 MISS.
<!-- /generated -->

## Where peers win

<!-- generated:where-peers-win -->
- **locate** — correctness by text grade codeindex, devscout, rg, ripwire, serena (tie); payload bytes crg; warm wall time crg; tool calls tie, every graded arm (codeindex, crg, devscout, repomap, rg, ripwire, serena, vector); reach codeindex, devscout, rg, ripwire, vector (tie); not attempted: astgrep.
- **references** — correctness by text grade astgrep, codeindex, rg (tie); correctness by oracle grade devscout; precision serena; payload bytes ripwire; warm wall time crg; tool calls astgrep, codeindex, devscout, repomap, rg, ripwire, vector (tie); reach astgrep, codeindex, devscout, rg, ripwire, vector (tie).
- **impact** — correctness by text grade devscout, rg, serena (tie); correctness by oracle grade devscout, rg, serena (tie); precision serena; payload bytes ripwire; warm wall time rg; tool calls crg, devscout, repomap, ripwire (tie); reach tie, every graded arm (crg, devscout, repomap, rg, ripwire, serena); not attempted: astgrep, codeindex, vector.
- **e2e-retrieval** — correctness by text grade codeindex, rg, serena, vector (tie); payload bytes rg; warm wall time crg; tool calls tie, every graded arm (codeindex, crg, devscout, repomap, rg, ripwire, serena, vector); reach codeindex, crg, devscout, vector (tie); not attempted: astgrep.
<!-- /generated -->

## Final 0.11.0 remeasurement

The devscout arm alone was recaptured on 2026-12-23 at `e1e311f9b2ec082b199debad0ad2e9aea86b8774`. All other arms retain their original run identities above. The same registered calls and truth were used, including plain R1. Cross-session warm measurements are displayed for provenance and are excluded from same-session winner and break-even claims.

The five cold setup maps had a median of 4.040 s and produced 134,427,258 index bytes.

| Task | Text grade | Oracle grade | Files | Bytes | Cold ms | Warm ms | Calls | Reach |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| E1 | partial | — | 36 | 8432 | 300.5 | 302.2 | 1 | yes |
| E2 | correct | — | 22 | 6456 | 299.0 | 304.2 | 1 | yes |
| I1 | partial | partial | 51 | 15774 | 296.7 | 293.0 | 1 | no |
| I2 | partial | partial | 51 | 16026 | 301.8 | 291.4 | 1 | no |
| L1 | correct | — | 10 | 2744 | 320.6 | 333.0 | 1 | yes |
| L2 | correct | — | 7 | 1462 | 314.1 | 324.2 | 1 | yes |
| R1 | correct | correct | 19 | 10272 | 308.9 | 311.7 | 1 | yes |
| R1n | partial | partial | 14 | 5718 | 290.4 | 291.0 | 1 | yes |
| R2 | partial | correct | 12 | 5311 | 312.9 | 299.5 | 1 | yes |

### Final-arm grades and retained peer totals

| Tool | Capture | Text correct/partial/wrong | Oracle correct/partial/wrong | Oracle not attempted | Oracle not run |
| --- | --- | --- | --- | --- | --- |
| `devscout` | December 23 | 4/4/0 | 2/2/0 | 0 | 0 |
| `rg` | December 20 | 6/2/0 | 1/3/0 | 0 | 0 |
| `astgrep` | December 20 | 2/0/0 | 1/1/0 | 2 | 0 |
| `serena` | December 20 | 5/3/0 | 0/4/0 | 0 | 0 |
| `codeindex` | December 20 | 6/0/0 | 1/1/0 | 2 | 0 |
| `repomap` | December 20 | 0/0/8 | 0/0/4 | 0 | 0 |
| `vector` | December 20 | 3/2/1 | 0/2/0 | 2 | 0 |
| `crg` | December 20 | 0/1/7 | 0/0/4 | 0 | 0 |
| `ripwire` | December 20 | 3/1/4 | 0/1/3 | 0 | 0 |

The final `IJobService` reference call (R2) had compiler-oracle precision of 0.917 and recall of 1.000.

### Final-arm band comparison

| Band | correctness by text grade | correctness by oracle grade | precision | payload bytes | tool calls | reach |
| --- | --- | --- | --- | --- | --- | --- |
| locate | codeindex, devscout, rg, ripwire, serena (tie) | — | — | crg | tie, every graded arm (codeindex, crg, devscout, repomap, rg, ripwire, serena, vector) | codeindex, devscout, rg, ripwire, vector (tie) |
| references | astgrep, codeindex, rg (tie) | devscout | serena | ripwire | astgrep, codeindex, devscout, repomap, rg, ripwire, vector (tie) | astgrep, codeindex, devscout, rg, ripwire, vector (tie) |
| impact | devscout, rg, serena (tie) | devscout, rg, serena (tie) | serena | ripwire | crg, devscout, repomap, ripwire (tie) | tie, every graded arm (crg, devscout, repomap, rg, ripwire, serena) |
| e2e-retrieval | codeindex, rg, serena, vector (tie) | — | — | rg | tie, every graded arm (codeindex, crg, devscout, repomap, rg, ripwire, serena, vector) | codeindex, crg, devscout, vector (tie) |

## Corrections

- 2026-12-20 — metadata: Published the measured comparison with the benchmark contact.
