# Language support matrix

Generated for devscout 0.11.1 from `support-matrix.json` by `tests/support_matrix.rs`. Regenerate with `BLESS=1 cargo test --test support_matrix`.

What devscout does for each language, as of this release. Every cell with a status other than Not supported names the test or fixture that proves it, and `cargo test` fails when a claim outruns its evidence. The machine-readable copy of this page is `support-matrix.json`, attached to each GitHub release.

## The data file

`schema_version` names the shape of `support-matrix.json`. It is independent of the release `version` beside it. This release writes schema version 2, which adds the required `supporting_inputs` collection.

The reader accepts schema version 2 only. It refuses any other version and never infers a missing field. A consumer that read version 1 must accept version 2 and the new collection before it selects this release. A file published with an earlier release keeps its own version and shape.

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

## Supporting inputs

devscout reads these formats beside the language columns. A counted file states that devscout processes the format. It does not state that the file reaches a component or contributes an edge.

| Input | Suffixes | Language context | Capability and limit |
| --- | --- | --- | --- |
| Angular templates | `.html` | TypeScript | [Angular template reads (`uses-member` from `.html`)](#row-angular-template-reads): ● Supported since 0.10 |
| XAML markup | `.xaml` | C# | [XAML markup names (`x:Class`, `x:Name`, `x:Bind`)](#row-xaml-markup): ◐ Partial since 0.2 (`x:Class`, every `x:Name` and a prefixed element's type reference; `x:Bind` names a member of the markup file's own class, and a runtime binding names no member.) |
| Resources | `.resw` `.resx` | C# | [Resource names from `.resw` and `.resx`](#row-resource-names): ◐ Partial since 0.2 (The `name` attribute of each `data` element only; no value, comment or file reference is read.) |

## Query commands

| Capability | C# | TypeScript | JavaScript | Rust |
| --- | --- | --- | --- | --- |
| <a id="row-find"></a>`find`: symbol and file-purpose search | ● Supported since 0.1 | ● Supported since 0.1 | ● Supported since 0.1 | ● Supported since 0.9 |
| <a id="row-refs"></a>`refs`: who references a symbol | ● Supported since 0.1 | ● Supported since 0.9 | ● Supported since 0.9 | ● Supported since 0.9 |
| <a id="row-read"></a>`read`: the declaration, its source and its referrers | ● Supported since 0.1 | ● Supported since 0.9 | ● Supported since 0.9 | ● Supported since 0.9 |
| <a id="row-impact"></a>`impact`: files a change can break | ● Supported since 0.1 | ● Supported since 0.9 | ● Supported since 0.9 | ● Supported since 0.9 |
| <a id="row-tests"></a>`tests`: test files that reach a symbol | ● Supported since 0.1 | ● Supported since 0.9 | ● Supported since 0.9 | ● Supported since 0.9 |

## Graph relationships

| Capability | C# | TypeScript | JavaScript | Rust |
| --- | --- | --- | --- | --- |
| <a id="row-inherits"></a>Inheritance (`inherits`) | ● Supported since 0.1 | ○ Not supported | ○ Not supported | – N/A |
| <a id="row-uses-type"></a>Type references (`uses-type`) | ● Supported since 0.1 | ○ Not supported | ○ Not supported | ● Supported since 0.9 |
| <a id="row-uses-member"></a>Member references (`uses-member`) | ● Supported since 0.1 (Precise edges, plus heuristic ext and guess edges; `--no-guess` drops only guess and keeps ext.) | ○ Not supported | ○ Not supported | ○ Not supported |
| <a id="row-implements"></a>Implementation and override edges (`implements`) | ● Supported since 0.6 | ○ Not supported | ○ Not supported | ● Supported since 0.9 |
| <a id="row-bus-hop"></a>Message-bus publish to handler (`bus-hop`) | ● Supported `candidate` since 0.8 (A possible route, not a verified one; `--no-bus` removes it.) | – N/A | – N/A | – N/A |
| <a id="row-transport"></a>Message-bus and transport configuration | ● Supported since 0.10 | – N/A | – N/A | – N/A |
| <a id="row-angular-template-reads"></a>Angular template reads (`uses-member` from `.html`) | – N/A | ● Supported since 0.10 | – N/A | – N/A |
| <a id="row-import"></a>Imports (`import`) | – N/A | ● Supported since 0.1 | ● Supported since 0.1 | ○ Not supported |
| <a id="row-call"></a>Calls (`call`) | – N/A (C# calls are recorded as member references.) | ● Supported since 0.2 | ● Supported since 0.2 | ● Supported since 0.9 |
| <a id="row-jsx-use"></a>JSX component usage (`jsx-use`) | – N/A | ● Supported since 0.2 | ● Supported since 0.2 | – N/A |
| <a id="row-dispatch"></a>Store dispatch (`dispatch`, `ofType`) | – N/A | ● Supported since 0.2 | ● Supported since 0.2 | – N/A |

## Project and build inputs

| Capability | C# | TypeScript | JavaScript | Rust |
| --- | --- | --- | --- | --- |
| <a id="row-csharp-project-model"></a>C# project model | ◐ Partial since 0.4 (`.csproj` ProjectReference, Directory.Build.props and test-project detection; no MSBuild evaluation and no `.sln`.) | – N/A | – N/A | – N/A |
| <a id="row-conditional-compilation"></a>C# conditional compilation | ◐ Partial since 0.4 (The no-build symbol model; no symbol is predefined and DefineConstants is not read.) | – N/A | – N/A | – N/A |
| <a id="row-typescript-module-resolution"></a>TypeScript module resolution | – N/A | ◐ Partial since 0.10 (tsconfig paths and baseUrl, package exports and imports, and workspace names; external dependencies stay outside the graph.) | – N/A | – N/A |
| <a id="row-javascript-module-resolution"></a>JavaScript module resolution | – N/A | – N/A | ◐ Partial since 0.9 (Relative imports resolve through every module suffix, and declared modes resolve workspace packages.) | – N/A |
| <a id="row-rust-cargo-targets"></a>Rust module tree and Cargo targets | – N/A | – N/A | – N/A | ◐ Partial since 0.9 (Module tree, path modules and Cargo targets; no macro expansion and no cfg evaluation.) |
| <a id="row-xaml-markup"></a>XAML markup names (`x:Class`, `x:Name`, `x:Bind`) | ◐ Partial since 0.2 (`x:Class`, every `x:Name` and a prefixed element's type reference; `x:Bind` names a member of the markup file's own class, and a runtime binding names no member.) | – N/A | – N/A | – N/A |
| <a id="row-resource-names"></a>Resource names from `.resw` and `.resx` | ◐ Partial since 0.2 (The `name` attribute of each `data` element only; no value, comment or file reference is read.) | – N/A | – N/A | – N/A |

## Optional layers

| Capability | C# | TypeScript | JavaScript | Rust |
| --- | --- | --- | --- | --- |
| <a id="row-compiler-facts"></a>Compiler-verified facts | ● Supported `opt-in` since 0.7 | – N/A | – N/A | – N/A |
| <a id="row-imported-edges"></a>Cross-repository edges | ● Supported `opt-in` since 0.6 | ● Supported `opt-in` since 0.6 | ● Supported `opt-in` since 0.6 | ● Supported `opt-in` since 0.9 |
| <a id="row-fact-export"></a>Whole-facts export | ● Supported since 0.10 | ● Supported since 0.10 | ● Supported since 0.10 | ● Supported since 0.10 |
| <a id="row-agent-hooks"></a>Agent read hooks | ● Supported | ● Supported | ● Supported | ● Supported |
| <a id="row-query-telemetry"></a>Query telemetry | ● Supported `opt-in` since 0.5 | ● Supported `opt-in` since 0.5 | ● Supported `opt-in` since 0.5 | ● Supported `opt-in` since 0.9 |
| <a id="row-semantic-audit"></a>Semantic audit | ● Supported `opt-in` since 0.4 | – N/A | – N/A | – N/A |
