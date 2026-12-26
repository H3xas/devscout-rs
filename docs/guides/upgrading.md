# Upgrading

[CHANGELOG.md](../../CHANGELOG.md) lists what each release changes. This guide covers the steps an
upgrade can need.

## Worktree-local indexes

Each Git checkout now keeps an independent index under its Git administrative directory's
`scout/index/`. Run `devscout map .` or your intended registered scopes in each worktree before
querying it. An unmapped worktree does not read another worktree's index. Fragments are not shared.
Regenerate or explicitly re-import compiler facts and imported edges in each selected worktree.

The old common-directory index and Git-root `.scout` index files remain byte-for-byte intact;
there is no automatic migration or legacy deletion. To roll back, switch binaries, remap the
worktree you use and re-import your preserved attachment inputs. The old binary again uses its
shared last-mapper index. Avoid running old and new binaries concurrently against one store.

In Git checkouts, map and find use the worktree-local manifest. When map detects
`<root>/.scout/manifest.json` or `<git-common-dir>/scout/manifest.json`, it prints one
notice listing the paths it found. Those retired files can retain settings excerpts from an
older release. Delete the listed files to remove the stored excerpts. Outside Git,
`<root>/.scout/manifest.json` is the active manifest and map refreshes its settings purposes.

Successful `git worktree remove` reclaims the new index immediately. If you delete a checkout
folder manually, the next map in a surviving worktree reclaims its orphan index. Locked entries,
unreadable metadata and busy indexes are retained. See [Storage](../reference/storage.md).

## Artifact layout before 1.0

While the version is `0.x`, minor bumps may change derived artifact layouts. Follow the release
Upgrade entry and run `devscout map` to rebuild when required. Where the artifact directory is depends on whether the
root is a git repository; see [Storage](../reference/storage.md). The artifact names and layout
are in the Internal tier of the [stability policy](../reference/stability.md).

The per-file extraction cache and the compiler-fact artifact carry a generation in their file
names (`fragments-v<N>.json`, `compiler-facts-v<N>.json`). After deleting the artifact directory,
an optional compiler-fact artifact has to be acquired or imported again, as the
[compiler facts guide](compiler-facts.md) describes.

The current fragment pair is `fragments-v66.json` and `fragments-index-v66.json`. On a
normal upgrade, the first `map` re-extracts the indexed files. Both headers require the current build's
source-content identity, payload form and owner. A different build within the same release also
re-extracts and replaces this pair at the same paths; an identical build reuses unchanged inputs.
Missing, malformed or mixed headers after an interrupted write cause a cold rebuild. Strict
fact export refuses an unusable pair until `map` replaces it.

A written transport type name reads in the scope of its declaring type. It also reads in the
nested types of the repository class bases of that type.

The native source-path storage transition establishes generation 65. Subsequent source changes
within this release use the automatic build identity. Release preparation advances the numeric
generation when opening or preparing a new release; feature work keeps that established number.

## Bare member names in 0.11.1

