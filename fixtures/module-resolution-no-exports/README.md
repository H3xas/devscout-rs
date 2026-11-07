# Module resolution without an exports map

Each subdirectory is a separate repository root. The package `@probe/lib` declares no `exports`
map, so a subpath of it is joined under `node_modules`. TypeScript therefore reads a `.` or `..`
segment, an empty segment, a trailing separator and a backslash as part of one path. The path can
name a different workspace member.

`expected.tsv` records the TypeScript 5.9.3 `resolveModuleName` target of each row, with declaration
files excluded. A row where TypeScript resolves nothing gives the resolver's stable reason instead.
`controls.tsv` lists the shapes whose TypeScript answer depends on the installed `node_modules`
layout or on a package that is not a workspace member. It carries the TypeScript answer in its own
column.

- `workspace-*` holds the probe shapes in bundler, node10, node16 and nodenext. Under node16 a
  `.cts` importer gives CommonJS usage and a `.mts` importer gives ESM usage. The `.mts` rows write
  the `.js` form that gives a TypeScript target.
- `forms-*` holds one importer file for each import form.
- `nested-*` holds a nested workspace whose importer reaches a name that only an outer workspace
  declares.
- `dup-*` holds a landing name that two members declare.
- `outdir-*` holds a landed member with an `outDir` and a `rootDir`.

Run `node bench/ts_resolution_truth.cjs <path-to-typescript.js> <case-directory>` from the
repository root to inspect TypeScript's target for one case.
