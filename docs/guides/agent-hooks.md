# Agent hooks

The agent hooks are optional. The index, `map` and every query verb work without them; they only
change what a coding agent sees when it reads a file it has already read in the same session.

## What `init` installs

`devscout init` merges two `PostToolUse` entries into the agent settings file at
`$HOME/.claude/settings.json`, backing up the existing file first: `devscout hook read` and
`devscout hook bash`. They read a tool result on stdin and, when the same content has already
been read in the session, replace the payload with a one-line marker instead of repeating it.
Skip this with `devscout init --no-hooks`; the hook install is independent of the index, and a
failure there never fails `init`. On Windows, `$HOME` is your user profile folder when `HOME` is
not set, as in PowerShell.

The two entries match the `Read` and `Bash` tools and run the absolute path of the `devscout`
binary that ran `init`. A path with a space, or with another character that a shell would act on,
is in double quotes:

```json
{
  "hooks": {
    "PostToolUse": [
      { "matcher": "Read", "hooks": [{ "type": "command", "command": "/path/to/devscout hook read" }] },
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "/path/to/devscout hook bash" }] }
    ]
  }
}
```

On Windows, run `devscout init` from PowerShell or Git Bash. Claude Code needs Git Bash to run the
generated hooks when the `devscout` executable path contains spaces.

`init` prints what it did on its `hooks:` line:

- `hooks: installed (Read, Bash); backup <path>`: the entries were added and the previous file
  was copied to `settings.json.bak.<timestamp>` beside it. Every other key in the file is kept.
- `hooks: already installed (idempotent)`: both entries were already present, so nothing was
  written and no second backup was made.
- `hooks: no settings file at <path> -- add manually:` (or a settings file that is not valid
  JSON, or has an unexpected shape): nothing was written, and `init` prints the snippet above
  with the real binary path for you to merge by hand.
- `hooks: skipped (--no-hooks)`.

## What the read hook offers

On the first agent-hook read of an indexed code file, devscout offers the
nearest mapped symbol. A ranged read chooses the declaration nearest to the
requested range; a full-file read chooses the first mapped declaration. The
offer does not replace or truncate the file content, and non-code, unmapped,
stale, or already-offered reads do not produce another offer.

An offer is made only when the index certifies the bytes being read: the
reading worktree published it, at the HEAD this read already resolved, the
`graph.json` is still the one the record names, and the file's bytes on disk
hash to the digest that index recorded. A sibling worktree's index, a file
edited again after it was indexed, and an index written by an earlier release
therefore produce no offer. The whole check is a small record file, the digest
table and one hash -- the hook runs no `git status` per read.

## What the hooks store

The hooks are the only writers of the read-freshness cache, `<root>/.scout/cache.db`, and of the
content-addressed `content.db`; plain CLI use does not touch them. `devscout clear` drops
freshness rows by age or by session, `devscout clear --all` drops the whole freshness cache,
and `devscout stats` summarises them. Where these files live,
and the variables that move them, are in [Storage](../reference/storage.md) and
[Environment variables](../reference/environment.md). `SCOUT_DEBUG=1`, or a `.scout/debug`
file, turns on hook debug output.

## A refused SQLite store

Before SQLite opens the cache or resolved content database, devscout checks the owning Git
index for that database, its `-wal` and `-shm` sidecars, and symlink components. A tracked path
refuses that store, even when it is ignored or missing from disk. If Git or its metadata cannot
establish tracking, the store is refused with `store tracking check failed`.

Hooks still exit 0 and write the diagnostic to stderr. A cache refusal leaves the tool result
untouched; a content refusal skips cross-repository dedup while the admitted root read continues.
`stats` and age/session `clear` refusals exit 1 with their error on stdout.

The content path is normally `$HOME/.claude/scout/content.db`. `SCOUT_CONTENT_DB` can select an
absolute or relative path inside a repository; with `SCOUT_CONTENT_DB` unset and no home folder,
`content.db` is relative to cwd and is guarded there too. Untracked, ignored and non-Git stores
retain their existing behavior. See [Storage recovery](../reference/storage.md#sqlite-store-admission-and-recovery)
for manual index removal followed by discarding and regenerating untrusted copies. An ignore
rule alone does not remove existing tracking; devscout never performs recovery automatically.

## Remove the hooks

1. Open `$HOME/.claude/settings.json`.
2. Under `hooks.PostToolUse`, delete the two entries whose `command` is the path of the `devscout`
   binary, with or without quotes, followed by `hook read` or `hook bash`. If `PostToolUse` is then
   empty, delete it too.
3. Or restore the backup `init` printed: copy `settings.json.bak.<timestamp>` over
   `settings.json`. This also drops any change made to the file since the backup.
4. Optionally delete the read-freshness cache, `<root>/.scout/cache.db`, and the content store
   (`$HOME/.claude/scout/content.db`, or the path `SCOUT_CONTENT_DB` names).

Removing the hooks does not affect the index: `map`, `find`, `refs`, `read`, `impact` and `tests`
answer as before.
