# Releasing (maintainer notes)

This is maintainer-only reference for cutting a release and for the one-time crates.io
setup that lets the release workflow publish without a stored registry token. Nothing here
is required reading for a contribution — see [CONTRIBUTING.md](CONTRIBUTING.md) instead.

## Cutting a release

1. Update `CHANGELOG.md` (move `[Unreleased]` into a dated `[x.y.z]` section) and bump the
   `version` in `Cargo.toml` in the same commit. Bump the `version` in
   `docs/reference/support-matrix.json` to the same value, then regenerate its page and the
   README block with `BLESS=1 cargo test --test support_matrix`. Add the `[x.y.z]` compare-link
   definition and change the `[Unreleased]` definition to compare the new tag with `HEAD`. Check
   that each user step has its `### Upgrade` entry. For each open row of the deprecation ledger
   in `docs/reference/stability.md` that is due at this version, settle the row. Remove the
   surface and mark the row `removed`, or record Go or Drop for an Experimental row.
   `cargo test --test stability_policy` fails after the version bump until every due row is
   settled. Refresh `Cargo.lock` with `cargo update -p devscout-rs --offline`, and update the
   release named in the benchmark note in `docs/benchmarks/README.md` so the scorecard says
   whether this release changes resolver output.
2. Write the GitHub release body in `release-notes/X.Y.Z.md`. Use the `##` headings
   `What's new`, `Upgrading`, `Known limits`, and `Full changelog` in that order. Put visible
   prose in every section and say explicitly when there are no upgrade steps or known limits.
   In `Full changelog`, put a Markdown link to
   `https://github.com/H3xas/devscout-rs/blob/vX.Y.Z/CHANGELOG.md` on its own line. Replace any
   pending benchmark text before tagging.
3. Merge that to `main`. From the repository root, run `python3 tools/check-release-notes.py vX.Y.Z`
   on the commit you will tag. Wait until the `CI` run that the push of this commit started has
   passed: the release starts only from a commit with passed CI. Then push the tag with
   `git tag vX.Y.Z && git push origin vX.Y.Z`.

   A release branch that touches anything under `.github/workflows/` cannot be pushed over
   an HTTPS remote: the push authenticates with the `gh` OAuth token, which does not carry
   the `workflow` scope, and GitHub answers "refusing to allow an OAuth App to create or
   update workflow ... without `workflow` scope". Use the SSH remote
   (`git@github.com:H3xas/devscout-rs.git`), or run `gh auth refresh -h github.com -s workflow`.
4. The `Release` workflow checks the tagged notes and the CI result of the commit before it builds
   Linux/macOS/Windows binaries,
   signs each with cosign (keyless), attests build provenance for each, generates a CycloneDX SBOM,
   and attaches all of it, along with the `.sha256` sidecars and `support-matrix.json`, to the
   GitHub Release for that tag. The workflow sets the release body to the checked notes on every
   run. It never publishes to crates.io on its own.
5. To publish the same version to crates.io, run the `Release` workflow manually
   (`workflow_dispatch`) against the `vX.Y.Z` tag with the `publish` input set to `true`.
   This requires the one-time Trusted Publishing setup below to already be in place.

## Releasing without passed CI

Each job that builds or publishes first reads the newest `push` run of `ci.yml` for the exact commit
of the tag. A failed, cancelled, missing or running result stops the job, and so does a list of runs
that cannot be read. The jobs do not wait: run the failed jobs again after CI ends. Each attempt
reads the result again.

When CI cannot finish for a reason outside the code, for example because no macOS runner is
available, set the repository variable `RELEASE_CI_WAIVER` to the full commit id, a space and the
reason:

```sh
gh variable set RELEASE_CI_WAIVER --body "$(git rev-parse 'vX.Y.Z^{commit}') no macOS runner is available"
```

Then run the failed jobs again. The waiver works for that commit only. Each job prints the real CI
result and the reason in its log and in the step summary. Remove the variable after the release
with `gh variable delete RELEASE_CI_WAIVER`.

## One-time crates.io Trusted Publishing setup

The `crates-io` job in `.github/workflows/release.yml` authenticates to crates.io via
[Trusted Publishing](https://crates.io) (OIDC) using `rust-lang/crates-io-auth-action`,
instead of a long-lived `CARGO_REGISTRY_TOKEN` secret. This has to be configured once, by a
crate owner, before the first Trusted Publishing run:

1. Sign in to crates.io with an account that owns (or will own) the `devscout-rs` crate.
2. From the crate's settings — or, before the crate's first publish, from the account-level
   "add a trusted publisher" flow — add a GitHub Actions trusted publisher with:
   - Repository owner: `H3xas`
   - Repository name: `devscout-rs`
   - Workflow filename: `release.yml`
   - Environment: leave blank (this workflow does not use a GitHub Environment)
3. Do not create or store a `CARGO_REGISTRY_TOKEN` repository secret. If one exists from
   before this setup, remove it — Trusted Publishing replaces it entirely, and an unused
   long-lived token left in place is exactly the kind of standing credential this setup is
   meant to avoid.
4. Verify by dispatching the `Release` workflow against an existing tag with
   `publish: true` and confirming the `cargo publish` step succeeds.

If the trusted publisher is ever misconfigured or removed, the `Authenticate to crates.io`
step fails with a clear error from crates.io rather than silently skipping the publish.
