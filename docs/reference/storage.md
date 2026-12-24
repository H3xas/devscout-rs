# Storage

> **Generated.** Every byte of this page is written by `tests/docs_sync.rs` from
> the definitions the binary itself uses, and the page is never edited by hand: a change that
> belongs here belongs in the source. Regenerate it with `BLESS=1 cargo test --test docs_sync`,
> and resolve a merge conflict in it by regenerating rather than by merging edits.

## Where it stores things

Inside a Git repository, each worktree keeps its own index under its canonical Git administrative directory. These files never show up as untracked source files. The main checkout uses `.git/scout/index/`; a linked checkout uses its own `<git-common-dir>/worktrees/<entry>/scout/index/`:

```text
<git-admin-dir>/scout/index/manifest.json                   file -> purpose + symbol index
<git-admin-dir>/scout/index/index-state.json                the freshness record: owner, generation, indexed HEAD, content digests, and the identities of the two artifacts
<git-admin-dir>/scout/index/index-digests.json              per-file content digest for every indexed file, for this generation
<git-admin-dir>/scout/index/map.lock                        the lock a `map` holds while it publishes
<git-common-dir>/scout/status-index/                        the private Git index copies: `<worktree>.<identity>.pair` binds the input record to the index bytes a worktree keeps, `<worktree>.publish.<pid>.<n>` prepares publication, `<worktree>.snapshot.<pid>.<n>` is one read's snapshot of it, which `git status` refreshes in place of the real index, and `<worktree>.readers` is the lock a read of that worktree holds. A read also removes the files of a worktree that is gone. devscout remakes them, so you can delete them, but only while no devscout process runs
<git-admin-dir>/scout/index/graph/graph.json                definitions, edges, and project units
<git-admin-dir>/scout/index/graph/fragments-v66.json        per-file extraction cache (incremental map), stamped with its owning worktree
<git-admin-dir>/scout/index/graph/fragments-index-v66.json  the fragment cache's own index of what it holds
<git-admin-dir>/scout/index/graph/project-units.json        csproj staleness sidecar (present only with a project model)
<git-admin-dir>/scout/index/graph/rust-crates.json          Cargo crate-model staleness sidecar (present only with a Cargo package in scope)
<git-admin-dir>/scout/index/graph/transport-inputs.json     transport-input staleness sidecar (present only with a transport site)
<git-admin-dir>/scout/index/graph/ts-inputs.json            TypeScript configuration-input staleness sidecar (present only when TypeScript resolution read a configuration file)
<git-admin-dir>/scout/index/graph/imported-edges.json       the imported cross-repo edge set `import-edges` writes
<git-admin-dir>/scout/index/graph/compiler-facts-v1.json    optional versioned compiler-fact artifact; absent unless `compiler-facts run|import` has admitted one
<git-common-dir>/scout/log/queries.jsonl                    query-verb telemetry, one JSON line per answered invocation (opt-in; SCOUT_TELEMETRY=1)
```

Every name above is a literal, and every one of them comes from a named constant in the source, so the fragment generation is the `fragments-v66.json` this build writes rather than a placeholder. The [upgrading guide](../guides/upgrading.md) covers what to do when a release changes the layout.

## Schema versions

| Artifact | Version |
| --- | --- |
| `graph.json` | 6 |
| `index-state.json` | 3 |
| `index-digests.json` | 2 |
| `imported-edges.json` | 1 |
| `compiler-facts-v1.json` | artifact 2, contract 1 |
| `fragments-v66.json` | generation 66 in the name |
| `queries.jsonl` | 1 |

The fragment pair and the compiler-facts artifact carry their version in the name; the rest carry a `version` field. `manifest.json` carries none: the manifest is an ordered JSON object whose own shape is its schema. Its optional last key `coverage` holds what the last `map` saw and did not read: counts by file type, and the files nested too deeply; it is absent when there is nothing to state.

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
compatible fragments. The numeric fragment generation of this release is 66.

## Fragment release generation and build identity

After the native source-path transition to generation 65, release preparation advances the numeric fragment cache/index generation once per release. Feature changes take no new number. A build embeds a SHA256 identity over the complete `src/` tree and `Cargo.lock`: sorted canonical relative names and framed raw contents, independent of Git, timestamps or checkout location. Source packages build without Git. Missing or unreadable required inputs fail the build.

