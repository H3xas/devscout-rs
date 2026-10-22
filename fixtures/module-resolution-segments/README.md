# Module resolution segment cases

Each subdirectory is a separate repository root. The package `@probe/lib` in `packages/lib`
declares an `exports` or `imports` map. A `./` target or a pattern capture of that map holds a
`..`, `.` or `node_modules` path segment. `expected.tsv` records TypeScript 5.9.3 `resolveModuleName` targets
with declaration files excluded. An unresolved row gives the resolver's stable reason.

- `target-*` cases put the segment in a target as the manifest writes it: a subpath entry, a
  pattern entry, a root string and an `imports` entry. `self-dotdot` reaches the map through the
  package's own name.
- `capture-*` cases put the segment in the text that a `*` key captures. The target of
  `capture-unused` has no `*`, and its capture is checked all the same.
- `capture-root-*`, `imports-capture-*` and `self-capture-root*` cases start a capture with a
  root as TypeScript reads a path: `//` and the text through the next `/`, a drive such as `c:/`,
  or a URL such as `xy://../`. A segment inside that root is not checked. A segment after it is.
- `first-dotdot-*`, `array-dotdot` and `only-dotdot` give a refused target before a target that
  resolves, or no other target, so the walk goes on or reports `target-not-indexed`.
- `target-dotted-names` holds names with dots that are not a `.` or `..` segment. Both tools resolve
  them.
- A case name that ends in `-bundler`, `-node16` or `-nodenext` names its mode. Every other case
  names its mode in its `tsconfig.json`.

Run `node bench/ts_resolution_truth.cjs <path-to-typescript.js> <case-directory>` from the
repository root to inspect TypeScript's target for one case.