`refs` and `read` with a bare member name, such as `refs Save`, choose between the types that declare
the member [by their recorded uses](../reference/cli.md#bare-member-names). Uses without a receiver now
count too, so the same call can change in both directions: callers with exit 0 can become a list of
candidates with exit 1, and a list can become one answer with exit 0. On MassTransit, 176 member
names change from callers to a list, and 99 from a list to one answer.

A script that expects exit 0 for a bare member name should name the type, as in
`devscout refs Type.Member`. The bare name with `--pick all` answers for each candidate in its own
section.

## Native source names

Unix source filenames and descendant directories may contain non-UTF-8 bytes under a UTF-8 root.
Record version 3, digest version 2, graph version 5 and manifest `path_encoding: "unix-hex-v1"`
keep those identities separate. UTF-8 stored keys remain literal; other Unix keys use a leading
NUL, `unix:` and lowercase hex for the complete path. These are private storage keys, never CLI
input. Query schema 2 uses the public [byte-path objects](../reference/json-output.md#source-paths-and-identifiers).

After upgrading, run `devscout map` in each worktree that will answer queries. An incompatible
publication is rebuilt from source across the requested and registered scopes; old lossy identities
are not translated or carried forward. Missing or corrupt scope metadata refuses before writes.
A failed or interrupted publication cannot certify fresh; run a successful map to recover.

For a downgrade, stop active maps, select the old binary and rebuild the entire registered scope
set with it. Do not restore an old freshness record over newer artifacts or translate encoded keys
backward. If its old reader cannot begin, quarantine only the derived index artifacts described in
[Storage](../reference/storage.md), then rebuild. Preserve source files, registry and configuration.
Check an ordinary UTF-8 symbol query and freshness afterward; native filename support returns to the
older binary's unsupported behavior.

Repository roots, configured scopes and required project/configuration input paths remain UTF-8.
No escaped CLI/batch input grammar or compiler-fact exchange for native names is added. Fact export
refuses indexed native names. Linux tests must execute on a filesystem that accepts the fixture
bytes. macOS explicitly skips native filename cases with a reason; pure codec/parser tests still
run there, and those results cannot replace Linux execution evidence.

## Freshness and the index owner

From 0.10.0 an index is certified by one worktree at a time and by the bytes it was built from.
Two consequences follow for an upgrade, and one for a downgrade:

- **After upgrading, the first `map` is cold.** A record written by an earlier release carries
  neither the owning worktree nor content digests, so queries answer `unknown` with reason
  `no-index-state` and a note to re-run `map` until one runs. That `map` also re-extracts every
  file at the new cache generation.
- **Map each worktree after the layout upgrade.** A linked checkout without a local index is
  unmapped until it runs its own `map`; it does not read the legacy shared index. A copied
  foreign-owner record still cannot certify the reading worktree.
- **A downgrade needs a re-map too.** An earlier release reads the new record as one it cannot
  certify, so it answers `unknown` until its own `map` rewrites the record in the older shape.
  0.11.0 and 0.11.1 write the same record, so there a query does not notice the change. Run `map`
  yourself after each change between releases, in both directions.
- **Going back and upgrading again is safe.** Two releases can use the same `graph.json` and keep
  their own `fragments-v<N>.json` pair beside it. From 0.11.1, `map` reuses its pair only with the
  graph that it wrote itself. If another release has mapped the worktree since then, `map` normally
  extracts every file again, rebuilds the graph and tries to remove the older pair. You do not have
  to delete a file. Two cases differ, and the graph is right in both. An older file that `map` cannot
  remove can make later runs extract again. If the clock went back and the graph has the same bytes,
  `map` can skip the extraction.

## Graph schema history

- **Graph schema 2 adds `member`, `tier`, `units`, and `stats.heuristic_by_tier`.** `member` is
  written on every `uses-member` edge, `tier` on the heuristic ones; `units` (the discovered
  `.csproj` projects) is appended last. A `uses-member` edge also carries an optional `source` key
  (`"semantic"` or `"semantic-discovered"`), set only when an admitted compiler-facts artifact
  produced the edge and omitted entirely otherwise, so a syntax-only graph stays byte-identical to
  one built before compiler-fact consumption existed. A v1 graph.json is rebuilt automatically on
  the next `map`.
- **Schema 3 adds the `implements`/`overrides` edge kinds** and their `edges_by_kind` counters; a
  v2 graph.json is rebuilt the same way a v1 one is.
- **Schema 4 adds the optional `inside` edge key.** It marks an inbound edge whose reference lies
  inside the declaration of its target ([JSON output](../reference/json-output.md)). The next
  `map` rebuilds a schema-3 graph.json and extracts each file again at the release fragment generation,
  also when no source file changed. Current binaries require a rebuild of older graph schemas
  before queries can read them.

The `--json` answers carry their own `schema_version`, described in
[JSON output](../reference/json-output.md#schema_version).

## Moved documentation pages

The JSON contract, the C# construct catalogue, the .NET target catalogue and the call-site
evidence page moved under [`docs/reference/`](../README.md#reference). Their old paths were
removed in 0.11.0:

- `docs/answer-contract.md` is now [JSON output](../reference/json-output.md).
- `docs/csharp-coverage.md` is now [C# constructs](../reference/csharp-constructs.md).
- `docs/dotnet-target-coverage.md` is now [.NET targets](../reference/dotnet-targets.md).
- `docs/call-site-evidence-matrix.md` is now [Call-site evidence](../reference/call-site-evidence.md).

The deprecation ledger in the [stability policy](../reference/stability.md) records each removal
and its due version.
