# Contributing to devscout

Thanks for considering a contribution. This document covers how to build and test the
project, the quality gates a pull request needs to pass, how to sign off your commits, and
what the release gate actually checks.

For anything not covered here, open a discussion or an issue first — especially before a
large change, so the design can be agreed on before code is written.

## Code of conduct

Participation in this project is governed by the [Code of Conduct](CODE_OF_CONDUCT.md).

## Building and testing

```sh
cargo build --all-targets
cargo test
```

`cargo test` runs the unit tests embedded in `src/` plus every integration test under
`tests/`, including the public conformance suite described below. The suite uses `libc` to
set a file-size limit and the `SIGXFSZ` disposition in a child process on Linux and macOS,
and `yaml-rust2` to check the release workflow offline against the stability policy. Both
are test-only dependencies. Nothing in the test suite reaches the network.

**Native source names.** On Linux, `python3 tools/check-native-paths.py` runs the native filename
matrix and requires every expected filesystem case to pass, with no missing or ignored cases.
Fixture creation failure fails the test. On macOS, native filename cases are explicitly ignored
with a reason; byte/codec/parser and native argv tests still run. macOS skips do not provide Linux
execution evidence.

**Fixtures.** Fixture sources carry no narrative headers; case notes live in the fixture
directory's own `README.md`.

**Temporary test folders.** Each allocating Rust test runs inside an explicit outcome boundary.
Directory owners survive derived paths, fixture assertions, open handles and running children;
children are killed and reaped during teardown. The same ownership rules cover tool selftests.
Successful tests and default failed runs remove their owned folders. Set
`DEVSCOUT_TEST_KEEP_FAILED=1` to retain folders belonging to a failed parent test and report their
paths. Unset or `0` disables retention; an expected child error or caught/expected panic is success.

```sh
python3 tools/check-test-temp-cleanup.py --selftest
python3 tools/check-test-temp-cleanup.py -- cargo test --locked --all-targets
python3 tools/check-test-platform-inventory.py
```

The runner creates a private root with separate owned and external scratch subtrees, forces
retention off, waits for the command, and inspects owned entries before removing the run root.
A leftover, unreadable inspection or failed command fails the gate and retains its run root for
inspection. Compiler/SDK scratch uses the external subtree. The test-only
`DEVSCOUT_TEST_TMP_ROOT` input selects an existing absolute writable parent; helpers never own or
remove that supplied parent. Invalid declarations or checker arguments refuse with
`test-temp-input-invalid` before allocating or launching tests. Creation/removal errors remain
operational failures. These inputs do not configure the shipped binary.

**Historical temporary folders.** For a one-time cleanup of folders left by older test runs,
stop all devscout test runs and their children across worktrees. Inspect the absolute temporary
directory you intend to clean, substitute it below, and run the preview. Inspect every printed
path, then run the identical block with `delete` in place of `preview`. Keep that directory
quiescent throughout preview and deletion. Deletion cannot be undone; never run this as part of
a test run. The command selects only the three listed historical directory families directly
under the selected root. It skips files, links and reparse points and leaves other prefixes alone.

```sh
python3 - '/absolute/temporary/root' preview <<'PY'
import os
from pathlib import Path
import shutil
import stat
import sys

root = Path(sys.argv[1])
mode = sys.argv[2]
if mode not in ("preview", "delete"):
    raise SystemExit("mode must be preview or delete")
root_metadata = root.lstat()
reparse = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400)
if (not root.is_absolute() or not stat.S_ISDIR(root_metadata.st_mode)
        or getattr(root_metadata, "st_file_attributes", 0) & reparse):
    raise SystemExit("select an absolute, existing directory, not a link")
prefixes = (
    "devscout-test-home-",
    "scout-resolve-test-",
    "scout-transport-readme-",
)
selected = []
with os.scandir(root) as entries:
    for entry in entries:
        if entry.name.startswith(prefixes):
            metadata = entry.stat(follow_symlinks=False)
            if (stat.S_ISDIR(metadata.st_mode)
                    and not getattr(metadata, "st_file_attributes", 0) & reparse):
                selected.append(root / entry.name)
for path in sorted(selected):
    print(repr(os.fspath(path)))
    if mode == "delete":
        shutil.rmtree(path)
print(f"{mode}: {len(selected)} directories")
PY
```

