# Peers

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](contact.md).

These open-source tools support different code-navigation tasks. The roster describes their
documented interfaces. The dated reports give the results on the named corpus, versions and calls.

**Selection rule, fixed before any tool was tried.** An OSI licence; installs and answers
locally with no hosted account and no API key; a commit inside the last twelve months; and a
CLI or MCP tool an agent would call directly. Every peer is pinned by repository URL plus
version — never by a marketplace name, because at least one of these names refers to several
unrelated projects and the official MCP registry entry is not always the project people mean.

| Peer | Project | Licence | Shape |
| --- | --- | --- | --- |
| `rg` | BurntSushi/ripgrep | MIT / Unlicense | literal and regex text search, used as the control arm |
| `serena` | oraios/serena | MIT | LSP-backed symbol server; `find_symbol`, `find_referencing_symbols`, plus refactoring commands |
| `codeindex` | johnhuang316/code-index-mcp | MIT | search index over a local grep backend with per-language extraction strategies |
| `repomap` | Aider-AI/aider (`aider.repomap.RepoMap`) | Apache-2.0 | token-budgeted, PageRank-ranked whole-repo summary from tree-sitter tags |
| `astgrep` | ast-grep/ast-grep | MIT | syntactic AST pattern matcher |
| `vector` | zilliztech/claude-context | MIT | semantic retrieval; fully local via a local embedding server and a self-hosted vector store |
| `crg` | tirth8205/code-review-graph (PyPI `code-review-graph==2.3.7`) | MIT | Tree-sitter graph in SQLite: callers, importers, tests-for and inheritance queries, blast radius of changed files; CLI and MCP |
| `ripwire` | redhat-et/ripwire | Apache-2.0 | local code maps, task-oriented retrieval, use sites and call-graph queries |
| `devscout` | this tool | MIT OR Apache-2.0 | name-resolved graph: definitions, inbound edges by kind, transitive file reachability |

`crg` joined for the [TypeScript reference parity](methodology.md#typescript-reference-parity)
run. Selection-rule checks: MIT; installs from PyPI and answers locally with no account or key
(its embedding providers are an optional extra, not installed); release 2.3.7 is dated
2026-07-18; a CLI and an MCP server. The bench uses four of its verbs — `build`, `status`,
`query` and `impact` — installed by [`bench/peers/code-review-graph/install.sh`](../../bench/peers/code-review-graph/install.sh)
from a hash-pinned requirements file. The [0.11.0 MassTransit run](results/2026-12-20-masstransit-peer-grid-0.11.0.md)
also uses its MCP search, callers and inheritors, and impact calls. Ripwire v0.6.8 provides a local CLI with
literal and regex search, use sites, task retrieval and a two-hop reverse call-graph query.
Both grid arms use the defaults of their registered interfaces. The
[dated Nx report](results/2026-12-20-typescript-reference-parity-0.11.0.md) records the CRG CLI
arm, alongside the 0.11.0 release and historical DevScout 0.9.0 control.

## Capability matrix

Attempted / not attempted, on each tool's own account of itself. No numbers — those belong in a
dated results document, against a pinned corpus.

| | locate | references | impact | e2e-retrieval | refactor verbs | needs a build |
| --- | --- | --- | --- | --- | --- | --- |
| `rg` | yes | text hits | no | yes | no | no |
| `serena` | yes | resolved | by chaining | yes | yes | workspace load |
| `codeindex` | yes | text hits | not attempted | yes | no | no |
| `repomap` | ranked summary | ranked summary | ranked summary | ranked summary | no | no |
| `astgrep` | not attempted | syntactic | not attempted | not attempted | rewrite only | no |
| `vector` | yes | semantic | not attempted | yes | no | model + store |
| `crg` | yes | callers and inheritors in the grid | yes | yes | rename preview | graph build |
| `ripwire` | yes | use sites | bounded reverse calls | yes | outside this comparison | map cache |
| `devscout` | yes | resolved | yes | yes | no | no |

A `not_attempted` cell quotes the documented scope of the registered call and stays outside
the grade denominator. The comparison uses AST matching from `astgrep`, textual and tag hits
from `codeindex`, semantic retrieval from `vector`, and ranked file summaries from `repomap`.

**Considered and excluded.** `universal-ctags` is a flat tags index with no reference graph, so
three of four bands would be `not_attempted`. `scip-dotnet` needs a restorable MSBuild project
and its documented query path uses a hosted instance outside this local comparison. `mcp-language-server` is a generic LSP bridge whose worked configs
cover other languages; `serena` covers the same shape with C# documented.

## Where peers win

Each dated report generates the leading arms and ties from its measured cells. The registered
calls play to different strengths:

- `rg` uses one literal or regex query for a distinctive string.
- `astgrep` matches syntax directly without loading a workspace.
- `codeindex` returns matching paths and snippets for search cues.
- `serena` exposes symbol queries and editing or refactoring commands.
- `vector` accepts a natural-language search cue.
- `repomap` provides a ranked map to orient a reader before a query.
- `crg` exposes caller and inheritor relationships and a changed-file impact radius.
- `ripwire` offers a task lens, use sites and bounded call-graph queries.

## Gaps we solve

Narrow, and stated no wider than the shape of the tool supports:

- **Transitive reachability.** The devscout grid asks for file reachability from one seed. The
  registered peers use direct graph calls or chained searches where their interfaces express
  the task.
- **A reference answer is a resolved edge, not a text hit** — `inherits`, `uses-type`,
  `uses-member` — so an agent can filter by why a file appears, and a reference reached only
  through an inferred receiver type is still an answer.
- **Nothing to build, nothing to host.** No MSBuild restore, no language-server workspace load,
  no container, no embedding model.

## Known gap in our own output shape

`impact` rows aggregate to file granularity and carry no line number, even though the
underlying graph edges do. Under a strict follow-up-reach rule — path, 1-based line, and a
reason on every row — this tool's `impact` answers do not reach, and peers whose rows do carry
a line can lead that metric. The report keeps the reach result visible alongside correctness and cost.
