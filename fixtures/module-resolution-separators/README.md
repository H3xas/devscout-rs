# Module resolution separators cases

Each subdirectory is a separate repository root. Its package manifest or tsconfig writes `\` in
path text. `expected.tsv` records TypeScript 5.9.3 `resolveModuleName` targets with declaration
files excluded. An unresolved row gives the resolver's stable reason.

The cases pin the written-separator rule in bundler, node16, nodenext and node10.
`target-backslash`, `bs-conditions`, `bs-imports-leading-dot` and `r-extends-mode` run in
bundler, nodenext and node16. `bs-main` and `r-paths-suffix` run in all four modes. The other
cases run in bundler, or in node10 where the field only exists there.

Run `node bench/ts_resolution_truth.cjs <path-to-typescript.js> <case-directory>` from the
repository root to inspect TypeScript's target for one case.
