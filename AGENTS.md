# Agent instructions

This is the one instruction file for coding agents that work on this repository.
[CONTRIBUTING.md](CONTRIBUTING.md) lists every gate that a pull request runs.

## Comments

Code shows how; a comment earns its place only by carrying a *why* the
code can't. Test intent belongs in the test itself or the fixture
README. A hook and CI reject "Case X:" notes, file:line citations,
tracker ids, tool/model names, plan labels ("Unit A3 item 4", bare
"item 7"), and test narration ("probes", "exercises the") in comments
and commit messages.

Bad:  `// Case a: Widget shares a name with Gadget -- probes bare-name lookup`
Good: `// Bare-name lookup must skip nested types to avoid Widget/Gadget collisions`
Scan: `python3 .claude/hooks/comment-hygiene.py --scan`
Scan commits: `python3 .claude/hooks/comment-hygiene.py --scan-commits origin/main..HEAD`
Selfcheck: `python3 .claude/hooks/comment-hygiene.py --selfcheck`

## Fixtures

Fixture sources carry no narrative headers. Case notes live in the fixture directory's own
`README.md`.

## Size and complexity

`tools/size-ratchet.toml` caps every file under `src/` and the exemptions the tree can carry. A new
file over the limit is split, not added to the list. Run
`sh tools/check-size-and-complexity.sh`.

## Tests that start the binary

Each test that starts the binary uses a fresh temporary `HOME`, `SCOUT_REGISTRY` and
`SCOUT_CONTENT_DB`. A shared store or configuration makes parallel tests collide.

## Commits

Every commit carries the sign-off: run `git commit -s`. Run `sh tools/check-dco.sh` on the range
before a pull request.

## Public prose

Run `sh tools/check-docs-hygiene.sh`. It scans tracked Markdown and `llms.txt` for tracker ids and
acceptance labels. Public prose carries no private path and no internal record.

## Support matrix dates

Run `sh tools/check-support-matrix-since.sh`. It reads `docs/reference/support-matrix.json` and
dates each cell from the release that first shipped it.

Each dated cell cites tests as `<path>::<name>`. The check reads the tree of each release tag. A
cited test is dated by the earliest release whose tree defines `fn <name>` in the cited file. A
test that is in no release tag but is in the checked tree dates the minor after the latest release
tag.

The bound of a cell is the later of two releases: the first release that holds each cited test, and
the `since` of the `find` cell of the same language. A `since` later than its bound is late. When a
cell is late, the check exits 1 and prints one line for it. When no cell is late, it exits 0.

The check matches a cited test by its file and function name. A renamed test, a test moved to
another file, or a name used again in the same file can give a false date.

The check needs a full clone that holds the release tags. A shallow clone, a source tarball, or a
directory outside Git cannot answer, and the check exits 2 with one refusal line.

## Architecture table

`ARCHITECTURE.md` maps Rust files recursively under `src/`, top-level Rust integration tests
under `tests/`, and immediate test support and fixture folders under `tests/` and `fixtures/`.
When adding, moving or removing one, update its canonical path row with its responsibility
and invariant in the same change; folder rows end in `/`. Run `sh tools/check-architecture.sh` and
`sh tools/check-architecture-selftest.sh`.

## Documentation index

A page that joins the docs index (`docs/README.md`) also joins `llms.txt`.

## Pre-1.0 design decisions

Until version 1.0, prefer stronger correctness, clearer domain boundaries and lower long-term
maintenance cost over the smallest change that works. Judge simplicity across the whole result,
not the size of one diff. Added complexity must serve an evidenced use case: name the case and the
test or fixture that shows it. These choices stay inside the
[stability policy](docs/reference/stability.md), which still decides what each release can change.

## Full gate list

[CONTRIBUTING.md](CONTRIBUTING.md) lists every gate, the build and test commands, and the sign-off
rule.
