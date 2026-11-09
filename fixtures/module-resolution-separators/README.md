# Module resolution separators cases

Each subdirectory is a separate repository root. A manifest or tsconfig either writes `\` in its
path text or writes a forward-slash control. `expected.tsv` records TypeScript 5.9.3
`resolveModuleName` targets with declaration files excluded. An unresolved row gives the
resolver's stable reason.

The `paths-*` and `x-nostar-file-*` cases pin the four `paths` target shapes with `/` and `\`.
The `p-*` cases pin the replacement patterns of a capture. The `a-*` cases pin an array that
mixes the shapes. Each has a decoy file at the path of a plain-text substitution. `p-amp` has
only the decoy, because its target name holds `*`. The `-bs-` and `-fwd-` suffixes name the
separator spelling each case writes.

The `m-*` cases pin the bundler condition rule. These cases write no path separator and select
their condition from the module kind, the file format, an `export … from` form or an `extends`
chain. `m-none`, `m-t-es5` and `m-t-bogus` take the
`require` condition from a CommonJS module kind, and `m-t-es2015` takes `import`.
`m-mod-commonjs-t-esnext` takes `require` from `module`. `m-ext-null` and `m-ext-module` take it
through an `extends` chain. `m-mts` takes `import` from the file format, and `m-export` takes
`require` for an `export … from`.

The cases pin the written-separator rule in bundler, node16, nodenext and node10.
`target-backslash`, `bs-conditions`, `bs-imports-leading-dot` and `r-extends-mode` run in
bundler, nodenext and node16. `bs-main` and `r-paths-suffix` run in all four modes. The other
cases run in bundler, or in node10 where the field only exists there.

Run `node bench/ts_resolution_truth.cjs <path-to-typescript.js> <case-directory>` from the
repository root to inspect TypeScript's target for one case.
