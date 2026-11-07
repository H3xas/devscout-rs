# Upgrading

[CHANGELOG.md](../../CHANGELOG.md) lists what each release changes. This guide covers the steps an
upgrade can need.

## Artifact layout before 1.0

While the version is `0.x`, minor bumps may change artifact layout — delete the artifact directory
and re-run `devscout map` after upgrading. Where the artifact directory is depends on whether the
root is a git repository; see [Storage](../reference/storage.md). The artifact names and layout
are in the Internal tier of the [stability policy](../reference/stability.md).

The per-file extraction cache and the compiler-fact artifact carry a generation in their file
names (`fragments-v<N>.json`, `compiler-facts-v<N>.json`). After deleting the artifact directory,
an optional compiler-fact artifact has to be acquired or imported again, as the
[compiler facts guide](compiler-facts.md) describes.

The current fragment pair is `fragments-v63.json` and `fragments-index-v63.json`. The first
`map` after upgrading extracts each file again once. Both headers require the current build's
source-content identity, payload form and owner. A different build within the same release also
re-extracts and replaces this pair at the same paths; an identical build reuses unchanged inputs.
Missing, malformed or mixed headers after an interrupted write cause a cold rebuild. Strict
fact export refuses an unusable pair until `map` replaces it.

A written transport type name reads in the scope of its declaring type. It also reads in the
nested types of the repository class bases of that type.

Release preparation advances the numeric generation once, when opening or preparing a new release;
feature work relies on the automatic identity. An in-flight branch merging that release target
keeps its established generation, removes its local bump, history comment and duplicate upgrade
notice, retains feature changes, adapts tests and regenerates storage docs where needed.

## Freshness and the index owner

From 0.10.0 an index is certified by one worktree at a time and by the bytes it was built from.
Two consequences follow for an upgrade, and one for a downgrade:

- **After upgrading, the first `map` is cold.** A record written by an earlier release carries
  neither the owning worktree nor content digests, so queries answer `unknown` with reason
  `no-index-state` and a note to re-run `map` until one runs. That `map` also re-extracts every
  file at the new cache generation.
- **A query from a linked worktree reads `unknown` with reason `other-worktree`** until that
  worktree runs its own `map`. Only the worktree that last mapped answers `fresh`.
- **A downgrade needs a re-map too.** An earlier release reads the new record as one it cannot
  certify, so it answers `unknown` until its own `map` rewrites the record in the older shape.
  Leftover files the older build does not know about (`index-digests.json`, `map.lock`,
  `fragments-v<N>.json` and its index) cost disk only and can be deleted by hand.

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
  also when no source file changed. Until then, `read` keeps the line rule: it hides each row
  whose line is inside the line span of the declaration it prints.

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
