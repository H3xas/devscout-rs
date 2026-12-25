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

Before opening a pull request, run the same policy inventory as CI against your intended target:

```sh
rustup toolchain install 1.97.1 --profile minimal --component clippy --component rustfmt
sh tools/preflight.sh --base origin/main --submitted-head "$(git rev-parse HEAD)"
```

Use your actual target, such as `origin/release/0.11.0`, in place of `origin/main`. The command
requires macOS or Linux, POSIX shell, Git with shared target history and release tags, Python
3.11+, and rustup with the exact producer in `tools/preflight-toolchain.toml`. It verifies the
canonical compiler binaries and uses the same producer on both sides. It does not install tools.
Run `sh tools/preflight.sh --list` for the versioned JSON inventory, command templates and
applicability. No gate is run by listing.

The inventory includes the vendored classifier selfcheck, strict tracked-source/comment scan,
submitted commit hygiene and DCO, docs privacy and relative links, architecture mapping,
base exception policy and size advisories, shipped-code complexity, identified all-target
Clippy diagnostics, rustfmt when a configuration exists, rustdoc with warnings denied, and
policy self-tests including support-matrix dates. The tracked working-tree set includes staged
additions; untracked and ignored source is outside the authoritative scan. Stage new files first.
Enumeration, read/decode, policy, compiler and incomplete-stream failures refuse the run.

`--base` is required. The command prints the resolved target, candidate and comparison merge base.
It never substitutes the candidate after a bad base. `--submitted-head` takes a full commit id;
commit checks inspect its nonempty submitted range above the target merge base, excluding a
synthetic PR merge commit. Omit submitted context for local work before commits exist: those
checks visibly report **not applicable**. Supply it before a PR. Exit 0 means the applicable policy
inventory completed, exit 1 is a policy violation, and exit 2 is `preflight: unreadable-input`.
A refusal names its failed operation and a correction; retry after fixing that input.

Clippy debt is identified by lint, target/package and source owner/anchor with occurrence
multiplicity. Removing unrelated warnings cannot pay for a new warning, even for the same lint in
the same file. Line-only movement and Git-recognized renames retain identity. Unmatchable or
ambiguous source evidence refuses comparison. Parallel runs have separate source snapshots and
build roots; keep tracked inputs stable for a run and retry if it observes a change.

The comparison base owns lint and suppression policy. Existing reasoned exceptions remain usable;
removals and provable narrowing are allowed. New/replaced suppressions, broader groups or
conditions and raised enforcing thresholds fail `policy-review-required`. Remove or narrow the
change, or obtain separate target-policy review and incorporate that accepted policy into the
comparison base. Editing a reason, approval field, exemption count or candidate configuration
cannot grant an exception. The ordinary command has no baseline-refresh or approval switch.
Clippy tool attributes such as `#[clippy::msrv]` and `#[clippy::cognitive_complexity]`, and
`#[automatically_derived]` and `#[doc(hidden)]`, are unsupported lint configuration and refuse
inspection, including inside `cfg_attr`. Remove these attributes and use the base-owned
lint/Clippy policy; supporting these forms requires separate target-policy review.

File length is an advisory review signal. `tools/size-ratchet.toml` retains historical line/count
summaries; crossing 800 lines or a historical per-file ceiling alone does not fail or require a
file-list addition. Review cohesion and dependencies using the architecture map and build/test
evidence. Shipped code still denies function length above 100 and cognitive complexity above 25,
under `not(test)` crate attributes. Refactor a failing function along its behavior boundaries;
existing reasoned base exceptions remain available. A large cohesive module need not be split
merely to distribute lines.

The strict source adapter imports `.claude/hooks/comment-hygiene.py` without changing its rules,
self hash or editor-hook installation. Its declared source extensions remain Rust, C#, TypeScript,
TSX, JavaScript, Python, shell, YAML and TOML, with the shared scanner/self-fixture exclusions.
Docs retain their own tracked Markdown/`llms.txt` scope and offline relative-link checker. External
URLs and heading fragments are not checked. Every canonical architecture row follows its source,
integration test or immediate support/fixture folder; missing/stale/duplicate/malformed rows fail.

