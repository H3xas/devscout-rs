# Module resolution escape cases

Each subdirectory is a separate repository root. Every specifier in these cases holds an escape. The text between the quotes decodes to the value the resolver uses. A backslash is written `\\` in the source, so the specifier in `expected.tsv` is the decoded text.

`expected.tsv` records TypeScript 5.9.3 `resolveModuleName` targets with declaration files excluded. An unresolved row gives the resolver's stable reason. The `\0` line and the lone surrogate line of `probe-*` are absent. A NUL byte makes Git read the file as binary, and a lone surrogate has no UTF-8 form. The end-to-end test asserts those two lines.

The `probe-*` cases hold each line of the escape probe. Each value that a cut at the first backslash names has a decoy file.

The `capture-*` cases pin an exact `imports` key, a capture through `./*`, and a refused capture with a `..` segment.

The `nox-*` cases pin the no-exports subpath join. The `rel-*` cases pin the relative forms and the climb. The `baseurl-*` cases pin the `baseUrl` join. The `climb-bundler` case holds the two spellings of one climb.

Run `node bench/ts_resolution_truth.cjs <path-to-typescript.js> <case-directory>` from the repository root to inspect TypeScript's target for one case.
