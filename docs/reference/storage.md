# Storage

> **Generated.** Every byte of this page is written by `tests/docs_sync.rs` from
> the definitions the binary itself uses, and the page is never edited by hand: a change that
> belongs here belongs in the source. Regenerate it with `BLESS=1 cargo test --test docs_sync`,
> and resolve a merge conflict in it by regenerating rather than by merging edits.

## Where it stores things

Inside a git repository, artifacts live under the git common directory, so they never show up as untracked files. The index belongs to one worktree at a time — the worktree that last ran `map` there, named by its Git administrative directory:

```text
<git-common-dir>/scout/manifest.json                   file -> purpose + symbol index
<git-common-dir>/scout/index-state.json                the freshness record: owner, generation, indexed HEAD, content digests, and the identities of the two artifacts
<git-common-dir>/scout/index-digests.json              per-file content digest for every indexed file, for this generation
<git-common-dir>/scout/map.lock                        the lock a `map` holds while it publishes
<git-common-dir>/scout/status-index/                   the private Git index copies: `<worktree>.<identity>.pair` binds the input record to the index bytes a worktree keeps, `<worktree>.publish.<pid>.<n>` prepares publication, `<worktree>.snapshot.<pid>.<n>` is one read's snapshot of it, which `git status` refreshes in place of the real index, and `<worktree>.readers` is the lock a read of that worktree holds. A read also removes the files of a worktree that is gone. devscout remakes them, so you can delete them, but only while no devscout process runs
<git-common-dir>/scout/graph/graph.json                definitions, edges, and project units
<git-common-dir>/scout/graph/fragments-v65.json        per-file extraction cache (incremental map), stamped with its owning worktree
<git-common-dir>/scout/graph/fragments-index-v65.json  the fragment cache's own index of what it holds
<git-common-dir>/scout/graph/project-units.json        csproj staleness sidecar (present only with a project model)
<git-common-dir>/scout/graph/rust-crates.json          Cargo crate-model staleness sidecar (present only with a Cargo package in scope)
<git-common-dir>/scout/graph/transport-inputs.json     transport-input staleness sidecar (present only with a transport site)
<git-common-dir>/scout/graph/ts-inputs.json            TypeScript configuration-input staleness sidecar (present only when TypeScript resolution read a configuration file)
<git-common-dir>/scout/graph/imported-edges.json       the imported cross-repo edge set `import-edges` writes
<git-common-dir>/scout/graph/compiler-facts-v1.json    optional versioned compiler-fact artifact; absent unless `compiler-facts run|import` has admitted one
<git-common-dir>/scout/log/queries.jsonl               query-verb telemetry, one JSON line per answered invocation (opt-in; SCOUT_TELEMETRY=1)
```

Every name above is a literal, and every one of them comes from a named constant in the source, so the fragment generation is the `fragments-v65.json` this build writes rather than a placeholder. The [upgrading guide](../guides/upgrading.md) covers what to do when a release changes the layout.

## Schema versions

| Artifact | Version |
| --- | --- |
| `graph.json` | 6 |
| `index-state.json` | 3 |
| `index-digests.json` | 2 |
| `imported-edges.json` | 1 |
| `compiler-facts-v1.json` | artifact 2, contract 1 |
| `fragments-v65.json` | generation 65 in the name |
| `queries.jsonl` | 1 |

The fragment pair and the compiler-facts artifact carry their version in the name; the rest carry a `version` field. `manifest.json` carries none: the manifest is an ordered JSON object whose own shape is its schema.

## Source path identities

