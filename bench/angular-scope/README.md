# Angular scope oracle

This development-only oracle pins Angular 18.2.10. It calls `parseTemplate` and
`R3TargetBinder` without compiling, rendering or executing templates. The MIT-licensed
compiler and TypeScript parser are locked npm development dependencies; neither ships
with devscout. Use Node 22 or later and `npm ci --ignore-scripts` in this directory.

The source snapshots retain their original bytes and license headers. Angular binder
inputs come from angular/angular commit 48eac2320d66bca2b07d29f65b15636f4abadb50;
Material select comes from angular/components commit
809f927ad2837c71c62fea7c83dd4632a38c5f7f; the inline select template comes from
NG-ZORRO/ng-zorro-antd commit 23eab984ce098ee995818fe9d78a58a3d4a7a5d1.
The corresponding MIT licenses are in `corpus/LICENSES/`. Invented boundary inputs
and the deterministic nested generator use the repository license.
The frozen compiler options preserve whitespace uniformly; those options are recorded in
the manifest rather than inferred from each upstream test's default options. Parser diagnostics
are retained as measurements under that configuration, not claims that the upstream tests fail.

`node register.mjs` extracts literal values with TypeScript 5.5.4, retains upstream
test names, physical locations and selector-helper metadata, and records any
nonliteral candidate. The unrelated nonliteral `template` property in the select
implementation is inventoried but is not a component template. Acquisition and
registration are explicit preparation steps. Comparison never fetches or rewrites
the frozen manifest. New measurements retain the original manifest and denominator.

From the repository root, `node bench/angular-scope/baseline.mjs` measures the exact
original product base. `node bench/angular-scope/check.mjs --check-baseline` verifies
that frozen measurement. Original declaration identity and occurrence spans are
unrepresented; a suppressed read is never counted as an identity agreement.
The separate name/line production projection records its observable differences.

`node bench/angular-scope/check.mjs --check` runs the live pinned compiler, rebuilds the
test-only Rust trace, compares declaration identities and occurrence multiplicity, then
maps external, inline, member-present and member-absent wrappers through the production
binary. Shared-template ownership, physical lines and a warm map are checked separately.
The trace must carry the same build identity as the production fragment headers.
Results are written under `out/angular-scope/`. After provisioning, this command needs
no network. `--check-ci` validates the workflow, locked versions and dependency licenses,
then runs the same live comparison;
`--check-docs` checks the published baseline and scope rules. Contract rejection tests run
with `node --test bench/angular-scope/check.test.mjs`.

The structural-expression cohort is revision 2 in `corpus/structural-manifest.json` and
`corpus/structural.json`. It extends the same live oracle with 20 positive shorthand and explicit
`ng-template` cases, including same-name declarations, export identities, multiline reads,
attribute ordering, enclosing declarations and scope exit. The original 151-template manifest,
source hashes and baseline remain frozen. The combined digest binds both manifests; missing,
modified or refused positive cases fail `--check` and `--check-ci`. The named Rust integration test
`angular_expression_scope_ac_4_live_shared_check` invokes that same live check explicitly:

```sh
cargo test --test cli_angular_templates angular_expression_scope_ac_4_ -- --ignored
```

The refusal ledger lists individual inputs and regions by content digest, concrete internal
reason and the existing `unparsed-expression` diagnostic. Refused regions emit no occurrences
or member rows. Unmodeled defer triggers, ICU text and malformed/broader lexical forms stay
in the original denominator. A positive example for every owned visibility rule must bind;
refusing an entire supported rule is not successful comparison.

`node bench/angular-scope/mutate.mjs` copies the exact template module bytes and tests into
an isolated scratch crate under `out/`, verifies their hashes, and runs cargo-mutants without
the unrelated graph modules. Generated outcomes and failing-test logs remain under
`out/angular-scope-mutants/`. Focused deliberate mutations supplement any rule not broken by
generated mutations. Timeouts, unviable mutants and equivalent changes are recorded separately
and never counted as caught. `--check-mutations out/angular-scope-mutants` checks the rule proof.