CI runs the complete applicable suite and cleanup checks natively on Linux, macOS and Windows.
Private-index optimization tests are Unix-only. Eight compiler-facts cases use shell engines and
are Unix-only; its fourteen portable import/status/refusal cases still execute on Windows.
The native case-list check rejects missing or ignored cases. Unix sockets run on Unix and the
exclusive Windows file-handle lifetime case runs on Windows.

**Documented commands.** `cargo test --test documented_commands` runs every `console` block of
`README.md`, `docs/getting-started.md` and the tracked `docs/guides/*.md` on a fresh copy of
`docs/sample/`. If a command prints other output than its example, the test fails and names the
page, the original physical command line, the expected lines and the actual output. When a
command exits with another status than the page declares, the test also fails. A change to a
documented output updates its example in the same change.

Console fences can stand at the top level, inside explicit blockquotes, or in one-level list
items. Nested quotes can use spaced (`> > `) or compact (`>> `) prefixes; each nonblank body line
and the closing fence must use the opening quote prefix consistently. For example:

> ```console
> $ devscout init --no-hooks
> ...
> $ devscout refs IOrderRepository
> Shop.Data.IOrderRepository  (interface)  4 inbound (showing 4)
> ...
> ```

Lists accept decimal markers ending in `.` or `)` and unordered `-`, `+` or `*` markers followed
by ASCII spaces. A fence can be the item's first content or follow its paragraph and a blank
line. Body and closing lines start at the item's content column, including three spaces after
`1. `. For example:

1. Run the sample commands.

   ```console
   $ devscout init --no-hooks
   ...
   $ devscout refs IOrderRepository
   Shop.Data.IOrderRepository  (interface)  4 inbound (showing 4)
   ...
   ```

Backtick and tilde fences need at least three markers. A close uses the same container and marker
kind, at least the opening length, and only trailing whitespace. Non-console fences use the same
closing rule, so scanning reaches later console examples. Empty structural lines are allowed.
Only the container prefix is removed: relative output indentation, internal blank lines, literal
leading `>`, command arguments, `? <status>` and `...` elision retain their meaning. Diagnostics
keep original page line numbers, including after paragraphs or preceding non-console fences.

Detected console declarations with inconsistent prefixes, ambiguous indentation or no matching
close fail with `unreadable console declaration`. Existing command, status and extra info-word
refusals still apply. Standalone indented fences have no inferred list context. Nested lists,
combined list/quote containers, lazy quote continuation, tab-based structure, HTML/table wrappers
and indented code blocks are outside this grammar.

Before opening a pull request, run:

```sh
cargo fmt --all -- --check
cargo clippy --lib --bins
cargo clippy --all-targets
sh tools/check-clippy-baseline.sh origin/main
sh tools/check-architecture.sh
sh tools/check-architecture-selftest.sh
sh tools/check-size-and-complexity.sh
sh tools/check-support-matrix-since.sh
sh tools/check-docs-hygiene.sh
sh tools/check-docs-hygiene-selftest.sh
python3 tools/check-markdown-links.py
python3 -m unittest discover -s tools -p test_markdown_links.py
```

The docs hygiene gate checks public prose for private tracker/acceptance labels and runs the
relative Markdown link checker. It uses Git, POSIX shell and Python 3 offline. The checker scans
tracked Markdown using working-tree content, resolves local file/directory destinations from the
containing page, and requires tracked targets. External URLs and heading fragments are not
validated. The checker exits 0 for a clean scan, 1 for broken destinations and 2 when it cannot
complete the check; either failure also fails the hygiene gate. The two self-test commands use
isolated temporary Git repositories.