A current manifest declares `path_encoding: "unix-hex-v1"`. UTF-8 source keys remain literal strings. Other Unix keys contain a leading NUL, `unix:` and lowercase hex for the complete repository-relative native path. Empty, absolute, dot, parent, NUL-containing and noncanonical representations are refused before opening. Configuration inputs remain validated UTF-8 paths. These stored keys are not public input syntax. See [Upgrading](../guides/upgrading.md#native-source-names) for full-scope rebuild and downgrade procedures, and [JSON output](json-output.md#source-paths-and-identifiers) for public rendering.

Graph schema 6 appends an optional `external_type_uses` collection after existing fields.
Each record carries `name`, optional source-written `qualified`, repository-relative `file` and
positive `line`. It is explanatory metadata, separate from definitions and edges. Empty collections
are omitted. Queries still read native-path schema 5 without this advice; map and export require
the current schema. Invalid optional evidence supplies no hint while valid core query data stays
readable. Public query JSON remains schema 2.

C# fragment references append optional `typeParameter` after existing fields. `true` identifies a
lexically bound type parameter, `false` positively identifies an ordinary named type, and omitted,
null or invalid values are unknown. Only known ordinary uses can support outside-index advice.
The changed source-content build identity rejects older fragment pairs even with unchanged source
mtimes: a normal map re-extracts source and rebuilds the graph. A further map can reuse the new
compatible fragments. Numeric fragment generation remains 65.

## Fragment release generation and build identity

After the native source-path transition to generation 65, release preparation advances the numeric fragment cache/index generation once per release. Feature changes take no new number. A build embeds a SHA256 identity over the complete `src/` tree and `Cargo.lock`: sorted canonical relative names and framed raw contents, independent of Git, timestamps or checkout location. Source packages build without Git. Missing or unreadable required inputs fail the build.

Both top-level JSON headers require `build_identity` (64 lowercase hexadecimal characters), the current `payload` form and the owning worktree. Reuse admits the entire pair and its matching entry keys before extraction planning. Missing, malformed, incompatible or disagreeing headers, foreign ownership and unsupported payloads make the pair unusable. The next `map` extracts again and atomically replaces the same release-named files, including recovery from an interruption between their writes. No digest-named files accumulate. An identical build with unchanged input and configuration stays warm without extraction or graph rebuild; strict fact export refuses an unusable pair until remapped.

## One owner per index

The paths above are shared by every linked worktree of a repository, but the index is not. A `map` records the worktree that produced it, and a query asked from any other worktree reports `unknown` with reason `other-worktree` rather than an answer labelled `fresh`. The reading worktree runs `map` once to take the index over. A `map` in one worktree also reuses no extracted fragment another worktree wrote: the fragment cache carries its owner too. Nested worktrees resolve to themselves and are excluded from the outer map, while sharing the index owned by the last mapper.

The freshness record is written by atomic rename and before that is preceded by an in-progress marker, so a query racing a `map` — or reading after a crash — sees the previous generation intact or a run in flight, never a half-written pair. A `map` holds the lock above for the whole run, so two maps of one repository serialize instead of interleaving. The record is local to the repository; nothing about it is transmitted anywhere.

Outside a git repository the same tree is written to `<root>/.scout/` instead. `devscout init` also adds that directory to the repository's local exclude file so the legacy location is ignored when it is not already tracked.

The compiler-fact artifact is described in [Compiler facts](../guides/compiler-facts.md), and the imported cross-repo edge set that `import-edges` writes beside the graph in [Cross-repo impact](../guides/cross-repo-impact.md).

## Stores outside the repository

Three stores live outside the repo:

- **Registry** — `$HOME/.claude/scout/repos.json`, the list of roots `devscout` knows about.
- **Read-freshness cache** — `<root>/.scout/cache.db` plus a content-addressed `content.db`, both SQLite. These are only written by the agent hooks (`devscout hook read|bash`); plain CLI use does not touch them.
- **Hook debug output** — `<root>/.scout/debug.log`, appended to only while `SCOUT_DEBUG=1` or a `<root>/.scout/debug` entry turns it on.

[Environment variables](environment.md) move the registry and the content database.

## SQLite store admission and recovery

Before opening `<root>/.scout/cache.db` or the resolved content database, devscout checks the owning Git worktree's index for the database and its `-wal` and `-shm` sidecars. A tracked path or tracked symlink component refuses that store before SQLite runs, including staged entries and files missing from disk. Symlink targets and linked worktrees use their own indexes. Ignoring an already tracked file does not untrack it.

The content database normally lives at `$HOME/.claude/scout/content.db`. An absolute or relative `SCOUT_CONTENT_DB` may put it inside a repository; when both `HOME` and `SCOUT_CONTENT_DB` are unset it is `content.db` relative to the current directory. Those repository locations receive the same protection. An explicitly empty override keeps SQLite's temporary-database behavior. Untracked and ignored stores, and genuinely non-Git locations, keep their usual behavior. Git is required only for Git worktrees.

`stats` and the age/session forms of `clear` return exit 1 with an actionable error on stdout. Hooks keep exit 0 and report refusal on stderr: a cache refusal leaves the tool result untouched; a content refusal skips cross-repository dedup only. If tracking cannot be established, `store tracking check failed` refuses the store too; check Git availability and repository metadata before retrying.

Recovery is manual: stop processes using the store, remove the database and its named sidecars from the owning index (for example, `git rm --cached --ignore-unmatch -- .scout/cache.db .scout/cache.db-wal .scout/cache.db-shm`), then discard the untrusted copies and let devscout regenerate them. Use the resolved content database's paths for that store, and add an ignore rule to prevent tracking it again. Review and commit the index changes as appropriate. Devscout performs none of these recovery steps. Admission does not validate untracked bytes or defend against concurrent local path/index replacement.

## Ordering

Artifact ordering is fixed and deterministic by design; do not rely on it staying byte-identical across minor versions. Ordering is load-bearing but not a stability promise.

## What is a contract and what is not

None of the files above is a contract. They are this tool's own storage: their shape, their key order and even their names change between releases, and a consumer that reads them is reading an implementation detail.

[`devscout export`](fact-export.md) is the contract. It reads these artifacts and writes one versioned, schema-described stream, so a storage change stays an internal change rather than becoming a release every consumer has to follow. A fact that is not in that stream is not published, whatever the private files happen to contain.