The locked historical compiler has npm advisories for generated application rendering
sanitization. This process only parses and binds vendored text, produces JSON, runs
without install scripts, and never generates or renders application code. Updating
its version changes the oracle contract and requires a new measured baseline.

## Boundary evaluation

`node boundaries.mjs <candidate-binary>` measures exact UTF-8 interpolation expression spans and
accepted/refused outcomes over the complete registered union, preserving the frozen cohort.
The candidate binary accepts JSON lines with `id` and `source`, and returns `id` and a recursive
`grammar` node (`kind`, `start`, `end`, `error`, `missing`, `hasError`, `children`). Use
tree-sitter-angular-html 1.0.0 with tree-sitter 0.27.0. The report retains raw compiler property
targets, scanner analysis, diagnostics, source provenance and candidate ERROR/missing spans under
`out/angular-boundaries/`. Run `node --test boundaries.test.mjs` for the measurement contracts.

This is an evaluation entry point, not a conformance gate. It reports disagreements without
changing the refusal ledger. Whole-template candidate refusal is measured conservatively;
candidate binding identities and baseline-version filtering remain unrepresented. It cannot
authorize a parser switch or claim original TypeScript literal offsets from cooked-template
coordinates. Recovery and version groups stay separate from ordinary conformance counts.

Build `candidate.rs` as `src/main.rs` in an isolated Cargo package with `serde_json = "1"`,
`tree-sitter = "=0.27.0"` and `tree-sitter-angular-html = "=1.0.0"`. Retain its Cargo lock,
source hashes and build output with the report. A local archive extraction may replace the grammar
dependency path after verifying the published crate SHA256
`80484c7fc5254573baba43acf0a0f6e7b4b57db0facefa8deacfc20829c72c7a`.
The evaluator hashes the supplied executable; its version labels describe the required build,
and do not independently authenticate an arbitrary executable.

## Boundary delivery gates

`node bench/angular-scope/check.mjs --check-parser-selection` validates the frozen pre-correction
171-template observation at its recorded source/tree, recomputes every difference and count,
and reproduces the pinned live compiler results. Conformance disagrees on 13/161 scanner cases
and 19/161 candidate cases; mixed, recovery and version groups remain separate. The selected
current-scanner correction follows both the failed strict-improvement predicate and missing
candidate recovery/filter/binding evidence. `boundary-selection.json` retains the raw observations;
its content hash is pinned by the checker. Missing or malformed observations fail closed.

`--check-boundaries` runs the live shared binding/projection check, validates exact interpolation
UTF-8 spans, and maps occurrences, declaration targets and refusals into original escaped inline
source bytes and physical lines. It also verifies original literal coordinates against the
vendored TypeScript source snapshots and records their source hashes. Existing individually
listed scope refusals remain visible, rather than being counted as boundary agreements. The two
named damaged-quote cases are explicit recovery exceptions to Angular's whole-run Text result;
they retain one independently parsed `later` read and one bounded refusal. The frozen historical
baseline is unchanged; the current refusal ledger records the narrower recovered ranges.

`--check-versions` reports recognition/refusal for both parsers and checks the live scanner against
the single 18.2.10 baseline. The syntax milestones are @if/@for 17.0, @let 18.1, untagged template
literals 19.2, and exponentiation/`in` 20.0. These six probes do not claim whole-version support.
Multiple-version support requires evidence that one template form has different meanings or
binding targets in two versions. Run boundary contract tests with
`node --test bench/angular-scope/boundary-delivery.test.mjs`.

`corpus/recovery.json` adds twelve live compiler comparisons for markup between a damaged
interpolation and a later expression. `--check-boundaries` checks their declaration targets,
comment and raw-text suppression, conservative block refusal, refusal spans and escaped inline origins.
These supplemental recovery cases leave the frozen 171-template parser-selection report intact.
