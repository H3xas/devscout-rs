# TypeScript and JavaScript module resolution

`devscout map` extracts module names from source syntax, then resolves them using the importing
file's tsconfig and package configuration. A declared `moduleResolution` of `node` or `node10`,
`node16`, `nodenext`, or `bundler` selects the corresponding rules. When `moduleResolution` is
absent, `module: node16`, `node18` or `node20` selects node16, `nodenext` selects nodenext, and
`preserve` selects bundler. An explicit `classic` is reported as unsupported and uses the previous
resolution. A scope with no declared mode also keeps the previous resolution.

| Mode | Relative imports | Package entry points |
| --- | --- | --- |
| `node` / `node10` | Extensionless and directory index imports are allowed; emitted `.js` names can reach `.ts` or `.tsx` source. | Reads `main`, then a directory index. Ignores `exports` and `imports`. |
| `node16` | The importing file's CommonJS or ESM format matters. ESM requires an explicit extension and forbids directory imports; `.js`, `.mjs` and `.cjs` names can reach their TypeScript source extensions. | Reads `exports` and `#` `imports` under the selected `import` or `require`, `node`, `default` and custom conditions. |
| `nodenext` | Applies the same format-sensitive extension and directory rules as node16. | Reads conditional `exports` and `imports` for the usage mode. |
| `bundler` | Extensionless relative imports and directory indexes are allowed. | Reads conditional `exports` and `imports` without node16's ESM extension requirement. A map target never gains an invented extension. |

A relative, alias or package-entry name can end in `.ts`, `.tsx`, `.mts` or `.cts`. Such a name
tries these candidates on its stem, in this order. The written extension comes first, so an exact
file still wins.

| Written name | Candidates |
| --- | --- |
| `.ts` | `.ts`, `.tsx`, `.js`, `.jsx` |
| `.tsx` | `.tsx`, `.ts`, `.jsx`, `.js` |
| `.mts` | `.mts`, `.mjs` |
| `.cts` | `.cts`, `.cjs` |

The first indexed candidate wins. These rows hold in bundler, node10, node16 and nodenext, with
CommonJS and ESM usage. A candidate never crosses from the `.mts` and `.cts` family to the `.ts`
and `.tsx` family, or back. A declaration name is not a candidate, and a specifier that names a
declaration file reaches no file.

These lookups take the rows: a relative specifier, a `paths` target, a `baseUrl` target, and a
workspace member's subpath or `main`. A directory `main` takes them too. A package-map target
keeps the name that its manifest writes.

Format comes from `.mts`/`.mjs` (ESM), `.cts`/`.cjs` (CommonJS), or the nearest accepted
`package.json` `type` for `.ts`, `.tsx`, `.js` and `.jsx`. A static import and an export-from
take the format of the importing file. A `require()` is a CommonJS import, and a literal dynamic
`import()` is an ESM import.

A relative specifier can end in a `.` or `..` path segment, such as `.`, `./`, `..` or
`../../utils/.`. Such a specifier names a directory in every declared mode. In bundler and
node10, and for a CommonJS import under node16 or nodenext, it resolves only through that
directory: the `main` of its `package.json`, then its index. A same-named file beside the
directory, such as `utils.ts` beside `utils/`, does not answer it. An ESM import under node16 or
nodenext gets no edge for it. If the directory has a target in the index, the reason is
`directory-import-not-allowed`. Otherwise, the reason is `target-not-indexed`.

A node16 or nodenext ESM import that reaches no target takes the reason of the ESM refusal rule.
The rule probes the joined name as a CommonJS lookup does. A name that reaches an indexed file
gives `esm-extension-required`. A name that reaches an indexed directory gives
`directory-import-not-allowed`. Otherwise the reason is `target-not-indexed`. A dotted last
segment counts as an extension, so `./user.service` beside `user.service.ts` needs its extension.
A name with a module extension follows the same rule, so `./lib.js` beside a `lib.js` directory
gives `directory-import-not-allowed`.

