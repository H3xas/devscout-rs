# Module resolution walk cases

Each subdirectory is a separate repository root. A package map there gives more than one target
for the active conditions. `expected.tsv` records TypeScript 5.9.3 `resolveModuleName` targets with
declaration files excluded. An unresolved row gives the resolver's stable reason.

Run `node bench/ts_resolution_truth.cjs <path-to-typescript.js> <case-directory>` from the
repository root to inspect TypeScript's target for one case.
