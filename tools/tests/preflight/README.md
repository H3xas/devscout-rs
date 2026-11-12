# Policy fixtures

The suite creates private temporary Git repositories and dependency-free Cargo packages. It
never runs the parent preflight inventory recursively. Each compiler side owns its target
directory. Real compiler cases use the same qualified toolchain as the policy command.

Run `sh tools/check-preflight-selftest.sh <selector>` with one of:

- `same-local-and-ci-contract`
- `inspection-error-fails`
- `diagnostic-substitution-rejected`
- `exception-policy-reviewed`
- `repair-is-valid`
- `no-forced-line-shuffling`

The six selectors cover inventory parity, checked input failures, source-owned diagnostic
matching, base-owned lint policy, permitted repairs, and advisory module length. Synthetic Cargo
records cover malformed streams, target separation, multiplicity and multi-primary spans. Real
compiler records cover warning replacement, line movement, duplicate module loads, a module over
800 lines and a cognitive-complexity violation followed by its behavioral refactor.

Process cases cover parallel scratch isolation, all three supported interruption signals on
either compiler side, and interruption during process creation. Source parser cases retain
comments, raw strings, lifetimes and meaningful documentation without treating position as
identity. Fixture explanations belong here; generated source carries no narrative headers.

Lint configuration cases refuse Clippy tool attributes and manually declared
`automatically_derived` or `doc(hidden)`, including inner attributes, module scope, nested
conditions and raw identifier spellings. Real compiler cases demonstrate that item, module and
conditional MSRV
attributes hide a new range warning, complexity attributes lift the retained limit, and hidden
documentation removes a missing-docs warning. The policy command refuses each form and passes
after removal.