An ESM import under node16 or nodenext reads a workspace package without `exports` by the ESM
rules. A `type: module` package reads its `main` by the extension that the manifest writes. A
`main` with a supported extension takes the candidates of the rules above, and it can use a
declared `outDir` mapping. A `main` with no extension, or one that names a directory, gets no extension
and no index. Another package reads its `main` by the CommonJS rules. An empty `main` counts as
absent. A `main` that names a declaration file in the index stops the lookup with
`declaration-only-target`. When the `main` has no target, the package root falls back to its
`index.js`, which can reach `index.ts`, `index.tsx` or `index.js`. A subpath such as
`pkg/src/helper` must write its extension, and it has no directory index. A subpath directory
with its own `package.json` follows the `main` of that file, by the rules of its own `type`. A
CommonJS import, bundler and node10 keep the package rules of the table.

A package's `exports` map can be a root target, a subpath map, a pattern or a nested condition
map. A present map that does not match blocks a directory fallback. `null` excludes a target. The
`types` condition, `types`/`typings` fields and the package `module` field do not produce an
implementation edge.

A map that gives several targets is walked in order. The matching conditions are `default` where
it occurs, `import` or `require` for the usage, `node` outside bundler scope, and each
`customConditions` entry. The `types` condition never matches. A nested condition object and an
array are walked depth first, so the order of keys and elements decides which target comes first.
The first target that resolves wins. A `null` value, a target that does not start with `./` and a
target that names no indexed file let the walk go on. A declaration file that the index holds
stops the walk with `declaration-only-target`. An `imports` target that names a workspace member
also stops the walk, with `target-not-indexed`. When no target resolves, the reason is the one of
the last `./` target that the walk tried.

A map target is the exact file name that the manifest writes. The resolver appends no extension to
it, in every declared mode. A target that ends in `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`,
`.mjs` or `.cjs` keeps the resolution above. An explicit TypeScript extension resolves the written
path. An explicit JavaScript extension can reach its TypeScript source or a declared `outDir`
mapping. A target with no extension, or with another final suffix, cannot use an appended
extension, a directory index or an `outDir` mapping. It matches only an index entry with the exact
name. Such a target gives no implementation edge and lets the walk continue to the next target.

## Written path separators