[ARCHITECTURE.md](ARCHITECTURE.md) maps recursive Rust modules under `src/`, top-level
integration-test files (`tests/*.rs`), immediate test support folders under `tests/`, and
immediate fixture folders under `fixtures/` to their responsibilities and invariants. Read it
before editing code. Add, move or remove each canonical backticked first-column path row in
the same change as its path; folder rows end in `/`, and nested support/fixture files belong
to their folder row. CI runs the checker and its isolated shell self-test on every push.
Missing, stale, duplicate and malformed rows fail the check; prose references do not count.

`cargo fmt --all -- --check` must be clean — CI enforces this on every pull request.

Two clippy lints are denied at their default thresholds: `too_many_lines` at 100 lines and
`cognitive_complexity` at 25. The denies are crate attributes on each shipped crate root,
guarded by `not(test)`. They gate shipped code only, so a long or complex test function
trips neither lint, and `cargo clippy --all-targets` exits 0. A function under `src/` that
trips either is split. An existing one that cannot be is carried by a single
`#[allow(...)]` attribute whose `reason` says why. `tools/size-ratchet.toml` caps how many
of those attributes the tree may hold. That same ratchet caps every file under `src/` at
800 lines, except the large files it names individually at their current length.
Those numbers only shrink: a new file over the limit is split, never added to the list. CI
runs `cargo clippy --lib --bins --locked`, the ratchet check, and a self-test proving the
check rejects an oversized file and an extra exemption. CI also runs
`sh tools/check-clippy-baseline.sh "$BASE"` against the merge base to reject added warnings across
all targets, including tests, while allowing the existing baseline.

`cargo clippy` is not otherwise a zero-warnings baseline project-wide (a pre-existing set of
`too_long_first_doc_paragraph` / missing-backtick rustdoc lints predates this contributing
guide and CI does not gate on it — see [ROADMAP.md](ROADMAP.md)). What CI does expect,
and what review will ask for, is that a pull request does not make clippy's opinion of the
files it touches any worse than it found them, and that any new module you add is clean
under `cargo clippy --all-targets -- -D warnings` on its own. When in doubt, run the
deny-warnings form locally and treat every new warning your diff introduces as a defect to
fix before requesting review.

If you add or change a dependency, also run the license/advisory check CI runs:

```sh
cargo install cargo-deny --locked
cargo deny check
```

Its policy lives in `deny.toml` at the repo root.

## Compile gate for release targets

CI also compiles the shipped library and binaries on the three native targets
that `release.yml` builds. The gate runs on a push to `main` or to a branch
that matches `release/**`, and on a pull request whose base branch matches
either pattern. No tag and no manual dispatch is necessary.

| Runner | Target |
| --- | --- |
| `ubuntu-latest` | `x86_64-unknown-linux-gnu` |
| `macos-latest` | `aarch64-apple-darwin` |
| `windows-latest` | `x86_64-pc-windows-msvc` |

Each row installs stable Rust with its target and runs one command:

```sh
cargo build --locked --lib --bins --target <target>
```

The gate compiles the library and the binaries only. It does not compile test
targets and it does not run the test suite on macOS or Windows. `--all-targets`
is not used, because the integration suite under `tests/` uses Unix-only APIs:
`tests/private_status_index.rs` imports `std::os::unix::fs::PermissionsExt`.
The gate proves that the shipped code, including the non-Unix status-reader
fallback, builds on each platform. `cargo test` still runs in the Ubuntu
`build-and-test` job.

A failed target installation, compile or link fails its matrix row and the
workflow conclusion. No row continues on error, and one row's failure does not
cancel the remaining rows.

## Fragment cache policy

Release preparation changes the numeric fragment cache/index generation once when opening or
preparing a release and records one cache-rebuild Upgrade bullet. Feature changes take no number:
the build hashes the complete `src/` tree and `Cargo.lock`, including source-package builds without
Git. Both persisted headers must match that build identity, payload form and owner before reuse.

