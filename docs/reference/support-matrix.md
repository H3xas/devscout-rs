# Language support matrix

Generated for devscout 0.10.0 from `support-matrix.json` by `tests/support_matrix.rs`. Regenerate with `BLESS=1 cargo test --test support_matrix`.

What devscout does for each language, as of this release. Every cell with a status other than Not supported names the test or fixture that proves it, and `cargo test` fails when a claim outruns its evidence. The machine-readable copy of this page is `support-matrix.json`, attached to each GitHub release.

## Levels

A level is a promise with a measurable entry bar.

| Level | Entry bar | Promise |
| --- | --- | --- |
| **Stable** | All five query commands answer from this language's own edges; a construct catalogue page exists at `docs/reference/<name>-constructs.md`; and a cited result shows precise-tier precision of at least 0.98 on a public pinned corpus. | A change to answer content is stated in the release notes, as the [stability policy](stability.md) requires. |
| **Preview** | The language is indexed and graphed, `find` is Supported, and every relationship cell that is Supported or Partial for it names a test. | Output may change in any minor release. |
| **Experimental** | The language is behind a flag that the generated CLI reference documents. | The language may change or be removed in any release. |

## Legend

| Mark | Status | Meaning |
| --- | --- | --- |
| ● | Supported | On by default, and a test asserts it. |
| ◐ | Partial | Works for the shapes the note names; the rest are listed gaps. |
| ○ | Not supported | No output for this capability. |
| – | N/A | The concept does not exist in this language. |

Modifiers: `candidate`: Rows are possible routes, not verified ones, and a flag removes them; `opt-in`: Needs an explicit step before it runs; `NEW`: The status changed after the previous release.

## Languages

| Language | Suffixes | Level |
| --- | --- | --- |
| C# | `.cs` | Stable |
| TypeScript | `.ts` `.tsx` `.mts` `.cts` | Preview |
| JavaScript | `.js` `.jsx` `.mjs` `.cjs` | Preview |
| Rust | `.rs` | Preview |

## Query commands

| Capability | C# | TypeScript | JavaScript | Rust |
| --- | --- | --- | --- | --- |
| `find`: symbol and file-purpose search | ● Supported since 0.1 | ● Supported since 0.1 | ● Supported since 0.1 | ● Supported since 0.9 |
| `refs`: who references a symbol | ● Supported since 0.1 | ● Supported since 0.9 | ● Supported since 0.9 | ● Supported since 0.9 |
| `read`: the declaration, its source and its referrers | ● Supported since 0.1 | ● Supported since 0.9 | ● Supported since 0.9 | ● Supported since 0.9 |
| `impact`: files a change can break | ● Supported since 0.1 | ● Supported since 0.9 | ● Supported since 0.9 | ● Supported since 0.9 |
| `tests`: test files that reach a symbol | ● Supported since 0.1 | ● Supported since 0.9 | ● Supported since 0.9 | ● Supported since 0.9 |

## Graph relationships

| Capability | C# | TypeScript | JavaScript | Rust |
| --- | --- | --- | --- | --- |
| Inheritance (`inherits`) | ● Supported since 0.1 | ○ Not supported | ○ Not supported | – N/A |
| Type references (`uses-type`) | ● Supported since 0.1 | ○ Not supported | ○ Not supported | ● Supported since 0.9 |
| Member references (`uses-member`) | ● Supported since 0.1 (Precise edges, plus heuristic ext and guess edges that `--no-guess` removes.) | ○ Not supported | ○ Not supported | ○ Not supported |
| Implementation and override edges (`implements`) | ● Supported since 0.6 | ○ Not supported | ○ Not supported | ● Supported since 0.9 |
| Message-bus publish to handler (`bus-hop`) | ● Supported `candidate` since 0.8 (A possible route, not a verified one; `--no-bus` removes it.) | – N/A | – N/A | – N/A |
| Message-bus and transport configuration | ● Supported since 0.10 | – N/A | – N/A | – N/A |
| Angular template reads (`uses-member` from `.html`) | – N/A | ● Supported since 0.10 | – N/A | – N/A |
| Imports (`import`) | – N/A | ● Supported since 0.1 | ● Supported since 0.1 | ○ Not supported |
| Calls (`call`) | – N/A (C# calls are recorded as member references.) | ● Supported since 0.2 | ● Supported since 0.2 | ● Supported since 0.9 |
| JSX component usage (`jsx-use`) | – N/A | ● Supported since 0.2 | ● Supported since 0.2 | – N/A |
| Store dispatch (`dispatch`, `ofType`) | – N/A | ● Supported since 0.2 | ● Supported since 0.2 | – N/A |

## Project and build inputs

| Capability | C# | TypeScript | JavaScript | Rust |
| --- | --- | --- | --- | --- |
| C# project model | ◐ Partial since 0.4 (`.csproj` ProjectReference, Directory.Build.props and test-project detection; no MSBuild evaluation and no `.sln`.) | – N/A | – N/A | – N/A |
| C# conditional compilation | ◐ Partial since 0.4 (The no-build symbol model; no symbol is predefined and DefineConstants is not read.) | – N/A | – N/A | – N/A |
| TypeScript module resolution | – N/A | ◐ Partial since 0.10 (tsconfig paths and baseUrl, package exports and imports, and workspace names; external dependencies stay outside the graph.) | – N/A | – N/A |
| JavaScript module resolution | – N/A | – N/A | ◐ Partial since 0.10 (Relative imports resolve through every module suffix, and declared modes resolve workspace packages.) | – N/A |
| Rust module tree and Cargo targets | – N/A | – N/A | – N/A | ◐ Partial since 0.9 (Module tree, path modules and Cargo targets; no macro expansion and no cfg evaluation.) |

## Optional layers

| Capability | C# | TypeScript | JavaScript | Rust |
| --- | --- | --- | --- | --- |
| Compiler-verified facts | ● Supported `opt-in` since 0.8 | – N/A | – N/A | – N/A |
| Cross-repository edges | ● Supported `opt-in` since 0.6 | ● Supported `opt-in` since 0.6 | ● Supported `opt-in` since 0.6 | ● Supported `opt-in` since 0.9 |
| Whole-facts export | ● Supported since 0.10 | ● Supported since 0.10 | ● Supported since 0.10 | ● Supported since 0.10 |
| Agent read hooks | ● Supported | ● Supported | ● Supported | ● Supported |
| Query telemetry | ● Supported `opt-in` since 0.7 | ● Supported `opt-in` since 0.7 | ● Supported `opt-in` since 0.7 | ● Supported `opt-in` since 0.9 |
| Semantic audit | ● Supported `opt-in` since 0.5 | – N/A | – N/A | – N/A |
