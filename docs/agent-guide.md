# Agent guide

This page routes a coding agent from a question to one `devscout` command. It says how to read
the answer. It names the cases for text search.

## Set up

Run `devscout init` once in a repository. It registers the repository, installs the optional agent
hooks and builds the first index. The hooks are optional, and the [agent hooks guide](guides/agent-hooks.md)
describes what they do and how to remove them.

Run `devscout map` after a change. If a query reports a stale index, run `devscout map .`. A map
is incremental, so only changed files are parsed again.

## Questions to commands

| Question | Command | Flags |
| --- | --- | --- |
| Where is a symbol declared, and what is its source? | `devscout read <symbol>` | `--json` |
| What references a symbol, and what does the symbol reference? | `devscout refs <symbol>` | `--out`, `--json` |
| What implements an interface, or overrides a member? | `devscout refs <symbol>` | `--json` |
| Which test files reach a symbol? | `devscout tests <symbol>` | `--json` |
| Which files can a change to a file or a symbol reach? | `devscout impact <file\|symbol>` | `--hops N`, `--json` |
| Which files or symbols match a name or a purpose? | `devscout find <query>` | `--resources` |
| How do I answer a name with several candidates? | `devscout refs <symbol> --pick N` and `devscout refs <symbol> --pick all` | `--pick N`, `--pick all`, `--json` |
| Does the index describe the working tree, and how do I refresh it? | `devscout refs <symbol>` then `devscout map .` | `--json` |
| How do I drop guessed members, DI-recorded edges and possible bus routes while keeping ext? | `devscout refs <symbol>` | `--no-guess`, `--no-dispatch`, `--no-bus` |
| How do I find a distinctive string, a comment, a configuration key, or text in a file that devscout does not index? | Use text search | None |
| What do I do with a seed that the graph does not hold? (`fallback-advised`) | Use text search | None |
| How do I get the whole fact set for another tool? | `devscout export` | `--out FILE` |
| How do I reach files in other repositories? | `devscout import-edges <file> --repo <id>` | `--repo` |
| How do I start in a new repository? | `devscout init` | `--no-hooks`, `--no-map` |

A seed is the symbol or file a query starts from. A bare name, `Type.Member` and
`Namespace.Type.Member` are all seeds. The [seeds section](concepts.md#seeds) states the spellings
each verb accepts.

## Read the answer

A text or `--compact` answer opens with the count line: `N inbound (showing M)` on `refs` and
`read`, and `N files (showing M)` on `impact` and `tests`. The count before the cap is the full
number, so a truncated table is never the whole answer. The [JSON output reference](reference/json-output.md#the-text-count-line)
states the same numbers as table fields under `--json`.

Every hit row carries a `why`: the rule or tier that produced it. The [why section](reference/json-output.md#why)
lists the words.

The answer names one of four outcomes:

- `hit` (exit 0): the seed resolved. The answer can still be empty: `refs` and `read` about a C# type,
  a C# enum member or a Rust item, `read` about a TypeScript declaration, and every `tests` answer.
  Read the count line.
- `zero-hit` (exit 3): the seed resolved but the answer is empty. This is an answer, not a failure.
  An empty `impact` always gives it, also for a C# type or a Rust item.
- `ambiguous` (exit 1): one name has several candidates and nothing was guessed between them.
- `fallback-advised` (exit 3): nothing in the graph carries the seed. Go to text search.

Zero rows never prove that a symbol is unused. An empty answer about a C#, Rust, TypeScript or
JavaScript symbol says so, and its `index coverage:` line, or `unindexedCallShapes` under `--json`,
lists the uses that the index does not record. Search the text for those.

The [outcome section](reference/json-output.md#outcome) defines each word, and the
[exit code reference](reference/exit-codes.md) lists every status a verb returns.

A text answer ends with a `next:` line that names the cheapest verb to run next. Under `--json`
the same suggestions arrive as a `next` array of argv arrays, without the binary name. Run the
`next:` line. The chain follows the `next:` rules. `refs` and `read` lead to `tests` and then
`impact`. `tests` leads to `impact`. `impact` leads to `refs`. `find` leads to `read`. The
[next section](reference/json-output.md#next) states the rules in full.

Each `--json` answer carries a freshness object. A fresh index needs nothing. A stale index prints
a warning and counts the changed files. A row marked `(file changed since map)`, or `"stale": true`
under `--json`, names a recorded line that can be wrong now. Run `devscout map .` to refresh it. The
[freshness section](reference/json-output.md#freshness) lists the three states and their reasons.

## Heuristic rows and possible routes

A `uses-member` row found by a heuristic carries a tier. The `ext` tier comes from C#'s own
extension-method lookup, and the `guess` tier comes from a bounded name match. A precise row
carries no tier. `--no-guess` drops the `guess` tier and keeps `ext`, and no flag drops `ext`.

A `bus-hop` row is a possible route from a publish or dispatch call to a matching handler. Runtime
routing is unverified. `--no-bus` drops those rows.

Dependency-injection registrations record `implements` and `overrides` edges. `--no-dispatch` drops
those edges. The TypeScript `dispatch` edge kind is a different thing, and `--no-dispatch` does not
remove it.

An ambiguous answer lists each candidate: one of the definitions a name can mean. `--pick N`
answers one, by its one-based position, and `--pick all` answers each in its own section.

## When to use text search

Use text search in exactly three cases:

- the answer's outcome is `fallback-advised`
- the text is a distinctive string, a comment, a configuration key, or text in a file that the
  index does not hold
- the capability is one that the [language support matrix](reference/support-matrix.md) marks as
  not supported

A resolved `zero-hit` remains an answer before and after a retry. For a bare-name query,
you may retry once with a qualified spelling: `Type.Member` or `Namespace.Type.Member`.
Route the retry by its outcome and the three cases above; a resolved `zero-hit` still does not
call for text search.

Text search wins on a distinctive string because the index records declarations and references,
not the whole file. It also wins on a file that devscout does not index. The
[benchmarks](benchmarks/README.md) describe where each tool wins.

## Other languages and surfaces

The guide makes no claim about the capability of each language. The
[language support matrix](reference/support-matrix.md) states each cell and names the test behind
it. The [CLI reference](reference/cli.md) lists every verb, every flag, and the global options.
