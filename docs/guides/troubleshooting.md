# Troubleshooting

## A query prints a staleness warning

Re-run `devscout map .` after edits; it re-parses only what changed and leaves the graph alone
when nothing moved (`... 0 new, 0 removed ...; graph unchanged`). If the index falls behind
`HEAD`, queries print a staleness warning on stderr rather than silently answering from stale
data. When files changed, a text answer also says `index is stale: N files changed since map`, and
each row of a changed file shows `(file changed since map)` at its recorded line. Nothing watches
the filesystem for you; see [Freshness](../concepts.md#freshness).

## A query says that there is no index

Every query, `find` included, exits 1 when it has no index that it can read, and names the command
to run. `there is no index yet` means that this checkout was never mapped. `written by an older
devscout version` means that an upgrade changed the format. Run `devscout map` in both cases. Exit 3
always means that the index was read and holds nothing for the query.

## A query in a nested repository answers from the outer one

A submodule or a nested repository without its own index is answered from the index around it.
stderr names both folders. Run `devscout init` in the nested folder to give it its own index.

## `map` or `init` fails

`init` registers the repository and installs the hooks before it maps. When only the map fails, it
exits 1 and says that the other steps are done. Correct the cause and run `devscout map`. A script
that only registers repositories can use `devscout init --no-map`.

- **Git refuses the folder.** Git does not work in a folder of another owner until you allow it, so
  devscout cannot see which files are ignored. The message holds Git's own text with the
  `git config --global --add safe.directory` command.
- **The folder is read-only.** The message names the path that could not be written. Correct
  this and run `devscout map`.
- **No home folder.** The registry of all repositories lives in the home folder. With neither `HOME`
  nor `SCOUT_REGISTRY` set, `init` writes nothing and exits 1. `map` works without a registry.

## A query answers zero hits

A zero-hit query is reported as a zero hit, not as an error — the tool never guesses a different
symbol on your behalf. When nothing in the graph carries the seed at all, the note on stderr
advises a text-search fallback (`rg` or `grep`) rather than rephrasing. When the seed resolved and
the answer is simply empty, the outcome is `zero-hit`; [Outcomes](../concepts.md#outcomes) tells
the cases apart.

An empty answer does not mean that the symbol is unused. Its `index coverage:` line lists the uses
that the index does not record, such as a C# call on a cast. Search the text for those.

A name in a language or construct the index does not record cannot be found either:
[Limitations](../limitations.md) lists what is not indexed or not resolved.

## A query lists several candidates

An ambiguous name prints every candidate instead of picking one. A member seed carried by more
than one type lists one row per candidate; pass `--pick N` (one-based) to select the nth row. An
out-of-range `N` is a usage error (exit code 2). A Rust path two items share within a file is
ambiguous too; name the second one by its id, which carries a `-1` suffix
([Seeds](../concepts.md#seeds)).

Pass `--pick all` when the sweep wants every candidate rather than one. Each candidate is answered
in its own section, and no section is merged with another. Each section equals the `--pick N` answer
for its number, so a caller can compare them or parse the `sections` array under `--json`
([JSON output](../reference/json-output.md#the-sections-envelope)).

## Paths under `/tmp` print as `/private/tmp`

macOS resolves `/tmp` to `/private/tmp`, so `init` and `map` print the resolved path.

## The hook install printed a snippet instead of installing

`init` writes the agent settings file only when it exists and has a shape it recognises. With no
settings file, invalid JSON or an unexpected shape, it prints the snippet to merge by hand; a
hook failure never fails `init`. See [Agent hooks](agent-hooks.md).

For C# `read` and `refs`, “outside this index” means the fresh graph retained an exact named-type
use and no indexed declaration for it. The accompanying `file:line` points to a source use,
not an external declaration. `Type.Member` explains the owner only. Generic parameters, uncertain
or ambiguous evidence, aliases, constructed types and near spellings do not establish this advice.
It does not identify a package or prove an external declaration or member exists. The note is
stderr-only: stdout, JSON and exit 3 keep their usual meaning. Older graphs keep the existing
advice until a normal `devscout map` re-extracts source and refreshes the graph; subsequent maps
can reuse the refreshed cache.

## The read cache or registry moves between runs

The content store follows `HOME` by default. Set `SCOUT_CONTENT_DB` to keep it at a fixed path
when `HOME` varies between invocations, and `SCOUT_REGISTRY` for the registry; see
[Environment variables](../reference/environment.md).

## The compiler-fact lane did not apply

`map` prints a `lane:` line naming why an admitted artifact was not used: a stale artifact, a
moved import, no complete compilation, nothing confirmed, or an unreadable artifact. The
[compiler facts guide](compiler-facts.md#the-lane-line) lists every reason and its detail token.

## After an upgrade, answers or artifacts look wrong

While the version is `0.x`, minor bumps may change artifact layout; delete the artifact directory
and re-run `devscout map`. Artifact layout is in the Internal tier of the
[stability policy](../reference/stability.md). See [Upgrading](upgrading.md).
