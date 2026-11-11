# Workspace member exports subpaths

Each directory is a separate repository. `expected.tsv` records TypeScript 5.9.3
resolution targets with declaration files excluded; unresolved rows also pin the
resolver’s diagnostic token. The CLI check requires an unresolved row to have no
import edge, including edges to the same-named files outside `src`.

- `rooted-rest` and `rooted-dot-rest` keep extra leading separators out of `./*` exports.
- `scoped-exports-backslash` and `unscoped-exports-backslash` cover roots, normal subpaths,
  leading backslashes and interior backslashes. Source string literals double each
  backslash so the decoded specifier contains one backslash.
- `workspace-capture`, `self-capture`, `imports-capture` and `self-rooted-rest` preserve
  repeated separators and dot segments in the existing map captures and self-name lookup.
- `scoped-no-exports`, `unscoped-no-exports` and the `node10` cases retain their separate
  package landing rules. `nodenext` uses ESM; `node16` uses CommonJS here.

Inspect a case with `node bench/ts_resolution_truth.cjs <typescript.js> <case-directory>`.
