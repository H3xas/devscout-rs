# CLI reference

> **Generated.** Every byte of this page is written by `tests/docs_sync.rs` from
> the definitions the binary itself uses, and the page is never edited by hand: a change that
> belongs here belongs in the source. Regenerate it with `BLESS=1 cargo test --test docs_sync`,
> and resolve a merge conflict in it by regenerating rather than by merging edits.

`devscout --help` prints the same command list. Every verb runs against the repository that contains the current directory, or the one `-C <dir>` names.

User arguments must be valid UTF-8. A native non-UTF-8 user argument exits 2 before dispatch with `devscout: arguments must be valid UTF-8; use symbol queries for non-UTF-8 source paths`. Unix source filenames may use native bytes; select them by UTF-8 symbol queries and candidate picks. Encoded output keys and byte-path objects are not CLI or batch input syntax. Repository roots, configured scopes and required configuration paths remain UTF-8. `find` remains text-only.

## Commands

| Command | What you get |
| --- | --- |
| `devscout init [scope ...]` | Register the repo, create the artifact directory, install the agent hooks, run a first map |
| `devscout map [scope ...]` | Build or refresh the index; incremental — unchanged files are reused. `--no-semantic` skips an admitted compiler-facts artifact even when one is present (see [Compiler facts](../guides/compiler-facts.md)) |
| `devscout find <query>` | Search the manifest by symbol name or by file purpose |
| `devscout at <file>:<line>` | Experimental: the declarations whose span holds one line, innermost first. It answers only when `SCOUT_EXPERIMENTAL` names `at` |
| `devscout batch < lines.jsonl` | Experimental: answers `find`, `refs`, `read`, `impact` and `tests` lines from stdin, one JSON record per line. It answers only when `SCOUT_EXPERIMENTAL` names `batch` |
| `devscout refs <symbol>` | Inbound references to a symbol, grouped by edge kind (`inherits`, `uses-type`, `uses-member`, `implements`, `overrides`), plus `bus-hop` rows for a handler or for a type whose file publishes a message: possible routes from a recognized publish or dispatch call to a matching handler, runtime routing unverified |
| `devscout read <symbol>` | The symbol's declaration span and verbatim source plus the same inbound answer as `refs` |
| `devscout impact <file\|symbol>` | Blast radius: the files reachable from a seed within N hops |
| `devscout import-edges <file>` | Load a versioned cross-repo edge export; `--repo` is required, because the repository id is never inferred. `impact` then reports files reached only through it. See [Cross-repo impact](../guides/cross-repo-impact.md) |
| `devscout compiler-facts <run\|import\|status>` | Optional: acquire or import a versioned compiler-derived fact artifact (see [Compiler facts](../guides/compiler-facts.md)); `map` and every query never need it and never start it |
| `devscout export` | Write the current repository's whole fact set as one versioned NDJSON stream — the contract downstream tools read instead of querying symbol by symbol. See [Fact export](fact-export.md) |
| `devscout tests <symbol>` | The test files that reach a symbol |
| `devscout stats` | Index and cache summary for the current repo |
| `devscout clear` | Drop freshness rows by age or by session, or the whole cache store with `--all` |

An unrecognized command prints this line and exits 1:

```text
usage: devscout <noop|parse|spans|extract-dump|hook|refs|read|impact|tests|find|at|batch|import-edges|compiler-facts|export|map|stats|clear|init> [args]
```

## Plumbing verbs

Plumbing verbs exist for debugging, for benchmarking and for the agent-hook integration:

