# Stability

devscout is pre-1.0. Each surface that the reference pages name has one tier:
Stable, Preview, Experimental or Internal. Each tier has a change rule. The rules
apply to releases after 0.11.0. A surface that is on by default in 0.11.0 keeps
the tier this page gives it.

A surface is a command, option, flag, variable, exit code, output, file format,
language, edge kind or artifact. A deprecation or a trial is recorded in the
[deprecation ledger](#deprecation-ledger).

Release filename templates use the workflow include-matrix values: `<os_name>` and
`<arch>` identify the platform, and `<ext>` is empty or `.exe`. Sidecar suffixes
follow the complete binary name. The SBOM has its own literal filename.

## Stable

A Stable surface changes only after a deprecation: a CHANGELOG "Deprecated"
entry, a stderr warning and a docs badge. The incompatible change or the removal
comes no earlier than two minor releases after the release that deprecates it.

Answer content is Stable only for a language at the Stable level of the support
matrix, which is C# today. For a Preview language, the answer shape stays Stable
and the content is Preview.

| Surface | Kind | Note |
| --- | --- | --- |
| `init` | verb | Each flag its `--help` documents is Stable too. |
| `map` | verb | Each flag its `--help` documents is Stable too. |
| `find` | verb | Each flag its `--help` documents is Stable too. |
| `refs` | verb | Each documented flag is Stable except the Preview `--compact` flag. |
| `read` | verb | Each documented flag is Stable except the Preview `--compact` flag. |
| `impact` | verb | Each documented flag is Stable except the Preview `--compact` flag. |
| `tests` | verb | Each documented flag is Stable except the Preview `--compact` flag. |
| `clear` | verb | Each flag its `--help` documents is Stable too. |
| `-C` | option | Use another directory as the starting directory. |
| `-h`, `--help` | option | Shows the command list. |
| `-V`, `--version` | option | Shows the version. |
| `0` | exit code | The command completed and answered. |
| `1` | exit code | The command ran and could not answer: a refusal, an ambiguous seed or an unreadable environment. |
| `2` | exit code | The invocation was malformed. |
| `3` | exit code | A query resolved and reached nothing. |
| `SCOUT_REGISTRY` | variable | Path to the registry JSON. |
| `SCOUT_CONTENT_DB` | variable | Path to the shared content-dedup database written by the agent hooks. |
| `SCOUT_TELEMETRY` | variable | Opt-in query telemetry. |
| C# answers | language | The answer shape and the content are Stable. |
| Shared-query `--json` answer shape | output | [JSON output](json-output.md) uses `schema_version` 2 for `refs`, `read`, `impact` and `tests`. Shape is Stable; content follows the language's tier. The Experimental `at` and `batch` shapes are separate contracts. |
| Release binaries: `devscout-<os_name>-<arch><ext>` | artifact | Published executables, with the platform name and Windows suffix shown by the template. |
| Release checksums: `devscout-<os_name>-<arch><ext>.sha256` | format | SHA256 checksum files for the release binaries. |
| Release signatures: `devscout-<os_name>-<arch><ext>.sigstore.json` | format | Signature bundles for the release binaries. |
| Release support matrix: `support-matrix.json` | format | The [data-file contract](support-matrix.md#the-data-file): keys may be added without a schema bump; renaming, removing or changing the meaning of an existing key requires a `schema_version` bump. Its shape version is independent of release `version` and the query-answer schema version. |

## Preview

A Preview surface can change in any minor release, with a CHANGELOG entry. The
removal of a whole Preview verb, flag or variable comes one minor release after
its "Deprecated" entry.

| Surface | Kind | Note |
| --- | --- | --- |
| `compiler-facts` | verb | Optional compiler-derived facts. |
| `import-edges` | verb | Loads a cross-repo edge export. |
| `export` | verb | Writes the whole fact set as one stream. |
| `stats` | verb | Index and cache summary. |
| `SCOUT_COMPILER_ENGINE` | variable | Path to a compiler-facts engine. |
| `SCOUT_EXPERIMENTAL` | variable | Turns on the Experimental surfaces that its value names. |
| `--compact` | flag | An exception to the Stable tier of `refs`, `read`, `impact` and `tests`. |
| Human text output | output | The text answer of a query verb. |
| Compiler-facts artifact | format | The file [compiler-facts](../guides/compiler-facts.md) describes. |
| Fact export stream | format | The stream [Fact export](fact-export.md) describes. |
| Cross-repo edge export | format | The file `import-edges` loads. See [CLI reference](cli.md#import-edges). |
| TypeScript answers | language | The answer shape is Stable and the content is Preview. |
| JavaScript answers | language | The answer shape is Stable and the content is Preview. |
| Rust answers | language | The answer shape is Stable and the content is Preview. |
| Candidate and heuristic-tier edges | edge | Rows whose tier is not precise. |
| `bus-hop` rows | edge | Possible routes, with runtime routing unverified. |
| Release SBOM: `devscout-sbom.cdx.json` | format | The CycloneDX software bill of materials attached to a release. |
| `init` census label text | output | The language and supporting-input census labels are for people to read; scripts should not parse them. This shares the Human text output promise; `init` and its flags retain their Stable tier. |

## Experimental

A new edge kind or capability ships off by default, and one named switch on this
page turns it on. At the second minor release after the release that first ships
it, the release records Go or Drop. Go turns it on by default, and it takes the
tier that the tier rules give it. Drop removes it with a CHANGELOG "Removed"
entry and no window.

A new edge kind or capability ships as Experimental first. Surfaces on by
default in 0.11.0 or earlier keep the tier this page gives them.

`at` and `batch` are the only Experimental surfaces in 0.11.0.

| Surface | Kind | Note |
| --- | --- | --- |
| `at` | verb | Reports the declarations that hold one file line. Switch `SCOUT_EXPERIMENTAL=at`. |
| `batch` | verb | Answers `find`, `refs`, `read`, `impact` and `tests` lines from stdin with one index load for each root. Switch `SCOUT_EXPERIMENTAL=batch`. |

`SCOUT_EXPERIMENTAL` turns on the Experimental surfaces that its value names.
The value is a comma-separated list of names, and each name is written
`[a-z][a-z0-9-]*`. An unset or empty value turns every Experimental surface
off. Any other value gets one refusal that names the variable. A name that the
build does not know is ignored. Only an Experimental surface reads the
variable, so a malformed value never changes the answer of another verb.

## Internal

No promise. An Internal surface can change or go in any release, with no
deprecation window.

| Surface | Kind | Note |
| --- | --- | --- |
| `parse` | verb | Dumps the parse tree. |
| `spans` | verb | Dumps declaration spans. |
| `extract-dump` | verb | Dumps extraction records. |
| `audit` | verb | Scores edges against an oracle. |
| `hook` | verb | The agent hook filters. |
| `noop` | verb | Exits 0 and does nothing. |
| `SCOUT_DEBUG` | variable | Turns on hook debug output. |
| `SCOUT_EDGE_PROVENANCE` | variable | Writes a diagnostic edge artifact. |
| Artifact names and layout | artifact | See [Storage](storage.md). |

## Rules that apply to every tier

- A patch release never deprecates and never removes a surface.
- A moved page keeps a "moved to" stub for one minor release.
- `HOME` has no tier. It is not a devscout setting, and a default path that comes
  from it belongs to the tier of its variable.
- Retired variables are outside the tiers. [Environment variables](environment.md)
  lists them, and no release reads them.
- A stderr warning names the surface, its due version and the replacement.
- An Experimental switch is listed on this page.
- The first ticket that deprecates a surface designs the stderr warning. The
  first ticket that ships an Experimental surface designs its switch.

## Deprecation ledger

The ledger is one table. `Since` is the release that deprecates or first ships a
surface, and `Due` is the release that settles it. A Stable row spans at least
two minor releases, a Preview row at least one, and an Experimental row exactly
two.

| Surface | Tier | Since | Due | Status | Note |
| --- | --- | --- | --- | --- | --- |
| docs/answer-contract.md | Docs path | 0.9.0 | 0.10.0 | removed | Moved to [JSON output](json-output.md). |
| docs/csharp-coverage.md | Docs path | 0.9.0 | 0.10.0 | removed | Moved to [C# constructs](csharp-constructs.md). |
| docs/dotnet-target-coverage.md | Docs path | 0.9.0 | 0.10.0 | removed | Moved to [.NET targets](dotnet-targets.md). |
| docs/call-site-evidence-matrix.md | Docs path | 0.9.0 | 0.10.0 | removed | Moved to [Call-site evidence](call-site-evidence.md). |
| at | Experimental | 0.11.0 | 0.13.0 | trial | Switch `SCOUT_EXPERIMENTAL=at`. |
| batch | Experimental | 0.11.0 | 0.13.0 | trial | Switch `SCOUT_EXPERIMENTAL=batch`. |

Nested JS/TS declarations, bounded `value-use` dependencies and partial reference coverage are
default-on capabilities in 0.11.0 under its existing baseline. They require no Experimental switch.