Policy success is one lane. CI runs on pushes to `main` and `release/**`, and on PRs targeting
those branches. Ordinary PRs use the event target for policy and submitted commits. Ordinary pushes
use the before commit. For branch creation, a zero before SHA selects the fetched default branch.
For the 0.11 release line, the CI adapter verifies and uses the reviewed release policy commit
for creation, release PRs into the default branch and their verified merge pushes. Use a two-parent
release merge and keep the source branch on origin until merge CI has fetched it. Release PRs
retain the actual target for submitted comments and DCO through `--submitted-base`. Pushes omit
submitted context. Native Windows shell preflight is outside the supported policy platforms.

The other CI lanes remain separate, with these prerequisites and applicability:

| Lane | Commands and prerequisites | Applicability |
| --- | --- | --- |
| Build/test and CLI stability | Stable Rust; `cargo build --locked --all-targets`, `cargo test --all-targets`, `python3 tools/check-native-paths.py`, `python3 tools/check-stability-inventory.py --self-test`, `python3 tools/check-stability-inventory.py --binary target/debug/devscout`. CI retains an unlocked build fallback only when Cargo.lock is absent. | Ubuntu, the CI events above; native filename matrix requires Linux. |
| Fact export | Node 24.22.1; `node tools/fact-export/check.mjs --selftest` and `node tools/fact-export/check.mjs fixtures/fact-export/*.ndjson`. | Build/test job, the CI events above. |
| Native compilation | Stable Rust with the selected target; `cargo build --locked --lib --bins --target <target>`. | Linux, macOS and Windows matrix below, the CI events above; no test compilation in this lane. |
| Package metadata | Stable Rust; `cargo publish --dry-run`. | Ubuntu, the CI events above; this does not publish. |
| Semantic oracle | .NET restore/build/test and pinned snapshot SDK workflow in `ci.yml`; `python3 tools/dotnet-snapshots.py --sdk-root "$SNAPSHOT_DOTNET_ROOT" --check` and `python3 tools/qualify-dotnet-targets.py --check`, oracle regeneration/diffs and isolated devscout audit assertions. Use the workflow's exact SDK roots, fixture commands and fresh stores. | Ubuntu semantic job, the CI events above; requires .NET SDKs and offline/restore packages listed there. |
| Supply chain | `cargo install cargo-deny --locked`, `cargo deny check`; policy in `deny.toml`. | Ubuntu, the CI events above; run locally for dependency changes. |
| Additional workflows | Angular scope and semantic truth profiles retain their workflow-specific triggers, prerequisites and commands; Scorecard retains its hosted permissions/events. | See `.github/workflows/` for their event filters; a policy pass does not certify them. |

The finite policy fixture suite is `sh tools/check-preflight-selftest.sh`. An individual selector
from its listing in `tools/tests/preflight/README.md` can be run while developing a gate. The docs,
architecture, DCO and support-date self-tests remain available as standalone shell delegates.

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

This appends a `Signed-off-by` trailer using the name and
email from your git config. Pull requests with unsigned commits will be asked to amend and
force-push before merge; CODEOWNERS review does not substitute for the DCO trailer.

## Benchmark publications

Follow the [benchmark contact policy](docs/benchmarks/contact.md) when updating comparison pages.
Use a visible Benchmark contact line before the first comparison table and dated Corrections
entries on results and progress pages. Keep dispute notes outside generated sections. When adding
a peer, register its names and aliases and add a failing missing-contact fixture.

Stage new Markdown before running the publication checks. The policy preflight runs both checks
in CI. The tests render reports offline from fixture data.

```sh
python3 -B tools/check-benchmark-contact.py
python3 -B -m unittest discover -s tools -p test_benchmark_contact.py
```

Append `--check` to a TypeScript report command to validate the existing output against the stored
scores and its publication metadata. For peer reports, use the commands in the
[release runbook](docs/benchmarks/release-run.md).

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