| Command | What it does |
| --- | --- |
| `devscout parse <file.cs>` | Dump the parse tree |
| `devscout spans <file.cs>` | Dump declaration spans |
| `devscout extract-dump <file.cs>` | Dump extraction records |
| `devscout audit` | Score `uses-member` edges against a compiler oracle; see [methodology](../benchmarks/methodology.md#resolver-precision) |
| `devscout hook <read\|bash>` | The agent hook filters, stdin to stdout; see [Agent hooks](../guides/agent-hooks.md) |
| `devscout noop` | Exit 0, without doing anything |

The `parse` and `spans` diagnostics show the raw tree, both arms of every preprocessor group included.

## Global options

| Option | Effect |
| --- | --- |
| `-C <dir>` | Run as if `devscout` started in `<dir>` |
| `-h`, `--help` | Show the command list |
| `-V`, `--version` | Show the version |

## Help text

The whole help text, byte for byte, as `devscout help`, `devscout --help` and `devscout -h` print it:

```text
devscout -- fast code index for C# and TypeScript codebases.

usage: devscout <command> [args]

index
  init [scope ...]           register this repo, install hooks, first map
                             [--label L] [--no-hooks] [--no-map]
  map [scope ...] [--refresh] [--no-semantic]  build the index for the given scopes
  clear --all                drop the whole freshness cache
  clear --older-than <days>  drop freshness rows older than N days
  clear --session <id>       drop one session's freshness rows

query
  find <query> [--resources] search the manifest by name or purpose
  at <file>:<line>           enclosing declarations [--json] (Experimental)
  batch < lines.jsonl        find/refs/read/impact/tests lines, one JSON record each (Experimental)
  refs <symbol>              references to a symbol   [--out --all --no-guess --no-dispatch --no-bus --pick N|all --json|--compact]
  read <symbol>              decl span + inbound refs [--no-guess --no-dispatch --no-bus --pick N|all --json|--compact]
  impact <file|symbol>       blast radius             [--hops N --no-guess --no-dispatch --no-bus --no-imports --pick N|all --json|--compact]
  tests <symbol>             tests reaching a symbol  [--no-guess --no-dispatch --no-bus --pick N|all --json|--compact]
  import-edges <file> --repo <id>  load a cross-repo edge export for `impact` to read
  compiler-facts run|import|status  optional engine-derived facts [--target --configuration --platform]
  export [--out FILE]        write this repository's whole fact set as NDJSON
  stats                      index + cache summary for this repo

plumbing
  parse <file.cs>            dump the parse tree
  spans <file.cs>            dump declaration spans
  extract-dump <file.cs>     dump extraction records
  audit --semantic <refs.jsonl>  score uses-member edges against a semantic oracle [--units F] [--defs F] [--json] [--assert F] [--fp-sites F]
  hook <read|bash>           agent hook filters, stdin -> stdout
  noop                       exit 0 (harness probe)

  -C <dir>                   run as if devscout started in <dir>
  -h, --help                 show this help
  -V, --version              show the version

docs: https://github.com/H3xas/devscout-rs/tree/v0.11.1/docs
```

## Flags by verb

### init

```text
usage: devscout init [scope ...] [--label L] [--no-hooks] [--no-map]
```

| Flag | Effect |
| --- | --- |
| `scope ...` | Directories to index, relative to the repository root; none means the whole root |
| `--label L` | A label stored with the root in the registry |
| `--no-hooks` | Skip the agent-hook install; see [Agent hooks](../guides/agent-hooks.md) |
| `--no-map` | Register the root without running the first map |

`init` registers the root and installs the hooks before it maps. When only the map fails, it says so and exits 1; use `--no-map` in a script that only registers. Without a home folder and without `SCOUT_REGISTRY` it stops before its first write.

### map

```text
usage: devscout map [scope ...] [--refresh] [--no-semantic]
```

| Flag | Effect |
| --- | --- |
| `scope ...` | Directories to index |
| `--refresh` | Accepted and ignored; every `map` is incremental |
| `--no-semantic` | Skip an admitted compiler-facts artifact and rebuild the syntax-only graph |

In a Git root, `map` also skips the untracked files and directories Git reports as ignored -- `.gitignore` at any depth, `.git/info/exclude`, `core.excludesFile`, with negations and tracked-file exceptions exactly as Git answers them -- so a local build into `build/`, `lib/` or `out/` cannot duplicate a source definition. A tracked file is always indexed, and a root with no `.git` entry is walked by the fixed directory-name list alone, with no `git` needed. In a Git root the ignore query is required: when `git` cannot be run, or its answer cannot be read, `map` exits 1 with `error: ignore query failed (…)` and leaves the previous index in place.

The first line is the summary. When the walk passed files that can call C# code and that `map` does not read, a second line counts them by type: `not read: 12 .cshtml, 3 .vb`.

A `map` with a narrower scope keeps only the files of that scope in the graph. When it takes source files out of the index, it says how many: `left the index: 40 source files outside src`. Until the next `map` with a wider scope, every answer names the mapped folders.

A C# file whose syntax tree is more than 4,000 levels deep is skipped, and the other files are indexed as usual: `skipped: 1 file nested too deeply (src/Generated.cs)`.

### clear

```text
usage: devscout clear --all
```

```text
usage: devscout clear --older-than <days>
```

```text
usage: devscout clear --session <id-or-prefix>
```

`clear` takes exactly one form. `--all` removes the whole `cache.db` file and prints `cache cleared`. `--older-than <days>` drops freshness rows older than N days. `--session <id-or-prefix>` drops one session's rows, and an ambiguous prefix is a usage error. Bare `clear`, a positional argument and two forms are usage errors (exit 2), and no file is touched.

### stats

```text
usage: devscout stats
```

`stats` prints the index and cache summary for the current repo. It takes no argument.

### find

```text
usage: devscout find <query> [--resources]
```

| Flag | Effect |
| --- | --- |
| `--resources` | Include resource keys in the match list; by default they are reduced to a one-line trailer |

A hit whose source file is not valid UTF-8 keeps its row. The row shows the undecodable byte as U+FFFD.

### at

```text
usage: devscout at <file>:<line> [--json]
```

`at` is Experimental, so it answers only when `SCOUT_EXPERIMENTAL` names it. It prints one row per declaration that holds the line, as `<file>:<startLine>-<endLine> <kind> <name>`, innermost first, and it exits 3 when no declaration holds the line. `--json` gives the same answer as one object; see [JSON output](json-output.md#at).

### batch

```text
usage: devscout batch < lines.jsonl
       each line is a JSON array of arguments for find, refs, read, impact or tests
```

`batch` is Experimental, so it answers only when `SCOUT_EXPERIMENTAL` names it. Each stdin line is one JSON array: the arguments of one `find`, `refs`, `read`, `impact` or `tests` call, with optional `-C <dir>` pairs before the verb. Each line gets one JSON record on stdout, in input order, written before the next line is read. The record holds the exit status, stdout and stderr of the single call with the same arguments, from the directory the batch started in. A batch reads the graph of each root once and builds each index once. It checks the whole index once for each root. Each later line compares the files that its answer shows, and checks the whole index again when one of them differs from the last check. A change in any other file shows in the next batch, or after the next such check. A line that is not an array of strings, or that names another verb, gets a usage record and runs nothing. The batch exits 0 after its last line; see [JSON output](json-output.md#batch).

### refs, read, impact and tests

```text
usage: devscout refs <symbol> [--out] [--all] [--no-guess] [--no-dispatch] [--no-bus] [--pick N] [--json|--compact]
       --pick <n> answers candidate <n> of an ambiguous seed, and --pick all answers every candidate in its own section
```

```text
usage: devscout read <symbol> [--no-guess] [--no-dispatch] [--no-bus] [--pick N] [--json|--compact]
       --pick <n> answers candidate <n> of an ambiguous seed, and --pick all answers every candidate in its own section
```

```text
usage: devscout impact <file|symbol> [--hops N] [--no-iface] [--no-guess] [--no-dispatch] [--no-bus] [--no-imports] [--iface-max-fanin N] [--hub-max-indegree N] [--pick N] [--json|--compact]
       --pick <n> answers candidate <n> of an ambiguous seed, and --pick all answers every candidate in its own section
```

```text
usage: devscout tests <symbol> [--no-guess] [--no-dispatch] [--no-bus] [--pick N] [--json|--compact]
       --pick <n> answers candidate <n> of an ambiguous seed, and --pick all answers every candidate in its own section
```

A `read` answer keeps its declaration span when the source file is not valid UTF-8, and an undecodable byte shows as U+FFFD.

| Flag | Verbs | Effect |
| --- | --- | --- |
| `--json` | all four | A versioned, machine-readable answer; see [JSON output](json-output.md) |
| `--compact` | all four | One line per hit, for piping; heuristic rows are marked `x` (`ext`) and `h` (`guess`), and a row of a file that changed since the map `s` |
| `--pick N`, `all` | all four | Answer the nth (one-based) candidate of an ambiguous seed, or every candidate in its own section with `all`. A member seed's candidates are its declaring types, and a type seed's are the defs its name matches; an out-of-range `N` and a value that is neither a positive integer nor `all` are usage errors (exit code 2) |
| `--no-guess` | all four | Drop the `guess` tier, keeping `ext` |
| `--no-dispatch` | all four | Drop the `implements` and `overrides` edges that dependency-injection registrations record |
| `--no-bus` | all four | Skip `bus-hop` edges and restore the traversal and hub classification these verbs had before them |
| `--out` | `refs` | Also list outbound references |
| `--all` | `refs` | Lift the inbound and outbound row caps of a type answer. A [member answer](#bare-member-names) keeps its cap |
| `--hops N` | `impact` | How many hops from the seed to walk (at least 1) |
| `--no-iface` | `impact` | Do not widen through an interface to its implementations' callers |
| `--iface-max-fanin N` | `impact` | Treat an interface injected into more than N constructors as infrastructure and stop widening through it; `0` disables the brake |
| `--hub-max-indegree N` | `impact` | Stop widening through a file that N or more other files reference; `0` disables the in-degree half of the brake |
| `--no-imports` | `impact` | Ignore an imported cross-repo edge export |

The seed spellings these verbs accept are described in [Concepts](../concepts.md#seeds).

`tests` answers a symbol that no test file references with `no test references found`, and then a `hint (file name only, not a test reference):` block when a test file in the index is named after the symbol. Each hint row names the production symbols that file really references. A file name is not a test reference, so the block is a hint and never evidence, and it leaves every row, count and outcome untouched.

### Bare member names

When several types declare a member, `refs Member` and `read Member` choose by recorded uses:

- If exactly one of the types has a recorded use of the member, the answer is for that type, with exit code 0.
- If two or more of them have one, the answer lists those types as candidates, with exit code 1.
- If none has one, the answer lists all of them, with exit code 1.

An `implements` or `overrides` row for the member counts like a use here. devscout records one when a dependency-injection registration names the interface and the implementing type. If only one type has a row and it is of this kind, the answer is for that type, with exit code 3.

A use inside the type itself counts, also one without a receiver, such as `Find(id)` in the class that declares `Find`. So the name of an interface member that other files call becomes ambiguous when the implementing class calls its own member of that name. `impact` and `tests` do not look at uses: they list the candidates whenever several types declare the member.

Two forms get to the callers from a candidate list:

- `devscout refs Type.Member` answers for one type.
- The bare name with `--pick all` answers for each candidate in its own section.

A member answer shows at most 30 `uses-member` rows for each candidate, also with `--all`. Its first line gives the full count, as in `40 inbound (showing 30)`.

### import-edges

```text
usage: devscout import-edges <file> --repo <id>
```

`--repo` is required. See [Cross-repo impact](../guides/cross-repo-impact.md).

### compiler-facts

```text
usage: devscout compiler-facts <run|import|status>
```

```text
usage: devscout compiler-facts run --solution <path.sln|path.csproj> [--target T] [--configuration C] [--platform P] [--capabilities a,b] [--timeout-ms N] [--output-cap-bytes N]
```

```text
usage: devscout compiler-facts import <file> [--target T] [--configuration C] [--platform P]
```

```text
usage: devscout compiler-facts status
```

See [Compiler facts](../guides/compiler-facts.md) for what each sub-command admits and reports.

### export

```text
usage: devscout export [--out FILE]
```

Writes the header line, one line per fact and the trailer to stdout, or to `FILE` through a temporary file in the same directory and a rename. The stream is documented in [Fact export](fact-export.md).

| Flag | Effect |
| --- | --- |
| `--out FILE` | Write the stream to `FILE` instead of stdout. The directory must already exist; a failed run leaves no file at the path and keeps any file already there |

Any other argument — a positional, an unknown flag, `--out` with no value or with a value that is itself a flag, or `--out` given twice — is a usage error (exit 2) with the usage line on stderr and nothing on stdout.

### audit

```text
usage: devscout audit --semantic <refs.jsonl> [--units F] [--defs F] [--json] [--assert F] [--fp-sites F]
```

See [methodology](../benchmarks/methodology.md#resolver-precision). An `audit` argument error exits 1, not 2. In text mode its message and usage go to stdout. With `--json` among the arguments, they go to stderr and stdout stays empty.

### hook

```text
usage: devscout hook <read|bash>
```

`hook` always exits 0 when it runs a filter: the filters answer on stdout and a refusal is a filter result, not a failed run. A usage error and an unknown-flag refusal exit 1 with the usage line on stderr. See [Agent hooks](../guides/agent-hooks.md).

### noop

```text
usage: devscout noop
```

`noop` exits 0 and does nothing. It is the harness probe.

### parse

```text
usage: devscout parse <file.cs>
```

### spans

```text
usage: devscout spans <file.cs>
```

### extract-dump

```text
usage: devscout extract-dump <file.cs>
```

### help

```text
usage: devscout help
```

`help` declares no flag. It prints the [help text](#help-text) on stdout and exits 0, and `-h` and `--help` give that text in any position. Any other flag-shaped argument is refused with exit 2 on stdout, and the refusal prints this usage line.

## Help and unknown flags

Every verb answers `-h` and `--help` with its own usage on stdout, exit 0, before it reads any other argument, the repository or stdin. A usage request changes no state. When a verb prints several usage lines, `--help` prints all of them, one per line. `help` answers `-h` and `--help` with the top-level help text, not with its usage.

```text
$ devscout clear --help
usage: devscout clear --all
usage: devscout clear --older-than <days>
usage: devscout clear --session <id-or-prefix>
```

A flag-shaped argument that a verb does not declare is refused before the verb runs. The refusal names the token and then prints the verb's usage. `noop`, `parse`, `spans`, `extract-dump` and `hook` refuse with exit 1 on stderr. `refs`, `read`, `impact`, `tests`, `find`, `at`, `batch`, `import-edges`, `compiler-facts`, `map`, `stats`, `clear`, `init` and `help` refuse with exit 2 on stdout. `export` refuses with exit 2 on stderr. `audit` exits 1 on an argument error. In text mode its message and usage go to stdout. With `--json` among the arguments, they go to stderr and stdout stays empty.

```text
$ devscout find Record --json
error: unrecognized argument '--json'
usage: devscout find <query> [--resources]
```

## Output formats

Text output shows a control character or a direction mark in a name, a path or a source line as an escape, such as `\n`, `\x1b` or `\u{202e}`, so each row stays on one line. A source line keeps its tabs, and the source block of `read` also keeps its line breaks. `--json` holds the exact value.

`refs`, `read`, `impact`, and `tests` also take `--json` (machine-readable) or `--compact` (one line per hit, for piping). A zero-hit query is reported as a zero hit, not as an error — the tool never guesses a different symbol on your behalf, and an ambiguous name prints every candidate instead of picking one. See [JSON output](json-output.md) for the full contract.

A text or `--compact` answer to `refs`, `read`, `impact` and `tests` opens with the **full** count before any row cap applies: `N inbound (showing M)` on `refs` and `read`, `N files (showing M)` on `impact` and `tests`. A table that was truncated can therefore never be mistaken for the whole answer. On `refs`/`read`, N counts the five reference kinds and the five TypeScript kinds (`call`, `jsx-use`, `dispatch`, `import`, `value-use`) and excludes the `bus-hop` rows, which are possible routes rather than references; on `impact`, N is the number of files the walk reached, whether or not the row cap printed them; on `tests`, no row cap applies and the two numbers agree. A resolved answer that reached nothing states `0 inbound (showing 0)` or `0 files (showing 0)`. The line belongs to those four verbs and those two formats: `--json` carries the same numbers as its own table fields instead, `find` has neither the line nor a JSON shape, and an ambiguous, not-found or fallback answer states no count at all.

JS/TS `refs` answers disclose `reference coverage: partial`. An empty resolved answer exits 3 and says `no indexed references; this does not mean the symbol is unused.`; a missing symbol keeps the separate not-found/fallback outcome. `read` qualifies its reference tables and retains its declaration success. See [nested declarations](typescript-modules.md#nested-declarations-and-bounded-references).

A text or `--compact` answer to `refs`, `read`, `tests` and `impact`, and a text answer to `find` — which has no format flag — ends with a `next:` line naming the cheapest verb to run next:

```text
next: devscout tests Widgetworks.Catalog.InMemoryCatalogStore | devscout impact InMemoryCatalogStore.cs
```

When the last `map` left something out, or when a resolved answer has no row, an answer can carry one more line, directly before `next:`:

```text
index coverage: only src; not read: 12 .cshtml, 3 .vb
```

`only` names the mapped folders and appears on every answer from an index with a narrower scope. `not read` counts the files of the types that `map` does not read, and appears where it can matter: on an answer without a row about a C# symbol, and for an unknown name. `skipped` names the C# files that are nested too deeply, on an answer without a row and for an unknown name. `not indexed` lists the uses that the index does not record, on a resolved answer without a row about a C#, Rust, TypeScript or JavaScript symbol. The exit code does not change. Under `--json`, [`indexCoverage`](json-output.md#indexcoverage) holds the facts of `only`, `not read` and `skipped` on every answer, also where the text line does not show them. It names at most 20 skipped files beside their full count, and it is absent when there is nothing to state. A file that Git ignores is in no count.

The `next:` line is written to be pasted, so an argument a shell would read as its own — a space, `#`, `$`, a quote, a glob — is single-quoted. Every suggestion was resolved against the verb it names before it was printed, so each command on the line runs as it stands. An answer with nothing left to suggest omits the line entirely. Under `--json` the same suggestions arrive as a `next` array of argv arrays, without the binary name; see [JSON output](json-output.md#next).

## Exit codes

Every status a verb returns is one of four named constants; [Exit codes](exit-codes.md) lists them, what produces each, and the statuses of the plumbing verbs that differ from the query verbs' convention. On `refs`, `read`, `impact` and `tests` the exit code follows the answer's outcome, as [JSON output](json-output.md#outcome) describes.

For an unresolved C# named type, `read` and `refs` can add “outside this index” on stderr
with one repository-relative source-use location. The type must have an exact, unambiguous
ordinary named-type use in the same fresh graph; a generic method's bound type parameter is
excluded. An explicitly qualified query needs that written qualification. `Type.Member` explains
only the owner type, without asserting that the member exists. The explanation replaces nearest-name
suggestions; otherwise existing advice remains. Stdout, JSON fields and exit 3 stay unchanged.
This establishes no package, assembly or external declaration identity. Run `devscout map` after
upgrading to refresh older indexes, which remain readable with their existing advice.

## read

`devscout read <symbol>` returns the indexed declaration's start and end lines, the verbatim source in that span, and its inbound references. `<symbol>` is a type name or a member seed (see [Seeds](../concepts.md#seeds) — a bare name, `Type.Member`, or `Namespace.Type.Member`); a member seed answers with its own declaration line and inbound references, carrying no span (nothing records an end line for a member on its own). Use `--compact` for a line-oriented summary or `--json` for structured output. References that originate inside the target declaration itself are excluded from inbound rows and counts, so recursive and other self-references do not look like external callers.