Both top-level JSON headers require `build_identity` (64 lowercase hexadecimal characters), the current `payload` form and the owning worktree. The index header also has `graph_sha256`, the digest of the `graph.json` that the same `map` wrote. Reuse admits the entire pair, its matching entry keys and that graph before extraction planning. If the graph has other bytes, `map` extracts every file again. It does the same for a regular file on the superseded list whose modification time is equal to or later than that of the index, or if one of the two times cannot be read. Missing, malformed, incompatible or disagreeing headers, foreign ownership and unsupported payloads make the pair unusable. The next `map` extracts again and atomically replaces the same release-named files, including recovery from an interruption between their writes. No digest-named files accumulate. An identical build with unchanged input and configuration stays warm without extraction or graph rebuild when the graph and cache pass the reuse checks. A superseded file that survives cleanup can still force extraction under the timestamp rule. Strict fact export refuses an unusable pair, or a pair of another graph, until remapped.

## One owner per index

Mapping one worktree changes none of another worktree's indexed answers or line spans. Run `devscout map .` or the intended registered scopes separately in each worktree, including nested worktrees. Nested roots are excluded from the outer map. Fragment caches are reused only within their owning worktree; fragments are never shared across worktrees. A copied foreign-owner artifact remains uncertifiable.

A map holds its own worktree's publication lock for the whole run. Same-worktree maps serialize; maps in different live worktrees progress independently. The in-progress marker precedes input reads, and the certifying record is published last. A query racing a map or following an interrupted map never certifies an unfinished generation. Attachment publication uses the same local lock.

A successful `git worktree remove` immediately removes that worktree's complete index with its administrative directory. After a checkout folder is deleted by hand, the next map in a surviving worktree sweeps its orphan index. Queries, hooks and exports do not perform that scan. Locked entries, unreadable or malformed metadata and busy indexes are retained; a later map can retry a busy index. Cleanup removes only the recognized index namespace, preserving Git metadata and other stores. Malformed metadata at the selected root refuses with `unreadable worktree metadata`.

Upgrades do not adopt or delete the old common-directory index or a Git root's legacy `.scout/manifest.json`. A worktree without its new local index starts unmapped. Remap each worktree and regenerate or re-import its compiler facts and imported edges. Legacy bytes remain available for rollback; see [Upgrading](../guides/upgrading.md). Common telemetry and the private Git-status cache keep their existing locations, and hook SQLite stores remain per-root under `.scout`.

In Git checkouts, map and find use the worktree-local manifest. When map detects `<root>/.scout/manifest.json` or `<git-common-dir>/scout/manifest.json`, it prints one notice listing the paths it found. Those retired files can retain settings excerpts from an older release. Delete the listed files to remove the stored excerpts. Outside Git, `<root>/.scout/manifest.json` is the active manifest and map refreshes its settings purposes.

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

The content database normally lives at `$HOME/.claude/scout/content.db`. An absolute or relative `SCOUT_CONTENT_DB` may put it inside a repository; with `SCOUT_CONTENT_DB` unset and no [home folder](environment.md) it is `content.db` relative to the current directory. Those repository locations receive the same protection. An explicitly empty override keeps SQLite's temporary-database behavior. Untracked and ignored stores, and genuinely non-Git locations, keep their usual behavior. Git is required only for Git worktrees.

`stats` and the age/session forms of `clear` return exit 1 with an actionable error on stdout. Hooks keep exit 0 and report refusal on stderr: a cache refusal leaves the tool result untouched; a content refusal skips cross-repository dedup only. If tracking cannot be established, `store tracking check failed` refuses the store too; check Git availability and repository metadata before retrying.

Recovery is manual: stop processes using the store, remove the database and its named sidecars from the owning index (for example, `git rm --cached --ignore-unmatch -- .scout/cache.db .scout/cache.db-wal .scout/cache.db-shm`), then discard the untrusted copies and let devscout regenerate them. Use the resolved content database's paths for that store, and add an ignore rule to prevent tracking it again. Review and commit the index changes as appropriate. Devscout performs none of these recovery steps. Admission does not validate untracked bytes or defend against concurrent local path/index replacement.

## Ordering

Artifact ordering is fixed and deterministic by design; do not rely on it staying byte-identical across minor versions. Ordering is load-bearing but not a stability promise.

## What is a contract and what is not

None of the files above is a contract. They are this tool's own storage: their shape, their key order and even their names change between releases, and a consumer that reads them is reading an implementation detail.

[`devscout export`](fact-export.md) is the contract. It reads these artifacts and writes one versioned, schema-described stream, so a storage change stays an internal change rather than becoming a release every consumer has to follow. A fact that is not in that stream is not published, whatever the private files happen to contain.
