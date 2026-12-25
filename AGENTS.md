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
Authoritative scan: `python3 tools/check-comment-hygiene.py`. The policy preflight includes
source/commit scans and the unchanged vendored classifier selfcheck.

## Fixtures

Fixture sources carry no narrative headers. Case notes live in the fixture directory's own
`README.md`.

## Size and complexity

File length and the historical summaries in `tools/size-ratchet.toml` are advisory. Review module
cohesion and dependencies; a file over 800 lines alone does not require splitting or a new list
entry. Shipped-code function length (100) and cognitive complexity (25) remain denied under
`not(test)`; refactor failing behavior boundaries. The explicit comparison base owns reasoned
exceptions and suppressions. New/replaced or broadened exemptions and raised enforcing thresholds
require separate target-policy review; candidate counts, reasons and approval fields grant none.
Run `sh tools/check-size-and-complexity.sh --base <intended-target>`.

## Tests that start the binary

Each test that starts the binary uses a fresh temporary `HOME`, `SCOUT_REGISTRY` and
`SCOUT_CONTENT_DB`. A shared store or configuration makes parallel tests collide.

## Commits

Every commit carries the sign-off: run `git commit -s`. Preflight with submitted context checks
the actual submitted commits; the standalone delegate is `sh tools/check-dco.sh <base-sha> <head-sha>`.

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

## Policy and separate CI lanes

Run `sh tools/preflight.sh --base <intended-target> --submitted-head "$(git rev-parse HEAD)"`
before a PR. `--base` requires shared target history; `--list` prints the authoritative inventory.
macOS/Linux prerequisites are POSIX shell, Git with release tags, Python 3.11+ and rustup with
Rust 1.97.1, Clippy and rustfmt as pinned in `tools/preflight-toolchain.toml`. Stage additions;
untracked/ignored source is outside the scan. Keep inputs stable. Missing submitted context is
visibly not applicable; malformed/unsupported inputs refuse with exit 2 and no clean summary.
Policy violations exit 1; completed applicable inventory exits 0.

[CONTRIBUTING.md](CONTRIBUTING.md#building-and-testing) is the shared contract for the inventory,
producer installation and permitted repairs, plus the exact commands/prerequisites/applicability
of the separate build/test, fact-export, native compile, package dry-run, semantic/oracle,
supply-chain and additional workflow lanes. Read that table before reporting full CI coverage.
Policy CI runs on pushes to `main`/`release/**` and PRs targeting them. For the 0.11 release line,
initial uploads, same-repository release PRs into the default branch and verified release merge
pushes use a reviewed release policy commit. Submitted PR checks still use the actual target and
submitted head. Other updates use their before commit and other branch creations use the fetched
default branch. Pushes omit submitted context. The separate DCO workflow remains.