A package manifest or a tsconfig file can write `\` as a path separator. The resolver changes each
`\` to `/` before it joins that text, as TypeScript does. This rule covers a `./` target of an
`exports` or `imports` map and the text that a `*` capture puts into it. It also covers `main`,
the `paths` targets and `baseUrl` of a tsconfig, each `extends` value, `outDir` and `rootDir`.

A map target takes the `./` test as the manifest writes it. So `.\src\x.ts` is not a `./` target
and gives no edge.

A `paths` target follows one rule, as TypeScript does. A wildcard key with a capture that is not
empty puts the capture into the first `*` of the target. A target without `*`, an exact key and an
empty capture each use the target as written, so a `*` in it stays. So `@x/*` to `src/pre*` gives
`src/prefoo.ts` for `@x/foo`, `@x/*` to `src/impl` gives the directory `src/impl`, and `@x` to
`src/*` gives no file. The capture reads the replacement patterns of a JavaScript string replace:
`$$` gives `$`, `$&` gives `*`, ``$` `` gives the target text before the first `*`, and `$'` gives
the text after it. `$1`, `$<n>` and a lone `$` stay as written. Each target of an array takes the
shape of its own text. The targets are tried in order, and the first target that gives an indexed
file wins. `\` becomes `/` after the substitution and before the join. So a target
`packages\x\*` with a capture `y` reads as `packages/x/y`.

A `paths` or `baseUrl` target that reaches no file follows the same refusal rule under node16 or
nodenext ESM usage. The lookup keeps the first target whose CommonJS probe reaches an indexed
file or directory, in target order. That reason replaces a later `bare-package-outside-workspace`
answer. A later package step that resolves the specifier, or that gives another reason, keeps its
answer.

In a bundler scope whose module kind is CommonJS, an import declaration and an `export … from`
take the `require` condition. The module kind comes from the nearest `module` of the tsconfig
chain. When the chain sets no `module`, the nearest file that writes `target` decides: `es6`,
`es2015` or later gives ES2015, and `es3`, `es5`, a value that TypeScript does not take, or no
`target` gives CommonJS. A file's own extension decides before the module kind: `.mts` and `.mjs`
are ESM, and `.cts` and `.cjs` are CommonJS. An `import()` takes the `require` condition in the
same CommonJS cases. When the module kind is `none`, `amd`, `umd` or `system`, an `import()` also
takes `require`. In a node16, node18, node20, nodenext or preserve scope it keeps `import`.

An `imports` target that starts with `.\` or `..\` gets the relative lookup of the importing file
from the package directory. A target that is exactly `.` or `..` gets the same lookup. The four
forms are `.`, `..`, `.\` and `..\`. The lookup follows the rules of a relative import. An ESM
import in node16 or nodenext needs the file name with its extension and gets no directory index.
Other imports probe extensions and directory indexes. The lookup does no segment check, so the
edge can leave the package. A path that climbs above the repository root gives no edge. An
`imports` target that starts with `../`, `/`, `\` or a drive root gives no edge.

If a path segment after the leading `.` of a `./` target is `..`, `.` or `node_modules`, the
resolver refuses that target. The resolver checks the target as the manifest writes it, before it
puts in the text that a `*` key captured. It checks that captured text on its own against the same
three names, also for a target without `*`. The resolver reads that captured text as TypeScript
reads a path, so a root at its start is not checked. One root form is `//` and the text through
the next `/`, for example `//../` in `//../x`. A drive such as `c:/` and a URL such as `xy://../`
are roots too. Both `/` and `\` separate segments, and a name matches only exactly and with its
case. So `x.y.ts`, `..x.ts`, an empty segment and a percent-encoded form are not refused. A
refused target lets the walk go on, as a target that does not start with `./` does. It does not set
the reason, so a map whose only targets are refused reports `target-not-indexed`.

A workspace member that an import names by package name gets two passes. The first pass accepts
only a TypeScript-family file, named or reached by extension substitution: `.ts`, `.tsx`, `.mts`
or `.cts`. The second pass accepts a JavaScript-family file or a declared `outDir` mapping. An
`imports` lookup and a self-name lookup keep one pass over the manifest order.

The nearest enclosing npm or yarn `workspaces` declaration, or pnpm `packages` declaration, names
the repository's workspace members. `*`, `**` and `!` patterns select member directories.
Workspace packages can resolve by name and allowed subpath, after the mode's `paths` and `baseUrl`
rules. Duplicate member names remain unresolved. External dependencies stay external; devscout
does not index `node_modules` contents. A package target under its declared `outDir` maps to source
only when its tsconfig also declares `rootDir` or `composite`. The corresponding source wins over
a built output file. No sibling `src/` path is guessed when that mapping is absent.

A member that has no `exports` map, and any member in node10, reads its subpath as one path under
`node_modules`. The path starts at the package name and continues with the written subpath. Both
`/` and `\` separate segments. An empty segment and a `.` segment drop. A `..` segment removes the
segment before it, so the path can name a different member. A trailing `/` or `\` stays as a
directory mark. This join gives one of five answers:

- The path stays under the package name. The subpath is looked up in that member's directory.
- The path names another member. The resolver looks the remaining path up in that member's
  directory by the rules of a subpath. It does not read that member's `exports` map.
- The path names no member, or the name is empty. The import gives no edge, with
  `bare-package-outside-workspace`.
- Two or more members declare the name. The import gives no edge, with
  `ambiguous-workspace-name`.
- The path climbs above `node_modules`. The import gives no edge, with
  `subpath-above-node-modules`.

The lookup uses the nearest workspace of the importing file, so a `..` never reaches a member of
another workspace. A subpath with no `..` segment and no `\` keeps the written lookup.

A landed path that ends in a separator is a directory lookup. Outside ESM usage it reads the
directory's manifest `main`, then its `index`. An ESM import reads that `main` by ESM rules, with
no index. A `main` is read as an entry: its file first, then a directory of that name with its own
`main` or `index`. A manifest `main` that ends in a separator names a directory, so only that
directory's `index` answers it, and a same-named sibling file does not. A `main` that names a
declaration file in the index gives no edge, with `declaration-only-target`. When that declaration
is absent from the index, the lookup falls through to the `index`. A nested manifest in a
`type: module` package keeps the separator as a directory mark. An ES module has no directory
entry, so that lookup gives no edge.

A landed path with an empty remainder is the member root. Outside ESM usage it reads the `main` as
a file, then the `index` of the directory that `main` names. A `main` that ends in a separator
names a directory, so it reads that directory's `index` and no same-named sibling file answers it.
A manifest inside that directory is not read again. If that index is absent, it reads the member's
own `index`. An ESM import reads the `main` and that directory `index` only. It has no member
`index` fallback, so a member with no `main` gives no edge, with `target-not-indexed`. In a
`type: module` member, a `main` that ends in a separator names a directory, and an ES module has
no directory entry. The import gives no edge, with `directory-import-not-allowed`.

The extractor records an import statement, export-from statement, import-equals, a literal dynamic
`import()`, and `require('name')` only when that call directly initializes a variable in a top-level,
non-exported declaration. It records `export =` and namespace re-exports so their bindings can reach
the named module. `import * as ns` and `export * as ns` allow member lookup. A non-literal dynamic
import contributes a count but no edge. A bare or nested `require()`, `require.resolve`, a binding
through dynamic import, an ambient module name, and an anonymous default export have no module
binding here.

## Escaped string specifiers

A TypeScript or JavaScript string literal can hold an escape sequence. The extractor decodes the
text between the quotes of each string that it reads as a specifier, a path or a name. The value
is the one that TypeScript 5.9.3 gives.

These escapes decode:

- `\b`, `\f`, `\n`, `\r`, `\t`, `\v`, `\'`, `\"` and `\\`.
- `\xHH`, with exactly two hexadecimal digits.
- `\uHHHH`, with exactly four hexadecimal digits.
- `\u{…}`, for a code point up to U+10FFFF. A surrogate pair written as two `\uHHHH` escapes
  gives one character.
- A line continuation. A `\` before LF, CR, CR LF, U+2028 or U+2029 gives nothing.
- `\0`, which gives U+0000.
- A legacy octal escape, which gives its code unit. `\101` gives `A`.
- `\8` and `\9`, which give their digit.
- Any other character after a `\`, which gives itself. `\q` gives `q`.

In a template literal without `${}`, a raw CR LF or a raw CR becomes LF.

Three escape classes give no value, because TypeScript reports a syntax error for each one:

- A short hex escape such as `\x4`.
- A code point above U+10FFFF such as `\u{110000}`.
- A lone surrogate such as `\uD800`.

A string node that the grammar marks with a parse error gives no value too.

A refused value takes the answer that the reader gives today for a value that is not a literal. A
static import, a re-export, a `require` and an `import x = require` record no entry. An
`import(…)` counts as a non-literal dynamic import. A refused `templateUrl` records the
`TemplateUrlNonLiteral` gap. A name reader records no name. An import binding or a re-export name
with a refused name is left out. Its entry keeps its specifier and its other names. A refused
namespace name of `export * as "…" from` keeps the entry with no star, no names and no namespace.

These readers take the decoded value:

- `import … from` and `export … from`.
- `export * as … from`, and each re-export name.
- `require(…)` and `import x = require(…)`.
- A literal `import(…)`, and a template `import(…)` without `${}`.
- A `@Component` key, a component-class member name and a `templateUrl`.
- A CommonJS export object key.
- An import binding, and the default export clause.

The resolver reads a `\` in a decoded specifier as `/`, as TypeScript does. The rule holds at five
joins, in bundler, node10, node16 and nodenext scope:

- The declared relative join, the declared `baseUrl` join, and the declared no-exports subpath
  join.
- The relative and `baseUrl` joins of the legacy resolver.

So `require("./g\\h")` records `./g\h` and resolves to `g/h.ts`. A specifier without a `\` gives
the same path as before. A `paths` match follows the `paths` rule above, and this page adds no
other `paths` rule.

## Unresolved imports

For a declared-mode scope, `graph.json` appends `unresolved_imports` when a recorded import cannot
name an indexed implementation file. Each record has `from_file`, `from_line`, `target` (the source
specifier) and one `reason`. `stats.ts.unresolved_import_reasons` counts those reasons. These keys
are omitted when empty.

| Reason | Meaning |
| --- | --- |
| `bare-package-outside-workspace` | No workspace member or local alias names the package. This includes the name that a normalized subpath gives. |
| `esm-extension-required` | A node16/nodenext ESM import omits the required extension in a relative name, a `paths` or `baseUrl` target, a package `main` or a package subpath. |
| `directory-import-not-allowed` | A node16/nodenext ESM import names a directory. |
| `exports-subpath-not-matched` | A present `exports` map has no matching subpath. |
| `imports-specifier-not-matched` | The package's `imports` map has no matching `#` name. |
| `no-matching-condition` | A map entry has no target for the active conditions. |
| `build-output-without-source-mapping` | A named output has no declared mapping back to indexed source. |
| `declaration-only-target` | Resolution reaches a declaration file, which devscout does not index as implementation. |
| `target-not-indexed` | The selected implementation target is absent from the graph's indexed files. |
| `ambiguous-workspace-name` | More than one selected member declares the same package name. |
| `configuration-refused` | A configuration input needed for this import is malformed or uses an unsupported shape. |
| `subpath-above-node-modules` | A package subpath climbs above `node_modules`. Its target depends on the installed `node_modules` layout, which devscout does not read. |

`stats.ts` also appends `unsupported_mode_scopes`, `refused_config` (file and failing field), and
`non_literal_dynamic_import_count` when present. A refused manifest or workspace file contributes
no package facts; a refused module setting declares no mode for that config chain. A tsconfig that
does not parse contributes no option and is reported as refused. The fallback never probes a target
that contradicts a declared mode.

The next `map` resolves the graph again after you edit, add or remove one of these configuration
inputs. A query before that `map` reads `stale` and counts the file in `changedFiles`.

- A `tsconfig.json` in the directory of an indexed file or in one of its parent directories.
- The `tsconfig.json` and the `tsconfig.base.json` at the repository root.
- A file that a relative `extends` names, in a chain of at most four files. This includes a file
  that did not exist at the last `map`, and a file under `node_modules`.
- Each `package.json` and `pnpm-workspace.yaml` that the package walk reads. The walk runs only
  when a declared module mode needs package facts.

The resolver follows only an `extends` that is a relative string, such as
`"extends": "./tsconfig.base.json"`. It follows that path wherever it points in the repository,
and a path into `node_modules`, such as `"extends": "./node_modules/base/tsconfig.json"`, is
included. The file that the path names is an input. A path above the repository root ends the
chain, so the resolver does not read the file that it names, and that file is not an input. The
resolver reads no package `extends`, such as `@tsconfig/node18/tsconfig.json`, and no array
`extends`. These are not inputs, so a change to the files that they name is not seen. The package
walk reads no `package.json` and no `pnpm-workspace.yaml` under `node_modules`.

A query finds changed inputs through `git status`, and `git status` does not report a file that Git
ignores. So after an edit of an input that Git ignores, a query before the next `map` can read
`fresh`. An example is an `extends` target under `node_modules`, with a `node_modules/` line in
`.gitignore`. After such an edit, run `map` again. The `map` reads the file again and
resolves the graph from its new contents.

The resolver reads a configuration file that is a symbolic link, but it does not record that file
as an input. After an edit of the file that the link points to, the next `map` does not rebuild the
graph for that edit. It keeps the old resolution, and a query after it reads `fresh`. Use a regular
file or a relative `extends` in place of the link.

Type-level resolution, declaration files, JSON modules, project references, `rootDirs`,
`moduleSuffixes`, `jsconfig.json`, Yarn Plug'n'Play and `node_modules` internals are outside this
resolver. See [How names resolve](../explanation/resolution.md#typescript-imports) for the
graph/query boundary.

## Nested declarations and bounded references

JS/TS declarations in function and component bodies are indexed by default in 0.11.0.
Functions and generators, `const`/`let`/`var` and destructured bindings, local classes (including
abstract classes), interfaces, type aliases and enums retain their declaration kinds and spans.
Arrow/function-expression components and `useCallback` bindings supply named enclosing context;
anonymous callable and control-flow scopes preserve lexical visibility without inventing members.
This applies to `.ts`, `.mts`, `.cts`, `.tsx`, `.js`, `.jsx`, `.mjs` and `.cjs` using their grammars.

```tsx
function UploadStep() {
  const createInitialData = async (file: File) => file;
  const onDrop = async (file: File) => { await createInitialData(file); };
  return <Dropzone onDrop={onDrop} />;
}
```

`read UploadStep.createInitialData`, `read screen.tsx#UploadStep.createInitialData` and the
unambiguous `read screen.tsx#createInitialData` select the local declaration; `refs` accepts the
same selectors. The call inside `onDrop` contributes `call` to `UploadStep.createInitialData`;
the JSX attribute contributes `value-use` to `UploadStep.onDrop`. Repeated nested paths receive
source-order `-N` suffixes. Ambiguous shorthand lists canonical candidates; an exact canonical ID
selects one. Existing file-scope and IIFE IDs keep their meaning.

An admitted reference selects the nearest visible value binding. Parameters, catch/loop bindings,
later declarations, function-scoped `var`, imports and anonymous callable captures participate.
A shadowing non-definition or uncertain/recovered binding withholds the edge without fallback.
A parse error or missing syntax node makes the whole file uncertain: all lexical references in
that file are withheld, including those in otherwise valid functions. Fix the syntax and run `map`
again to restore references; an empty answer during an edit does not establish that a symbol is unused.
Type-only declarations remain readable without creating runtime dependencies. New class/object
member definitions and namespace/module-body declarations are outside this declaration coverage.

`value-use` admits a direct identifier in a JSX attribute, object property value or object
shorthand: `{onDrop}`, `{handler: onDrop}`, `{handler: ((onDrop))}` and
`<Dropzone onDrop={((onDrop))} />`. Parentheses preserve one identifier occurrence. Keys, methods,
binding patterns, arguments, other reads/writes, `obj.onDrop`, spreads, types, conditionals and
inline arrows supply no additional value-use. Independently admitted calls or JSX tags inside
those expressions keep their own kinds. This is a static dependency, without a runtime execution
claim. The identifier's own line and distinct same-line occurrences survive query and export.

JS/TS reference answers state `reference coverage: partial`, including empty resolved answers,
file-qualified misses and ambiguities. An empty resolved answer says
`no indexed references; this does not mean the symbol is unused.` and exits 3; a missing symbol
keeps the separate not-found/fallback contract. `read` retains its declaration success and qualifies
its reused reference tables. JSON uses `referenceCoverage: "partial"` and, when empty,
`referenceCoverageNote`; resolved empty `refs` uses `outcome: "zero-hit"` with `status: "resolved"`.
`--out` includes requested outbound rows when deciding emptiness. Coverage follows the target or
explicitly queried file in mixed-language repositories and candidate selections.

A normal `map` after upgrading rebuilds old source fragments and the derived graph, even for
unchanged source mtimes. The same build reuses its valid paired cache on the next unchanged map;
cache filename generations remain owned by release preparation.