An in-flight branch merging the release target keeps its established generation. Drop the branch's
local numeric bump, new version-history comment and duplicate upgrade notice; retain the feature
change, adapt its tests and regenerate storage documentation if needed. A moved target alone does
not call for another number. Within a release, a changed build replaces the same cache/index paths
on the next `map`; the identical build stays warm on unchanged input.

## Developer Certificate of Origin

Every commit must carry a sign-off certifying you wrote it or otherwise have the right to
submit it under the project's license, per the [Developer Certificate of
Origin](https://developercertificate.org/). Add the sign-off with:

```sh
git commit -s
```

This appends a `Signed-off-by: Your Name <you@example.com>` trailer using the name and
email from your git config. Pull requests with unsigned commits will be asked to amend and
force-push before merge; CODEOWNERS review does not substitute for the DCO trailer.

## Pull requests

- Keep changes focused; unrelated cleanup belongs in its own PR.
- Add or update tests for behavior you add or change.
- Update `CHANGELOG.md` under `[Unreleased]` for anything user-visible (see
  [Changelog](#changelog)).
- Fill in the pull request template, including the DCO checkbox.

## Changelog

`CHANGELOG.md` follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Write every
entry for the reader who upgrades the tool.

- **Categories.** Under a version heading, use only `Added`, `Changed`, `Deprecated`,
  `Removed`, `Fixed`, `Security` and `Upgrade`.
- **Size.** One bullet has at most 3 lines, and no line of a bullet is longer than 100
  characters. A bullet says what changed for the user, and it links to the docs for detail.
  Do not name an internal constant. Describe its effect instead.
- **`### Upgrade`.** Add an `Upgrade` subsection for work the reader must do: a re-index, a
  configuration change or another step. A change of the graph schema, the fragment
  generation, the answer `schema_version` or the manifest version always needs one.
- **Compare links.** Every tagged version heading has one link definition. `[Unreleased]`
  compares the newest version tag with `HEAD`. Each dated version compares the next older
  tag with its own tag. The oldest tagged version links its tree. `[0.1.0]` has no tag and
  no definition.
- **Ledger.** A deprecation adds a row to the deprecation ledger in
  [the stability page](docs/reference/stability.md). The row names the tier, the release
  that deprecates, the due release and the replacement. A new Experimental surface adds a
  `trial` row with its due release. The release that reaches the due version records Go or
  Drop.

## Reaching release-gate confidence locally

Releases are additionally checked, before a tag is pushed, against a private behavioral
parity corpus that pins this project's graph contract against a second, non-public
implementation of the same contract. That corpus is not published, so a contributor outside
the maintainer team cannot re-run it directly — but nothing you need to trust a change
depends on it being public.

The public equivalent lives in this repository and runs in CI on every pull request:

- **`tests/conformance.rs`**, backed by the invented fixtures under
  `fixtures/conformance/`, exercises the same command surface the private corpus pins —
  `map`, `find`, `refs`, `impact`, and `tests` — across both a C# and a TypeScript file in
  one pass. Run it on its own with `cargo test --test conformance`.
- The rest of the suite under `tests/` and the unit tests in `src/` cover the extraction and
  resolution behavior in depth (generic arity, nested-type binding, preprocessor handling,
  freshness, and more).

A green `cargo test` locally is the same signal CI produces, and CI's `build-and-test` job
is what a maintainer checks before cutting a release — the private corpus is an additional,
maintainer-side check on top of that, not a replacement for it. If you can make `cargo test`
pass, you have reached the same public confidence bar the release process starts from.

## License

By contributing, you agree that your contributions are licensed under the same terms as the
project: MIT OR Apache-2.0 (see [README.md](README.md#license)). The project will not be
relicensed away from those terms — see [GOVERNANCE.md](GOVERNANCE.md).
