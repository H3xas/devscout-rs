# TypeScript reference parity — 2026-10-11

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](../contact.md).

> **Single run.** One repetition per cell. Recall and precision here are counts over a fixed, sealed
> truth set and do not vary between repetitions of the same binaries, but setup times are one
> measurement each.

**Question.** Do `devscout refs`, `tests` and `impact` answer for TypeScript symbols, before and
after the change that makes them read the TypeScript edge kinds, and how does a TypeScript-capable
peer answer the same questions on the same corpus? The seed rule, truth, adjudication, metrics,
gate, arms, isolation rules and predictions are fixed in
[`bench/truth/typescript/preregistration.md`](../../../bench/truth/typescript/preregistration.md).

## Gate

**Gate verdict (`devscout-head`): missed.**

| Check | Threshold | `devscout-head` | Result |
| --- | --- | --- | --- |
| pooled `refs` recall | ≥ 0.9 | **15/23 (0.652)** | **missed** |
| pooled `tests` recall | ≥ 0.9 | **3/9 (0.333)** | **missed** |
| depth-1 `impact` precision, `packages/nx/src/command-line/release/utils/release-graph.ts` | ≥ 0.5 | 1.000 (15/15) | met |
| depth-1 `impact` precision, `packages/nx/src/project-graph/nx-deps-cache.ts` | ≥ 0.5 | 1.000 (6/6) | met |
| depth-1 `impact` precision, diff list | ≥ 0.5 | 1.000 (9/9) | met |

## Environment

```
Corpus          nrwl/nx 1ce5e91f5ec13cf8812f3e67e1fae33079336876 (MIT), bench/corpus.lock [typescript]
devscout-base   built from 8a37ab872e9f75e5c70e33a1d049cd8470cdf8d3, cargo build --release --locked
devscout-head   built from 54979f47917dde3cfb393195ffc0ffd4427d11f7, cargo build --release --locked
crg             code-review-graph 2.3.7 from PyPI, bench/peers/code-review-graph/requirements.txt
Reps            1 per cell
```

Setup cost, information only:

| Arm | Setup step | Exit | Wall time (s) |
| --- | --- | --- | --- |
| `devscout-base` | `init` | 0 | 4.2 |
| `devscout-head` | `init` | 0 | 6.5 |
| `crg` | `build` | 0 | 70.5 |
| `crg` | `status` | 0 | 1.1 |

## Arms and invocations

The runner ([`bench/ts-parity.sh`](../../../bench/ts-parity.sh)) expands the hashed templates in [`bench/truth/typescript/templates.tsv`](../../../bench/truth/typescript/templates.tsv):

| Arm | Task | Target | Template |
| --- | --- | --- | --- |
| `devscout-base` | `setup` | setup | `{bin} init --no-hooks` |
| `devscout-base` | `refs` | seed | `{bin} refs {seed} --all --json` |
| `devscout-base` | `tests` | seed | `{bin} tests {seed} --json` |
| `devscout-base` | `impact` | file | `{bin} impact {file} --hops 1 --json` |
| `devscout-base` | `impact-default` | file | `{bin} impact {file} --json` |
| `devscout-head` | `setup` | setup | `{bin} init --no-hooks` |
| `devscout-head` | `refs` | seed | `{bin} refs {seed} --all --json` |
| `devscout-head` | `tests` | seed | `{bin} tests {seed} --json` |
| `devscout-head` | `impact` | file | `{bin} impact {file} --hops 1 --json` |
| `devscout-head` | `impact-default` | file | `{bin} impact {file} --json` |
| `crg` | `setup` | setup | `{bin} build --repo {corpus}` |
| `crg` | `status` | setup | `{bin} status --repo {corpus} --json` |
| `crg` | `refs` | seed | `{bin} query callers_of {seed} --repo {corpus}` |
| `crg` | `refs` | seed | `{bin} query inheritors_of {seed} --repo {corpus}` |
| `crg` | `refs-importers` | seed | `{bin} query importers_of {seed} --repo {corpus}` |
| `crg` | `tests` | seed | `{bin} query tests_for {seed} --repo {corpus}` |
| `crg` | `impact` | files | `{bin} impact --files {files} --depth 1 --repo {corpus}` |
| `crg` | `impact-default` | files | `{bin} impact --files {files} --repo {corpus}` |

Every stored invocation, by exit code and payload status:

| Arm | Task | Invocations | Exit codes | Payload statuses |
| --- | --- | --- | --- | --- |
| `devscout-base` | `impact` | 5 | 3 ×5 | resolved ×5 |
| `devscout-base` | `impact-default` | 5 | 3 ×5 | resolved ×5 |
| `devscout-base` | `refs` | 5 | 0 ×5 | resolved ×5 |
| `devscout-base` | `setup` | 1 | 0 ×1 | n/a |
| `devscout-base` | `tests` | 5 | 0 ×5 | resolved ×5 |
| `devscout-head` | `impact` | 5 | 0 ×5 | resolved ×5 |
| `devscout-head` | `impact-default` | 5 | 0 ×5 | resolved ×5 |
| `devscout-head` | `refs` | 5 | 0 ×5 | resolved ×5 |
| `devscout-head` | `setup` | 1 | 0 ×1 | n/a |
| `devscout-head` | `tests` | 5 | 0 ×5 | resolved ×5 |
| `crg` | `impact` | 3 | 0 ×3 | ok ×3 |
| `crg` | `impact-default` | 3 | 0 ×3 | ok ×3 |
| `crg` | `refs` | 10 | 0 ×10 | not_found ×2, ok ×8 |
| `crg` | `refs-importers` | 5 | 0 ×5 | not_found ×1, ok ×4 |
| `crg` | `setup` | 1 | 0 ×1 | n/a |
| `crg` | `status` | 1 | 0 ×1 | n/a |
| `crg` | `tests` | 5 | 0 ×5 | not_found ×1, ok ×4 |

## Seeds

| Slot | Seed | Declared in |
| --- | --- | --- |
| 1 | `ReleaseGraph` (class) | `packages/nx/src/command-line/release/utils/release-graph.ts` |
| 2 | `getReactDependenciesVersionsToInstall` (function) | `packages/react/src/utils/version-utils.ts` |
| 3 | `checkFilesMatchingPatternExist` (function) | `e2e/utils/file-utils.ts` |
| 4 | `FileMapCache` (interface) | `packages/nx/src/project-graph/nx-deps-cache.ts` |
| 5 | `Not` (const) | `nx-dev/feature-package-schema-viewer/src/lib/types/type.tsx` |

| Impact target | Files |
| --- | --- |
| `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/command-line/release/utils/release-graph.ts` |
| `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/project-graph/nx-deps-cache.ts` |
| diff list | `e2e/utils/file-utils.ts`<br>`nx-dev/feature-package-schema-viewer/src/lib/types/type.tsx`<br>`packages/react/src/utils/version-utils.ts` |

## `refs` recall

Against the sealed truth:

| Seed | Truth files | `devscout-base` | `devscout-head` | `crg` |
| --- | --- | --- | --- | --- |
| `ReleaseGraph` | 8 | 0/8 (0.000) | 8/8 (1.000) | 0/8 (0.000) |
| `getReactDependenciesVersionsToInstall` | 6 | 0/6 (0.000) | 4/6 (0.667) | 6/6 (1.000) |
| `checkFilesMatchingPatternExist` | 5 | 0/5 (0.000) | 0/5 (0.000) | 5/5 (1.000) |
| `FileMapCache` | 4 | 0/4 (0.000) | 3/4 (0.750) | 0/4 (0.000) |
| `Not` | 0 | 0/0 (n/a) | 0/0 (n/a) | 0/0 (n/a) |
| **pooled** | 23 | **0/23 (0.000)** | **15/23 (0.652)** | **11/23 (0.478)** |

Against the raw ripgrep truth:

| Seed | Truth files | `devscout-base` | `devscout-head` | `crg` |
| --- | --- | --- | --- | --- |
| `ReleaseGraph` | 9 | 0/9 (0.000) | 8/9 (0.889) | 0/9 (0.000) |
| `getReactDependenciesVersionsToInstall` | 6 | 0/6 (0.000) | 4/6 (0.667) | 6/6 (1.000) |
| `checkFilesMatchingPatternExist` | 5 | 0/5 (0.000) | 0/5 (0.000) | 5/5 (1.000) |
| `FileMapCache` | 4 | 0/4 (0.000) | 3/4 (0.750) | 0/4 (0.000) |
| `Not` | 35 | 0/35 (0.000) | 0/35 (0.000) | 0/35 (0.000) |
| **pooled** | 59 | **0/59 (0.000)** | **15/59 (0.254)** | **11/59 (0.186)** |

Refs widened by file importers (`importers_of` on the same target), information only:

| Arm | Truth | Pooled recall |
| --- | --- | --- |
| `crg` | sealed | **19/23 (0.826)** |
| `crg` | raw | **20/59 (0.339)** |

## `tests` recall

Against the sealed truth:

| Seed | Truth files | `devscout-base` | `devscout-head` | `crg` |
| --- | --- | --- | --- | --- |
| `ReleaseGraph` | 1 | 0/1 (0.000) | 1/1 (1.000) | 1/1 (1.000) |
| `getReactDependenciesVersionsToInstall` | 1 | 0/1 (0.000) | 1/1 (1.000) | 1/1 (1.000) |
| `checkFilesMatchingPatternExist` | 5 | 0/5 (0.000) | 0/5 (0.000) | 0/5 (0.000) |
| `FileMapCache` | 2 | 0/2 (0.000) | 1/2 (0.500) | 0/2 (0.000) |
| `Not` | 0 | 0/0 (n/a) | 0/0 (n/a) | 0/0 (n/a) |
| **pooled** | 9 | **0/9 (0.000)** | **3/9 (0.333)** | **2/9 (0.222)** |

Against the raw ripgrep truth:

| Seed | Truth files | `devscout-base` | `devscout-head` | `crg` |
| --- | --- | --- | --- | --- |
| `ReleaseGraph` | 2 | 0/2 (0.000) | 1/2 (0.500) | 2/2 (1.000) |
| `getReactDependenciesVersionsToInstall` | 1 | 0/1 (0.000) | 1/1 (1.000) | 1/1 (1.000) |
| `checkFilesMatchingPatternExist` | 5 | 0/5 (0.000) | 0/5 (0.000) | 0/5 (0.000) |
| `FileMapCache` | 2 | 0/2 (0.000) | 1/2 (0.500) | 0/2 (0.000) |
| `Not` | 5 | 0/5 (0.000) | 0/5 (0.000) | 0/5 (0.000) |
| **pooled** | 15 | **0/15 (0.000)** | **3/15 (0.200)** | **3/15 (0.200)** |

## `impact` precision at depth 1

Precision (correct/rows), depth 1, against the sealed truth:

| Target | Truth files | `devscout-base` | `devscout-head` | `crg` |
| --- | --- | --- | --- | --- |
| `packages/nx/src/command-line/release/utils/release-graph.ts` | 16 | n/a (no rows) | 1.000 (15/15) | 0.577 (15/26) |
| `packages/nx/src/project-graph/nx-deps-cache.ts` | 11 | n/a (no rows) | 1.000 (6/6) | 0.375 (6/16) |
| diff list | 946 | n/a (no rows) | 1.000 (9/9) | 0.692 (9/13) |

Precision (correct/rows), depth 1, against the raw truth:

| Target | Truth files | `devscout-base` | `devscout-head` | `crg` |
| --- | --- | --- | --- | --- |
| `packages/nx/src/command-line/release/utils/release-graph.ts` | 16 | n/a (no rows) | 1.000 (15/15) | 0.577 (15/26) |
| `packages/nx/src/project-graph/nx-deps-cache.ts` | 16 | n/a (no rows) | 1.000 (6/6) | 0.375 (6/16) |
| diff list | 1159 | n/a (no rows) | 1.000 (9/9) | 0.692 (9/13) |

Answer totals, depth 1: what each tool reports, returns and leaves out, summed over the answer's calls:

| Arm | Target | Calls | Unit | Reported | Returned | Omitted | Truncated |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `devscout-base` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 1 | files | 0 | 0 | 0 | no |
| `devscout-base` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 1 | files | 0 | 0 | 0 | no |
| `devscout-base` | diff list | 3 | files | 0 | 0 | 0 | no |
| `devscout-head` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 1 | files | 15 | 15 | 0 | no |
| `devscout-head` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 1 | files | 6 | 6 | 0 | no |
| `devscout-head` | diff list | 3 | files | 9 | 9 | 0 | no |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 1 | nodes | 67 | 67 | 0 | no |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 1 | nodes | 45 | 45 | 0 | no |
| `crg` | diff list | 1 | nodes | 38 | 38 | 0 | no |

Rows outside the `.ts`/`.tsx` universe, depth 1, listed apart and not counted:

| Arm | Target | Files |
| --- | --- | --- |
| `devscout-base` | `packages/nx/src/command-line/release/utils/release-graph.ts` | none |
| `devscout-base` | `packages/nx/src/project-graph/nx-deps-cache.ts` | none |
| `devscout-base` | diff list | none |
| `devscout-head` | `packages/nx/src/command-line/release/utils/release-graph.ts` | none |
| `devscout-head` | `packages/nx/src/project-graph/nx-deps-cache.ts` | none |
| `devscout-head` | diff list | none |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | none |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | none |
| `crg` | diff list | none |

Recall against the sealed truth, depth 1, information only:

| Arm | Target | Recall (correct/truth) |
| --- | --- | --- |
| `devscout-base` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 0/16 (0.000) |
| `devscout-base` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 0/11 (0.000) |
| `devscout-base` | diff list | 0/946 (0.000) |
| `devscout-head` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 15/16 (0.938) |
| `devscout-head` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 6/11 (0.545) |
| `devscout-head` | diff list | 9/946 (0.009) |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 15/16 (0.938) |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 6/11 (0.545) |
| `crg` | diff list | 9/946 (0.009) |

Precision (correct/rows), default depth, information only, against the sealed truth:

| Target | Truth files | `devscout-base` | `devscout-head` | `crg` |
| --- | --- | --- | --- | --- |
| `packages/nx/src/command-line/release/utils/release-graph.ts` | 16 | n/a (no rows) | 0.484 (15/31) | 0.041 (8/195) |
| `packages/nx/src/project-graph/nx-deps-cache.ts` | 11 | n/a (no rows) | 0.273 (6/22) | 0.033 (6/182) |
| diff list | 946 | n/a (no rows) | 0.750 (12/16) | 0.733 (118/161) |

Answer totals, default depth, information only: what each tool reports, returns and leaves out, summed over the answer's calls:

| Arm | Target | Calls | Unit | Reported | Returned | Omitted | Truncated |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `devscout-base` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 1 | files | 0 | 0 | 0 | no |
| `devscout-base` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 1 | files | 0 | 0 | 0 | no |
| `devscout-base` | diff list | 3 | files | 0 | 0 | 0 | no |
| `devscout-head` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 1 | files | 31 | 31 | 0 | no |
| `devscout-head` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 1 | files | 22 | 22 | 0 | no |
| `devscout-head` | diff list | 3 | files | 16 | 16 | 0 | no |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 1 | nodes | 5486 | 500 | 4986 | yes |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 1 | nodes | 6382 | 500 | 5882 | yes |
| `crg` | diff list | 1 | nodes | 8329 | 500 | 7829 | yes |

Rows outside the `.ts`/`.tsx` universe, default depth, information only, listed apart and not counted:

| Arm | Target | Files |
| --- | --- | --- |
| `devscout-base` | `packages/nx/src/command-line/release/utils/release-graph.ts` | none |
| `devscout-base` | `packages/nx/src/project-graph/nx-deps-cache.ts` | none |
| `devscout-base` | diff list | none |
| `devscout-head` | `packages/nx/src/command-line/release/utils/release-graph.ts` | none |
| `devscout-head` | `packages/nx/src/project-graph/nx-deps-cache.ts` | none |
| `devscout-head` | diff list | none |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `astro-docs/markdoc.config.mjs`<br>`astro-docs/public/global-scripts.js`<br>`astro-docs/src/components/CopyPageButton.astro`<br>`astro-docs/src/components/layout/Breadcrumbs.astro`<br>`astro-docs/src/components/layout/Header.astro`<br>`astro-docs/src/components/layout/Sidebar.astro`<br>`astro-docs/src/components/layout/SidebarSublist.astro`<br>`astro-docs/src/components/layout/TableOfContents.astro`<br>`astro-docs/src/components/layout/sidebar-tabs/TabbedSidebar.astro`<br>`astro-docs/src/components/markdoc/IndexPageCards.astro`<br>`astro-docs/src/components/markdoc/LlmCopyPrompt.astro`<br>`astro-docs/src/components/markdoc/SidebarGroupCards.astro`<br>`astro-docs/src/pages/plugin-registry.astro`<br>`astro-docs/src/pages/reference/nx/[...slug].astro`<br>`astro-docs/src/pages/reference/plugin/[...slug].astro`<br>`astro-docs/src/pages/reference/web/[...slug].astro`<br>`astro-docs/src/pages/reference/workspace/[...slug].astro`<br>`astro-docs/src/pages/technologies/[...slug].astro`<br>`e2e/nx/src/__fixtures__/remote-cache.js`<br>`gradlew` |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `astro-docs/astro.config.mjs`<br>`astro-docs/markdoc.config.mjs`<br>`astro-docs/public/global-scripts.js`<br>`astro-docs/src/components/CopyPageButton.astro`<br>`astro-docs/src/components/layout/Breadcrumbs.astro`<br>`astro-docs/src/components/layout/Header.astro`<br>`astro-docs/src/components/layout/Sidebar.astro`<br>`astro-docs/src/components/layout/SidebarSublist.astro`<br>`astro-docs/src/components/layout/TableOfContents.astro`<br>`astro-docs/src/components/layout/sidebar-tabs/TabbedSidebar.astro`<br>`astro-docs/src/components/markdoc/IndexPageCards.astro`<br>`astro-docs/src/components/markdoc/LlmCopyPrompt.astro`<br>`astro-docs/src/components/markdoc/SidebarGroupCards.astro`<br>`astro-docs/src/pages/plugin-registry.astro`<br>`astro-docs/src/pages/reference/nx/[...slug].astro`<br>`astro-docs/src/pages/reference/plugin/[...slug].astro`<br>`astro-docs/src/pages/reference/web/[...slug].astro`<br>`astro-docs/src/pages/reference/workspace/[...slug].astro`<br>`astro-docs/src/pages/technologies/[...slug].astro`<br>`astro-docs/src/pages/webinar.astro`<br>`examples/angular-rspack/csr-css-assets/src/api.mjs`<br>`examples/angular-rspack/csr-css/src/api.mjs`<br>`examples/angular-rspack/zoneless-csr-css/src/api.mjs` |
| `crg` | diff list | `astro-docs/astro.config.mjs`<br>`astro-docs/markdoc.config.mjs`<br>`astro-docs/public/global-scripts.js`<br>`astro-docs/src/components/CopyPageButton.astro`<br>`astro-docs/src/components/layout/Breadcrumbs.astro`<br>`astro-docs/src/components/layout/Header.astro`<br>`astro-docs/src/components/layout/Sidebar.astro`<br>`astro-docs/src/components/layout/SidebarSublist.astro`<br>`astro-docs/src/components/layout/TableOfContents.astro`<br>`astro-docs/src/components/layout/sidebar-tabs/TabbedSidebar.astro`<br>`astro-docs/src/components/markdoc/IndexPageCards.astro`<br>`astro-docs/src/components/markdoc/LlmCopyPrompt.astro`<br>`astro-docs/src/components/markdoc/SidebarGroupCards.astro`<br>`astro-docs/src/pages/plugin-registry.astro`<br>`astro-docs/src/pages/reference/nx/[...slug].astro`<br>`astro-docs/src/pages/reference/plugin/[...slug].astro`<br>`astro-docs/src/pages/reference/web/[...slug].astro`<br>`astro-docs/src/pages/reference/workspace/[...slug].astro`<br>`astro-docs/src/pages/technologies/[...slug].astro`<br>`astro-docs/src/pages/webinar.astro` |

Recall against the sealed truth, default depth, information only:

| Arm | Target | Recall (correct/truth) |
| --- | --- | --- |
| `devscout-base` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 0/16 (0.000) |
| `devscout-base` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 0/11 (0.000) |
| `devscout-base` | diff list | 0/946 (0.000) |
| `devscout-head` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 15/16 (0.938) |
| `devscout-head` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 6/11 (0.545) |
| `devscout-head` | diff list | 12/946 (0.013) |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | 8/16 (0.500) |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | 6/11 (0.545) |
| `crg` | diff list | 118/946 (0.125) |

## Predictions against actual

| Arm | Metric | Predicted | Falsified if | Actual | Verdict |
| --- | --- | --- | --- | --- | --- |
| `devscout-base` | refs, tests recall | 0: TypeScript edges are in the graph but no query reads them | any seed returns a row | refs **0/23 (0.000)**, tests **0/9 (0.000)** | held |
| `devscout-base` | impact precision, depth 1 | n/a (no rows) on every target | any target returns a row | `packages/nx/src/command-line/release/utils/release-graph.ts` n/a (no rows); `packages/nx/src/project-graph/nx-deps-cache.ts` n/a (no rows); diff list n/a (no rows) | held |
| `devscout-head` | refs recall | 0.65 (15 of 23): every relative-path importer is found; the 8 files that import a seed by package name (`@nx/react/src/...`, `@nx/e2e-utils`, `nx/src/...`) are missed, because no `paths` entry maps those names | pooled recall below 0.55 or above 0.75 | **15/23 (0.652)** | held |
| `devscout-head` | refs gate (≥ 0.9) | **missed** | pooled recall ≥ 0.9 | **15/23 (0.652)** | held |
| `devscout-head` | tests recall | 0.33 (3 of 9): the five end-to-end tests of `checkFilesMatchingPatternExist` import it by package name | pooled recall below 0.2 or above 0.5 | **3/9 (0.333)** | held |
| `devscout-head` | tests gate (≥ 0.9) | **missed** | pooled recall ≥ 0.9 | **3/9 (0.333)** | held |
| `devscout-head` | impact precision, depth 1 | ≥ 0.5 on both declaring files and on the diff list: every row is an import, call, JSX or dispatch edge to the file | any target below 0.5 or without rows | `packages/nx/src/command-line/release/utils/release-graph.ts` 1.000 (15/15); `packages/nx/src/project-graph/nx-deps-cache.ts` 1.000 (6/6); diff list 1.000 (9/9) | held |
| `crg` | refs recall (callers and inheritors) | ≤ 0.35: an interface, and a class used mostly as a type, have no call edges | pooled recall above 0.35 | **11/23 (0.478)** | **falsified** |
| `crg` | tests recall | ≤ 0.5 | pooled recall above 0.5 | **2/9 (0.222)** | held |
| `crg` | impact precision, depth 1 | ≥ 0.5 on the diff list, below 0.5 on at least one declaring file: its depth-1 neighbourhood includes nodes contained in and called from the changed file | the diff list below 0.5, or both declaring files at or above 0.5 | `packages/nx/src/command-line/release/utils/release-graph.ts` 0.577 (15/26); `packages/nx/src/project-graph/nx-deps-cache.ts` 0.375 (6/16); diff list 0.692 (9/13) | held |

## Misses and extras, classified

Every class is computed by `evidence()` in [`bench/ts_parity.py`](../../../bench/ts_parity.py) from the stored answers and the corpus at the pin.

### `refs` and `tests` misses against the sealed truth

| Arm | Task | Seed | Missed file | Class |
| --- | --- | --- | --- | --- |
| `devscout-base` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/changelog.ts` | no row for any target |
| `devscout-base` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/command-object.ts` | no row for any target |
| `devscout-base` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/utils/resolve-semver-specifier.ts` | no row for any target |
| `devscout-base` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/utils/shared.spec.ts` | no row for any target |
| `devscout-base` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/utils/shared.ts` | no row for any target |
| `devscout-base` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/version.ts` | no row for any target |
| `devscout-base` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/version/derive-specifier-from-conventional-commits.ts` | no row for any target |
| `devscout-base` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/version/release-group-processor.ts` | no row for any target |
| `devscout-base` | refs | `getReactDependenciesVersionsToInstall` | `packages/next/src/generators/application/application.ts` | no row for any target |
| `devscout-base` | refs | `getReactDependenciesVersionsToInstall` | `packages/next/src/generators/init/init.ts` | no row for any target |
| `devscout-base` | refs | `getReactDependenciesVersionsToInstall` | `packages/react/src/generators/application/lib/install-common-dependencies.ts` | no row for any target |
| `devscout-base` | refs | `getReactDependenciesVersionsToInstall` | `packages/react/src/generators/init/init.ts` | no row for any target |
| `devscout-base` | refs | `getReactDependenciesVersionsToInstall` | `packages/react/src/generators/library/lib/install-common-dependencies.ts` | no row for any target |
| `devscout-base` | refs | `getReactDependenciesVersionsToInstall` | `packages/react/src/utils/version-utils.spec.ts` | no row for any target |
| `devscout-base` | refs | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-advanced-msbuild.test.ts` | no row for any target |
| `devscout-base` | refs | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-cache.test.ts` | no row for any target |
| `devscout-base` | refs | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-configurations.test.ts` | no row for any target |
| `devscout-base` | refs | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-multi-project.test.ts` | no row for any target |
| `devscout-base` | refs | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet.test.ts` | no row for any target |
| `devscout-base` | refs | `FileMapCache` | `packages/angular/src/migrations/update-21-0-0/change-data-persistence-operators-imports-to-ngrx-router-store-data-persistence.spec.ts` | no row for any target |
| `devscout-base` | refs | `FileMapCache` | `packages/nx/src/daemon/server/project-graph-incremental-recomputation.ts` | no row for any target |
| `devscout-base` | refs | `FileMapCache` | `packages/nx/src/project-graph/build-project-graph.ts` | no row for any target |
| `devscout-base` | refs | `FileMapCache` | `packages/nx/src/project-graph/nx-deps-cache.spec.ts` | no row for any target |
| `devscout-base` | tests | `ReleaseGraph` | `packages/nx/src/command-line/release/utils/shared.spec.ts` | no row for any target |
| `devscout-base` | tests | `getReactDependenciesVersionsToInstall` | `packages/react/src/utils/version-utils.spec.ts` | no row for any target |
| `devscout-base` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-advanced-msbuild.test.ts` | no row for any target |
| `devscout-base` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-cache.test.ts` | no row for any target |
| `devscout-base` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-configurations.test.ts` | no row for any target |
| `devscout-base` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-multi-project.test.ts` | no row for any target |
| `devscout-base` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet.test.ts` | no row for any target |
| `devscout-base` | tests | `FileMapCache` | `packages/angular/src/migrations/update-21-0-0/change-data-persistence-operators-imports-to-ngrx-router-store-data-persistence.spec.ts` | no row for any target |
| `devscout-base` | tests | `FileMapCache` | `packages/nx/src/project-graph/nx-deps-cache.spec.ts` | no row for any target |
| `devscout-head` | refs | `getReactDependenciesVersionsToInstall` | `packages/next/src/generators/application/application.ts` | package-name import naming the seed |
| `devscout-head` | refs | `getReactDependenciesVersionsToInstall` | `packages/next/src/generators/init/init.ts` | package-name import naming the seed |
| `devscout-head` | refs | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-advanced-msbuild.test.ts` | package-name import naming the seed |
| `devscout-head` | refs | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-cache.test.ts` | package-name import naming the seed |
| `devscout-head` | refs | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-configurations.test.ts` | package-name import naming the seed |
| `devscout-head` | refs | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-multi-project.test.ts` | package-name import naming the seed |
| `devscout-head` | refs | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet.test.ts` | package-name import naming the seed |
| `devscout-head` | refs | `FileMapCache` | `packages/angular/src/migrations/update-21-0-0/change-data-persistence-operators-imports-to-ngrx-router-store-data-persistence.spec.ts` | package-name import naming the seed |
| `devscout-head` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-advanced-msbuild.test.ts` | package-name import naming the seed |
| `devscout-head` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-cache.test.ts` | package-name import naming the seed |
| `devscout-head` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-configurations.test.ts` | package-name import naming the seed |
| `devscout-head` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-multi-project.test.ts` | package-name import naming the seed |
| `devscout-head` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet.test.ts` | package-name import naming the seed |
| `devscout-head` | tests | `FileMapCache` | `packages/angular/src/migrations/update-21-0-0/change-data-persistence-operators-imports-to-ngrx-router-store-data-persistence.spec.ts` | package-name import naming the seed |
| `crg` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/changelog.ts` | relative import, never called, constructed, extended or rendered |
| `crg` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/command-object.ts` | relative import, never called, constructed, extended or rendered |
| `crg` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/utils/resolve-semver-specifier.ts` | relative import, never called, constructed, extended or rendered |
| `crg` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/utils/shared.spec.ts` | relative import, never called, constructed, extended or rendered |
| `crg` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/utils/shared.ts` | relative import, never called, constructed, extended or rendered |
| `crg` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/version.ts` | relative import, never called, constructed, extended or rendered |
| `crg` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/version/derive-specifier-from-conventional-commits.ts` | relative import, never called, constructed, extended or rendered |
| `crg` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/version/release-group-processor.ts` | relative import, never called, constructed, extended or rendered |
| `crg` | refs | `FileMapCache` | `packages/angular/src/migrations/update-21-0-0/change-data-persistence-operators-imports-to-ngrx-router-store-data-persistence.spec.ts` | no node for the seed |
| `crg` | refs | `FileMapCache` | `packages/nx/src/daemon/server/project-graph-incremental-recomputation.ts` | no node for the seed |
| `crg` | refs | `FileMapCache` | `packages/nx/src/project-graph/build-project-graph.ts` | no node for the seed |
| `crg` | refs | `FileMapCache` | `packages/nx/src/project-graph/nx-deps-cache.spec.ts` | no node for the seed |
| `crg` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-advanced-msbuild.test.ts` | package-name import naming the seed |
| `crg` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-cache.test.ts` | package-name import naming the seed |
| `crg` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-configurations.test.ts` | package-name import naming the seed |
| `crg` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet-multi-project.test.ts` | package-name import naming the seed |
| `crg` | tests | `checkFilesMatchingPatternExist` | `e2e/dotnet/src/dotnet.test.ts` | package-name import naming the seed |
| `crg` | tests | `FileMapCache` | `packages/angular/src/migrations/update-21-0-0/change-data-persistence-operators-imports-to-ngrx-router-store-data-persistence.spec.ts` | no node for the seed |
| `crg` | tests | `FileMapCache` | `packages/nx/src/project-graph/nx-deps-cache.spec.ts` | no node for the seed |

### `refs` and `tests` extras: answered files outside the sealed truth

| Arm | Task | Seed | Extra file | Class |
| --- | --- | --- | --- | --- |
| `devscout-head` | refs | `ReleaseGraph` | `packages/nx/src/command-line/release/utils/release-graph.ts` | declaring file |
| `devscout-head` | refs | `Not` | `nx-dev/feature-package-schema-viewer/src/lib/types/type.tsx` | declaring file |
| `crg` | refs | `Not` | `nx-dev/feature-package-schema-viewer/src/lib/types/type.tsx` | declaring file |
| `crg` | tests | `ReleaseGraph` | `packages/nx/src/command-line/release/utils/git.spec.ts` | does not mention the seed |
| `crg` | tests | `ReleaseGraph` | `packages/nx/src/command-line/release/utils/release-graph.spec.ts` | removed by adjudication |
| `crg` | tests | `ReleaseGraph` | `packages/nx/src/command-line/release/version/resolve-current-version.spec.ts` | does not mention the seed |
| `crg` | tests | `ReleaseGraph` | `packages/nx/src/project-graph/file-utils.spec.ts` | does not mention the seed |
| `crg` | tests | `Not` | `packages/nx/src/native/tui/components/tasks_list.rs` | outside the .ts/.tsx universe |

### Depth-1 `impact` extras: answered rows outside the sealed truth

| Arm | Target | Extra file | Class |
| --- | --- | --- | --- |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/command-line/release/config/config.ts` | imported by a queried file |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/command-line/release/config/filter-release-groups.ts` | imported by a queried file |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/command-line/release/utils/git.ts` | imported by a queried file |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/command-line/release/utils/repository-git-tags.ts` | imported by a queried file |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/command-line/release/version/project-logger.ts` | imported by a queried file |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/command-line/release/version/topological-sort.ts` | imported by a queried file |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/config/project-graph.ts` | imported by a queried file |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/generators/tree.ts` | imported by a queried file |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/project-graph/affected/affected-project-graph.ts` | imported by a queried file |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/project-graph/file-utils.ts` | imported by a queried file |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | `packages/nx/src/utils/command-line-utils.ts` | imported by a queried file |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/config/nx-json.ts` | imported by a queried file |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/config/project-graph.ts` | imported by a queried file |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/config/workspace-json-project-json.ts` | imported by a queried file |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/daemon/is-on-daemon.ts` | imported by a queried file |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/daemon/logger.ts` | imported by a queried file |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/project-graph/error-types.ts` | imported by a queried file |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/project-graph/utils/project-configuration-utils.ts` | imported by a queried file |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/utils/cache-directory.ts` | imported by a queried file |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/utils/fileutils.ts` | imported by a queried file |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | `packages/nx/src/utils/versions.ts` | imported by a queried file |
| `crg` | diff list | `e2e/utils/get-env-info.ts` | imported by a queried file |
| `crg` | diff list | `nx-dev/feature-package-schema-viewer/src/lib/types/join-types.tsx` | imported by a queried file |
| `crg` | diff list | `nx-dev/feature-package-schema-viewer/src/lib/types/type-inference.ts` | imported by a queried file |
| `crg` | diff list | `packages/react/src/utils/versions.ts` | imported by a queried file |

### Depth-1 `impact` misses against the sealed truth

| Arm | Target | Class | Files |
| --- | --- | --- | --- |
| `devscout-base` | `packages/nx/src/command-line/release/utils/release-graph.ts` | no row for any target | 16 |
| `devscout-base` | `packages/nx/src/project-graph/nx-deps-cache.ts` | no row for any target | 11 |
| `devscout-base` | diff list | no row for any target | 946 |
| `devscout-head` | `packages/nx/src/command-line/release/utils/release-graph.ts` | package-name import naming a registered name | 1 |
| `devscout-head` | `packages/nx/src/project-graph/nx-deps-cache.ts` | no import of a queried file | 1 |
| `devscout-head` | `packages/nx/src/project-graph/nx-deps-cache.ts` | package-name import naming a registered name | 4 |
| `devscout-head` | diff list | no import of a queried file | 328 |
| `devscout-head` | diff list | package-name import naming a registered name | 609 |
| `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | package-name import naming a registered name | 1 |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | no import of a queried file | 1 |
| `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | package-name import naming a registered name | 4 |
| `crg` | diff list | no import of a queried file | 328 |
| `crg` | diff list | package-name import naming a registered name | 609 |

<details><summary>Every depth-1 <code>impact</code> miss, by class</summary>

| Arm | Target | Class | Missed files |
| --- | --- | --- | --- |
| `devscout-base` | `packages/nx/src/command-line/release/utils/release-graph.ts` | no row for any target | every truth file of the target (16) |
| `devscout-head`, `crg` | `packages/nx/src/command-line/release/utils/release-graph.ts` | package-name import naming a registered name | `packages/docker/src/release/version-utils.ts` |
| `devscout-head`, `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | no import of a queried file | `packages/gradle/src/generators/init/gradle-project-graph-plugin-utils.spec.ts` |
| `devscout-base` | `packages/nx/src/project-graph/nx-deps-cache.ts` | no row for any target | every truth file of the target (11) |
| `devscout-head`, `crg` | `packages/nx/src/project-graph/nx-deps-cache.ts` | package-name import naming a registered name | `packages/angular/src/migrations/update-21-0-0/change-data-persistence-operators-imports-to-ngrx-router-store-data-persistence.spec.ts`<br>`packages/angular/src/migrations/update-21-0-0/change-data-persistence-operators-imports-to-ngrx-router-store-data-persistence.ts`<br>`packages/eslint-plugin/src/utils/project-graph-utils.ts`<br>`packages/js/src/utils/package-json/update-package-json.ts` |
| `devscout-head`, `crg` | diff list | no import of a queried file | `graph/ui-project-details/src/lib/project-details/project-details.tsx`<br>`packages/angular-rspack-compiler/src/compilation/augments.ts`<br>`packages/angular-rspack/src/lib/config/config-utils/dev-server-config-utils.ts`<br>`packages/angular-rspack/src/lib/plugins/index-html-plugin.ts`<br>`packages/angular-rspack/src/lib/utils/postcss-cli-resources.ts`<br>`packages/angular/src/generators/component-story/component-story.spec.ts`<br>`packages/angular/src/generators/component-story/component-story.ts`<br>`packages/angular/src/generators/component-test/component-test.ts`<br>`packages/angular/src/generators/convert-to-with-mf/lib/parse-ast-webpack-config.ts`<br>`packages/angular/src/generators/federate-module/federate-module.spec.ts`<br>`packages/angular/src/generators/federate-module/federate-module.ts`<br>`packages/angular/src/generators/federate-module/lib/add-path-to-exposes.ts`<br>`packages/angular/src/generators/federate-module/lib/check-remote-exists.ts`<br>`packages/angular/src/generators/init/init.ts`<br>`packages/angular/src/generators/library/lib/add-children.ts`<br>`packages/angular/src/generators/library/lib/add-load-children.ts`<br>`packages/angular/src/generators/move/lib/update-module-name.ts`<br>`packages/angular/src/generators/move/lib/update-secondary-entry-points.ts`<br>`packages/angular/src/generators/ng-add/migrators/builders/angular-build-unit-test.migrator.ts`<br>`packages/angular/src/generators/ng-add/migrators/builders/angular-devkit-karma.migrator.ts`<br>`packages/angular/src/generators/ng-add/migrators/projects/project.migrator.ts`<br>`packages/angular/src/generators/ngrx-feature-store/lib/add-exports-barrel.ts`<br>`packages/angular/src/generators/ngrx-feature-store/lib/validate-options.ts`<br>`packages/angular/src/generators/ngrx-root-store/lib/normalize-options.ts`<br>`packages/angular/src/generators/ngrx/lib/add-exports-barrel.ts`<br>`packages/angular/src/generators/ngrx/lib/validate-options.ts`<br>`packages/angular/src/generators/ngrx/ngrx.spec.ts`<br>`packages/angular/src/generators/scam-directive/lib/convert-directive-to-scam.ts`<br>`packages/angular/src/generators/scam-pipe/lib/convert-pipe-to-scam.ts`<br>`packages/angular/src/generators/scam-to-standalone/lib/convert-scam-to-standalone.ts`<br>`packages/angular/src/generators/scam-to-standalone/scam-to-standalone.ts`<br>`packages/angular/src/generators/scam/lib/convert-component-to-scam.ts`<br>`packages/angular/src/generators/setup-mf/lib/add-cypress-workaround.ts`<br>`packages/angular/src/generators/setup-mf/lib/fix-bootstrap.ts`<br>`packages/angular/src/generators/setup-mf/lib/generate-config.ts`<br>`packages/angular/src/generators/setup-mf/lib/remove-dead-code-from-remote.ts`<br>`packages/angular/src/generators/setup-mf/lib/setup-host-if-dynamic.ts`<br>`packages/angular/src/generators/setup-mf/lib/update-host-app-routes.ts`<br>`packages/angular/src/generators/setup-ssr/lib/add-hydration.ts`<br>`packages/angular/src/generators/setup-tailwind/lib/add-tailwind-config.ts`<br>`packages/angular/src/generators/setup-tailwind/lib/update-application-styles.ts`<br>`packages/angular/src/generators/stories/stories-app.spec.ts`<br>`packages/angular/src/generators/stories/stories-lib.spec.ts`<br>`packages/angular/src/generators/utils/app-components-info.ts`<br>`packages/angular/src/generators/utils/find-module.ts`<br>`packages/angular/src/generators/utils/storybook-ast/component-info.ts`<br>`packages/angular/src/generators/utils/tsconfig-utils.ts`<br>`packages/angular/src/generators/web-worker/lib/normalize-options.ts`<br>`packages/angular/src/generators/web-worker/web-worker.spec.ts`<br>`packages/angular/src/migrations/update-18-0-0/add-mf-env-var-to-target-defaults.ts`<br>`packages/angular/src/migrations/update-18-1-1/fix-target-defaults-inputs.ts`<br>`packages/angular/src/migrations/update-21-5-0/remove-default-karma-configuration-files.spec.ts`<br>`packages/angular/src/migrations/update-21-5-0/remove-default-karma-configuration-files.ts`<br>`packages/angular/src/migrations/update-21-5-0/set-tsconfig-option.ts`<br>`packages/angular/src/plugins/plugin.spec.ts`<br>`packages/angular/src/utils/get-mf-projects.ts`<br>`packages/angular/src/utils/nx-devkit/ast-utils.ts`<br>`packages/angular/src/utils/nx-devkit/route-utils.ts`<br>`packages/cypress/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/cypress/src/migrations/update-20-8-0/remove-experimental-fetch-polyfill.spec.ts`<br>`packages/cypress/src/migrations/update-20-8-0/remove-experimental-fetch-polyfill.ts`<br>`packages/cypress/src/migrations/update-20-8-0/replace-experimental-just-in-time-compile.spec.ts`<br>`packages/cypress/src/migrations/update-20-8-0/replace-experimental-just-in-time-compile.ts`<br>`packages/cypress/src/migrations/update-20-8-0/set-inject-document-domain.spec.ts`<br>`packages/cypress/src/migrations/update-20-8-0/set-inject-document-domain.ts`<br>`packages/cypress/src/migrations/update-20-8-0/update-component-testing-mount-imports.ts`<br>`packages/cypress/src/migrations/update-22-1-0/rename-cy-exec-code-property.ts`<br>`packages/cypress/src/migrations/update-22-1-0/update-angular-component-testing-support.ts`<br>`packages/cypress/src/migrations/update-22-1-0/update-selector-playground-api.ts`<br>`packages/detox/src/generators/application/lib/add-git-ignore-entry.ts`<br>`packages/detox/src/generators/application/lib/add-linting.spec.ts`<br>`packages/detox/src/generators/application/lib/create-files.spec.ts`<br>`packages/detox/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/devkit/src/generators/generate-files.spec.ts`<br>`packages/devkit/src/generators/generate-files.ts`<br>`packages/devkit/src/generators/target-defaults-utils.spec.ts`<br>`packages/devkit/src/generators/to-js.spec.ts`<br>`packages/devkit/src/utils/catalog/pnpm-manager.ts`<br>`packages/devkit/src/utils/convert-nx-executor.spec.ts`<br>`packages/devkit/src/utils/find-plugin-for-config-file.spec.ts`<br>`packages/devkit/src/utils/get-workspace-layout.ts`<br>`packages/devkit/src/utils/invoke-nx-generator.ts`<br>`packages/devkit/src/utils/move-dir.ts`<br>`packages/docker/src/generators/init/init.ts`<br>`packages/dotnet/src/generators/init/init.ts`<br>`packages/eslint/src/executors/lint/lint.impl.spec.ts`<br>`packages/eslint/src/generators/convert-to-flat-config/converters/json-converter.ts`<br>`packages/eslint/src/generators/lint-project/setup-root-eslint.ts`<br>`packages/eslint/src/migrations/update-20-3-0/add-file-extensions-to-overrides.ts`<br>`packages/eslint/src/utils/flat-config.ts`<br>`packages/expo/src/generators/application/lib/add-eas-scripts.ts`<br>`packages/expo/src/generators/component/component.spec.ts`<br>`packages/expo/src/generators/component/component.ts`<br>`packages/expo/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/expo/src/generators/init/lib/add-git-ignore-entry.ts`<br>`packages/expo/src/migrations/update-21-4-0/add-jest-resolver.spec.ts`<br>`packages/expo/src/migrations/update-21-4-0/add-jest-resolver.ts`<br>`packages/expo/src/migrations/update-22-2-0/update-jest-for-expo-54.spec.ts`<br>`packages/expo/src/utils/add-linting.spec.ts`<br>`packages/expo/src/utils/expo-project-detection.spec.ts`<br>`packages/expo/src/utils/expo-project-detection.ts`<br>`packages/expo/src/utils/init-root-babel-config.ts`<br>`packages/gradle/src/generators/init/gradle-project-graph-plugin-utils.ts`<br>`packages/gradle/src/generators/init/init.ts`<br>`packages/gradle/src/utils/version-catalog-ast-utils.ts`<br>`packages/jest/plugins/resolver.ts`<br>`packages/jest/src/generators/configuration/configuration.ts`<br>`packages/jest/src/generators/configuration/lib/create-files.ts`<br>`packages/jest/src/generators/configuration/lib/create-jest-config.spec.ts`<br>`packages/jest/src/generators/configuration/lib/create-jest-config.ts`<br>`packages/jest/src/generators/convert-to-inferred/convert-to-inferred.ts`<br>`packages/jest/src/generators/init/init.ts`<br>`packages/jest/src/utils/config/update-config.ts`<br>`packages/js/src/executors/tsc/lib/typescript-compilation.ts`<br>`packages/js/src/generators/setup-build/generator.spec.ts`<br>`packages/js/src/generators/typescript-sync/typescript-sync.ts`<br>`packages/js/src/utils/add-babel-inputs.ts`<br>`packages/js/src/utils/add-local-registry-scripts.spec.ts`<br>`packages/js/src/utils/npm-config.spec.ts`<br>`packages/js/src/utils/swc/add-swc-config.ts`<br>`packages/js/src/utils/typescript/ast-utils.ts`<br>`packages/js/src/utils/typescript/configuration.ts`<br>`packages/maven/src/generators/init/generator.ts`<br>`packages/maven/src/utils/pom-xml-updater.ts`<br>`packages/module-federation/src/utils/typescript.ts`<br>`packages/nest/src/generators/application/application.ts`<br>`packages/nest/src/generators/init/init.spec.ts`<br>`packages/next/src/generators/component/component.spec.ts`<br>`packages/next/src/generators/component/component.ts`<br>`packages/next/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/next/src/generators/convert-to-inferred/lib/utils.ts`<br>`packages/next/src/generators/cypress-component-configuration/cypress-component-configuration.ts`<br>`packages/next/src/generators/library/lib/update-vite-config.ts`<br>`packages/next/src/generators/page/page.spec.ts`<br>`packages/next/src/generators/page/page.ts`<br>`packages/next/src/generators/setup-tailwind/lib/add-tailwind-style-imports.ts`<br>`packages/next/src/generators/setup-tailwind/setup-tailwind.ts`<br>`packages/next/src/migrations/update-22-0-0/add-svgr-to-next-config.ts`<br>`packages/next/src/utils/add-gitignore-entry.ts`<br>`packages/next/src/utils/jest-config-util.ts`<br>`packages/next/src/utils/version-utils.ts`<br>`packages/node/src/generators/application/lib/add-proxy.ts`<br>`packages/node/src/generators/setup-docker/setup-docker.spec.ts`<br>`packages/nuxt/src/generators/storybook-configuration/configuration.spec.ts`<br>`packages/nx/bin/post-install.ts`<br>`packages/nx/src/adapter/compat.ts`<br>`packages/nx/src/adapter/ngcli-adapter.spec.ts`<br>`packages/nx/src/adapter/ngcli-adapter.ts`<br>`packages/nx/src/ai/set-up-ai-agents/set-up-ai-agents.spec.ts`<br>`packages/nx/src/ai/set-up-ai-agents/set-up-ai-agents.ts`<br>`packages/nx/src/command-line/format/format.ts`<br>`packages/nx/src/command-line/init/implementation/add-nx-to-nest.ts`<br>`packages/nx/src/command-line/init/implementation/angular/standalone-workspace.ts`<br>`packages/nx/src/command-line/init/implementation/dot-nx/add-nx-scripts.ts`<br>`packages/nx/src/command-line/init/implementation/react/index.ts`<br>`packages/nx/src/command-line/init/implementation/react/read-name-from-package-json.ts`<br>`packages/nx/src/command-line/init/implementation/react/rename-js-to-jsx.ts`<br>`packages/nx/src/command-line/init/implementation/react/tsconfig-setup.ts`<br>`packages/nx/src/command-line/init/implementation/utils.ts`<br>`packages/nx/src/command-line/init/init-v1.ts`<br>`packages/nx/src/command-line/init/init-v2.spec.ts`<br>`packages/nx/src/command-line/migrate/migrate.ts`<br>`packages/nx/src/command-line/release/changelog.ts`<br>`packages/nx/src/command-line/release/utils/remote-release-clients/github.ts`<br>`packages/nx/src/command-line/release/version/release-group-processor.spec.ts`<br>`packages/nx/src/command-line/release/version/release-version.spec.ts`<br>`packages/nx/src/command-line/release/version/version-actions.ts`<br>`packages/nx/src/daemon/server/project-graph-incremental-recomputation.ts`<br>`packages/nx/src/devkit-exports.ts`<br>`packages/nx/src/generators/tree.spec.ts`<br>`packages/nx/src/generators/tree.ts`<br>`packages/nx/src/generators/utils/generate-files.spec.ts`<br>`packages/nx/src/generators/utils/generate-files.ts`<br>`packages/nx/src/generators/utils/json.ts`<br>`packages/nx/src/generators/utils/nx-json.ts`<br>`packages/nx/src/generators/utils/project-configuration.spec.ts`<br>`packages/nx/src/generators/utils/project-configuration.ts`<br>`packages/nx/src/migrations/update-15-0-0/prefix-outputs.spec.ts`<br>`packages/nx/src/migrations/update-15-0-0/prefix-outputs.ts`<br>`packages/nx/src/migrations/update-16-0-0/remove-nrwl-cli.ts`<br>`packages/nx/src/migrations/update-16-0-0/update-depends-on-to-tokens.spec.ts`<br>`packages/nx/src/migrations/update-16-0-0/update-nx-cloud-runner.ts`<br>`packages/nx/src/migrations/update-16-2-0/remove-run-commands-output-path.spec.ts`<br>`packages/nx/src/migrations/update-16-2-0/remove-run-commands-output-path.ts`<br>`packages/nx/src/migrations/update-16-8-0/escape-dollar-sign-env-variables.ts`<br>`packages/nx/src/migrations/update-17-0-0/move-cache-directory.spec.ts`<br>`packages/nx/src/migrations/update-17-0-0/move-cache-directory.ts`<br>`packages/nx/src/migrations/update-17-0-0/rm-default-collection-npm-scope.spec.ts`<br>`packages/nx/src/migrations/update-17-0-0/rm-default-collection-npm-scope.ts`<br>`packages/nx/src/migrations/update-17-0-0/use-minimal-config-for-tasks-runner-options.spec.ts`<br>`packages/nx/src/migrations/update-17-0-0/use-minimal-config-for-tasks-runner-options.ts`<br>`packages/nx/src/migrations/update-17-3-0/nx-release-path.spec.ts`<br>`packages/nx/src/migrations/update-19-2-0/move-workspace-data-directory.ts`<br>`packages/nx/src/migrations/update-19-2-4/set-project-name.spec.ts`<br>`packages/nx/src/migrations/update-19-2-4/set-project-name.ts`<br>`packages/nx/src/migrations/update-21-0-0/release-version-config-changes.spec.ts`<br>`packages/nx/src/migrations/update-21-0-0/release-version-config-changes.ts`<br>`packages/nx/src/migrations/update-22-0-0/consolidate-release-tag-config.spec.ts`<br>`packages/nx/src/migrations/update-22-0-0/consolidate-release-tag-config.ts`<br>`packages/nx/src/migrations/update-22-0-0/release-version-config-changes.spec.ts`<br>`packages/nx/src/migrations/update-22-0-0/release-version-config-changes.ts`<br>`packages/nx/src/migrations/update-22-7-0/add-polygraph-to-git-ignore.spec.ts`<br>`packages/nx/src/migrations/update-22-7-0/add-polygraph-to-git-ignore.ts`<br>`packages/nx/src/native/tests/cache.spec.ts`<br>`packages/nx/src/native/tests/watcher.spec.ts`<br>`packages/nx/src/native/tests/workspace_files.spec.ts`<br>`packages/nx/src/nx-cloud/generators/connect-to-nx-cloud/connect-to-nx-cloud.ts`<br>`packages/nx/src/plugins/js/utils/config.ts`<br>`packages/nx/src/plugins/js/utils/typescript.ts`<br>`packages/nx/src/plugins/package-json/create-nodes.ts`<br>`packages/nx/src/project-graph/nx-deps-cache.ts`<br>`packages/nx/src/project-graph/project-graph.ts`<br>`packages/nx/src/utils/catalog/index.ts`<br>`packages/nx/src/utils/catalog/pnpm-manager.ts`<br>`packages/nx/src/utils/ignore.ts`<br>`packages/nx/src/utils/is-using-prettier.ts`<br>`packages/nx/src/utils/package-json.ts`<br>`packages/nx/src/utils/update-nxw.ts`<br>`packages/nx/src/utils/workspace-root.ts`<br>`packages/playwright/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/plugin/src/utils/testing-utils/async-commands.ts`<br>`packages/plugin/src/utils/testing-utils/commands.ts`<br>`packages/react-native/src/generators/component/component.spec.ts`<br>`packages/react-native/src/generators/component/component.ts`<br>`packages/react-native/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/react-native/src/generators/init/lib/add-git-ignore-entry.ts`<br>`packages/react-native/src/generators/web-configuration/lib/webpack-targets.ts`<br>`packages/react-native/src/migrations/update-21-4-0/upgrade-react-native-projects.spec.ts`<br>`packages/react-native/src/utils/add-linting.spec.ts`<br>`packages/react-native/src/utils/react-native-project-detection.spec.ts`<br>`packages/react-native/src/utils/react-native-project-detection.ts`<br>`packages/react/src/generators/application/application.legacy.spec.ts`<br>`packages/react/src/generators/application/lib/bundlers/add-vite.ts`<br>`packages/react/src/generators/component-story/component-story.spec.ts`<br>`packages/react/src/generators/component-test/component-test.spec.ts`<br>`packages/react/src/generators/component-test/component-test.ts`<br>`packages/react/src/generators/component/component.ts`<br>`packages/react/src/generators/cypress-component-configuration/cypress-component-configuration.spec.ts`<br>`packages/react/src/generators/federate-module/federate-module.spec.ts`<br>`packages/react/src/generators/federate-module/lib/utils.ts`<br>`packages/react/src/generators/hook/hook.spec.ts`<br>`packages/react/src/generators/hook/hook.ts`<br>`packages/react/src/generators/host/lib/add-module-federation-files.ts`<br>`packages/react/src/generators/library/lib/normalize-options.ts`<br>`packages/react/src/generators/library/lib/update-app-routes.ts`<br>`packages/react/src/generators/library/library.ts`<br>`packages/react/src/generators/remote/lib/add-remote-to-dynamic-host.ts`<br>`packages/react/src/generators/setup-ssr/setup-ssr.ts`<br>`packages/react/src/generators/setup-tailwind/lib/add-tailwind-style-imports.ts`<br>`packages/react/src/generators/setup-tailwind/setup-tailwind.ts`<br>`packages/react/src/generators/stories/stories.app.spec.ts`<br>`packages/react/src/generators/stories/stories.lib.spec.ts`<br>`packages/react/src/generators/stories/stories.nextjs.spec.ts`<br>`packages/react/src/generators/stories/stories.ts`<br>`packages/react/src/generators/storybook-configuration/configuration.spec.ts`<br>`packages/react/src/migrations/update-18-0-0/add-mf-env-var-to-target-defaults.ts`<br>`packages/react/src/migrations/update-22-0-0/add-svgr-to-webpack-config.ts`<br>`packages/react/src/rules/update-module-federation-project.ts`<br>`packages/react/src/utils/framework.ts`<br>`packages/react/src/utils/jest-utils.ts`<br>`packages/remix/src/generators/action/action.impl.ts`<br>`packages/remix/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/remix/src/generators/convert-to-inferred/lib/utils.ts`<br>`packages/remix/src/generators/cypress-component-configuration/cypress-component-configuration.impl.spec.ts`<br>`packages/remix/src/generators/error-boundary/lib/normalize-options.ts`<br>`packages/remix/src/generators/library/lib/add-unit-testing.ts`<br>`packages/remix/src/generators/loader/loader.impl.ts`<br>`packages/remix/src/generators/meta/lib/v2.impl.ts`<br>`packages/remix/src/generators/resource-route/resource-route.impl.spec.ts`<br>`packages/remix/src/generators/resource-route/resource-route.impl.ts`<br>`packages/remix/src/generators/route/route.impl.spec.ts`<br>`packages/remix/src/generators/route/route.impl.ts`<br>`packages/remix/src/generators/storybook-configuration/storybook-configuration.impl.ts`<br>`packages/remix/src/generators/style/style.impl.spec.ts`<br>`packages/remix/src/utils/insert-import.ts`<br>`packages/remix/src/utils/remix-config.ts`<br>`packages/rollup/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/rollup/src/generators/convert-to-inferred/lib/extract-rollup-config-from-executor-options.spec.ts`<br>`packages/rollup/src/plugins/with-nx/with-nx.ts`<br>`packages/rsbuild/src/generators/configuration/configuration.spec.ts`<br>`packages/rsbuild/src/generators/configuration/lib/normalize-options.ts`<br>`packages/rspack/src/generators/convert-config-to-rspack-plugin/convert-config-to-rspack-plugin.spec.ts`<br>`packages/rspack/src/generators/convert-config-to-rspack-plugin/convert-config-to-rspack-plugin.ts`<br>`packages/rspack/src/generators/convert-config-to-rspack-plugin/lib/validate-project.ts`<br>`packages/rspack/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/rspack/src/generators/convert-webpack/convert-webpack.spec.ts`<br>`packages/rspack/src/generators/convert-webpack/convert-webpack.ts`<br>`packages/rspack/src/plugins/utils/plugins/postcss-cli-resources.ts`<br>`packages/rspack/src/plugins/utils/plugins/scripts-rspack-plugin.ts`<br>`packages/rspack/src/utils/generator-utils.ts`<br>`packages/storybook/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/storybook/src/generators/init/lib/update-gitignore.ts`<br>`packages/vite/src/generators/configuration/lib/convert-non-vite.ts`<br>`packages/vite/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/vite/src/generators/convert-to-inferred/lib/utils.ts`<br>`packages/vite/src/migrations/update-20-0-4/add-vite-temp-files-to-git-ignore.ts`<br>`packages/vite/src/utils/find-vite-config.ts`<br>`packages/vitest/src/migrations/update-20-3-0/add-vitest-temp-files-to-git-ignore.ts`<br>`packages/vue/src/generators/component/component.spec.ts`<br>`packages/vue/src/generators/setup-tailwind/lib/add-tailwind-style-imports.ts`<br>`packages/vue/src/generators/stories/stories.app.spec.ts`<br>`packages/vue/src/generators/stories/stories.lib.spec.ts`<br>`packages/vue/src/generators/stories/stories.ts`<br>`packages/vue/src/generators/storybook-configuration/configuration.spec.ts`<br>`packages/webpack/src/generators/configuration/configuration.spec.ts`<br>`packages/webpack/src/generators/convert-config-to-webpack-plugin/convert-config-to-webpack-plugin.spec.ts`<br>`packages/webpack/src/generators/convert-config-to-webpack-plugin/convert-config-to-webpack-plugin.ts`<br>`packages/webpack/src/generators/convert-config-to-webpack-plugin/lib/validate-project.ts`<br>`packages/webpack/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/webpack/src/utils/webpack/plugins/postcss-cli-resources.ts`<br>`packages/webpack/src/utils/webpack/plugins/scripts-webpack-plugin.ts`<br>`packages/workspace/src/generators/convert-to-monorepo/convert-to-monorepo.spec.ts`<br>`packages/workspace/src/generators/move/lib/move-project-files.spec.ts`<br>`packages/workspace/src/generators/move/lib/normalize-schema.ts`<br>`packages/workspace/src/generators/move/lib/update-cypress-config.ts`<br>`packages/workspace/src/generators/move/lib/update-eslint-config.ts`<br>`packages/workspace/src/generators/move/lib/update-jest-config.ts`<br>`packages/workspace/src/generators/move/lib/update-readme.ts`<br>`packages/workspace/src/generators/new/new.ts`<br>`packages/workspace/src/generators/npm-package/npm-package.ts`<br>`packages/workspace/src/generators/preset/preset.spec.ts`<br>`packages/workspace/src/generators/remove/lib/update-jest-config.ts`<br>`packages/workspace/src/generators/utils/jest-config.ts`<br>`packages/workspace/src/generators/utils/project-config.ts`<br>`packages/workspace/src/utilities/ts-config.ts`<br>`packages/workspace/src/utilities/typescript.ts`<br>`packages/workspace/src/utils/cli-config-utils.ts`<br>`tools/workspace-plugin/src/generators/remove-migrations/generator.spec.ts` |
| `devscout-base` | diff list | no row for any target | every truth file of the target (946) |
| `devscout-head`, `crg` | diff list | package-name import naming a registered name | `astro-docs/src/plugins/utils/devkit-generation.ts`<br>`e2e/angular/src/config.test.ts`<br>`e2e/angular/src/cypress-component-tests-buildable.test.ts`<br>`e2e/angular/src/cypress-component-tests-implicit-dep.test.ts`<br>`e2e/angular/src/cypress-component-tests-setup.ts`<br>`e2e/angular/src/misc.test.ts`<br>`e2e/angular/src/module-federation-host-remote.test.ts`<br>`e2e/angular/src/module-federation-lib.test.ts`<br>`e2e/angular/src/module-federation-ssr.test.ts`<br>`e2e/angular/src/module-federation.rspack.test.ts`<br>`e2e/angular/src/ng-add.test.ts`<br>`e2e/angular/src/ngrx.test.ts`<br>`e2e/angular/src/plugin.test.ts`<br>`e2e/angular/src/projects-build-and-test.test.ts`<br>`e2e/angular/src/projects-buildable-libs.test.ts`<br>`e2e/angular/src/projects-esbuild.test.ts`<br>`e2e/angular/src/projects-linting.test.ts`<br>`e2e/angular/src/projects-publishable.test.ts`<br>`e2e/angular/src/projects-setup.ts`<br>`e2e/angular/src/projects-ssr.test.ts`<br>`e2e/angular/src/tailwind.test.ts`<br>`e2e/cypress/src/cypress.test.ts`<br>`e2e/detox/src/detox-legacy.test.ts`<br>`e2e/detox/src/detox.test.ts`<br>`e2e/docker/src/docker.test.ts`<br>`e2e/dotnet/src/dotnet-advanced-msbuild.test.ts`<br>`e2e/dotnet/src/dotnet-cache.test.ts`<br>`e2e/dotnet/src/dotnet-configurations.test.ts`<br>`e2e/dotnet/src/dotnet-dependency-graph.test.ts`<br>`e2e/dotnet/src/dotnet-multi-project.test.ts`<br>`e2e/dotnet/src/dotnet.test.ts`<br>`e2e/esbuild/src/esbuild-basic-additional-entry-points.test.ts`<br>`e2e/esbuild/src/esbuild-basic-build-and-generate.test.ts`<br>`e2e/esbuild/src/esbuild-basic-env-variables.test.ts`<br>`e2e/esbuild/src/esbuild-basic-external-config.test.ts`<br>`e2e/esbuild/src/esbuild-basic-non-bundle.test.ts`<br>`e2e/esbuild/src/esbuild-bundling.test.ts`<br>`e2e/esbuild/src/esbuild-declarations.test.ts`<br>`e2e/eslint/src/linter-legacy.test.ts`<br>`e2e/eslint/src/linter.test.ts`<br>`e2e/expo/src/expo-legacy.test.ts`<br>`e2e/expo/src/expo.test.ts`<br>`e2e/gradle/src/gradle-dsl.test.ts`<br>`e2e/gradle/src/gradle-import.test.ts`<br>`e2e/gradle/src/gradle-plugin-v1.test.ts`<br>`e2e/gradle/src/gradle.test.ts`<br>`e2e/jest/src/jest-legacy.test.ts`<br>`e2e/jest/src/jest.test.ts`<br>`e2e/js/src/js-esm-support.test.ts`<br>`e2e/js/src/js-executor-copy-workspace-modules.test.ts`<br>`e2e/js/src/js-executor-node.test.ts`<br>`e2e/js/src/js-executor-prune-lockfile.test.ts`<br>`e2e/js/src/js-executor-swc.test.ts`<br>`e2e/js/src/js-executor-tsc.test.ts`<br>`e2e/js/src/js-generators.ts`<br>`e2e/js/src/js-packaging.test.ts`<br>`e2e/js/src/js-strip-types.test.ts`<br>`e2e/js/src/js-ts-solution.test.ts`<br>`e2e/lerna-smoke-tests/src/lerna-smoke-tests.test.ts`<br>`e2e/maven/src/maven-batch-v4.test.ts`<br>`e2e/maven/src/maven-batch.test.ts`<br>`e2e/maven/src/maven-name-overrides.test.ts`<br>`e2e/maven/src/maven.test.ts`<br>`e2e/maven/src/utils/create-maven-project.ts`<br>`e2e/next/src/next-appdir.test.ts`<br>`e2e/next/src/next-component-tests.test.ts`<br>`e2e/next/src/next-custom-server.test.ts`<br>`e2e/next/src/next-e2e-and-snapshots.test.ts`<br>`e2e/next/src/next-generation.test.ts`<br>`e2e/next/src/next-jest-config.test.ts`<br>`e2e/next/src/next-legacy.test.ts`<br>`e2e/next/src/next-playwright-standalone-eslint.test.ts`<br>`e2e/next/src/next-playwright.test.ts`<br>`e2e/next/src/next-storybook.test.ts`<br>`e2e/next/src/next-styles.test.ts`<br>`e2e/next/src/next-ts-solutions.test.ts`<br>`e2e/next/src/next-webpack.test.ts`<br>`e2e/next/src/utils.ts`<br>`e2e/node/src/node-docker.test.ts`<br>`e2e/node/src/node-esbuild.test.ts`<br>`e2e/node/src/node-esm-support.test.ts`<br>`e2e/node/src/node-server.test.ts`<br>`e2e/node/src/node-ts-solution-esbuild.test.ts`<br>`e2e/node/src/node-ts-solution.test.ts`<br>`e2e/node/src/node-webpack.test.ts`<br>`e2e/node/src/node.test.ts`<br>`e2e/nuxt/src/nuxt.test.ts`<br>`e2e/nx-init/src/nx-init-angular.test.ts`<br>`e2e/nx-init/src/nx-init-monorepo.test.ts`<br>`e2e/nx-init/src/nx-init-nest.test.ts`<br>`e2e/nx-init/src/nx-init-npm-repo.test.ts`<br>`e2e/nx-init/src/nx-init-react.test.ts`<br>`e2e/nx/src/affected-graph.test.ts`<br>`e2e/nx/src/cache.test.ts`<br>`e2e/nx/src/configure-ai-agents.test.ts`<br>`e2e/nx/src/extras.test.ts`<br>`e2e/nx/src/graph-ts-solution.test.ts`<br>`e2e/nx/src/import.test.ts`<br>`e2e/nx/src/invoke-runner.test.ts`<br>`e2e/nx/src/misc.test.ts`<br>`e2e/nx/src/nxw.test.ts`<br>`e2e/nx/src/run.test.ts`<br>`e2e/nx/src/watch.test.ts`<br>`e2e/nx/src/workspace-legacy.test.ts`<br>`e2e/nx/src/workspace.test.ts`<br>`e2e/playwright/src/playwright.test.ts`<br>`e2e/plugin/src/nx-plugin-ts-solution.test.ts`<br>`e2e/plugin/src/nx-plugin.test.ts`<br>`e2e/react-native/src/react-native-legacy.test.ts`<br>`e2e/react-native/src/react-native.test.ts`<br>`e2e/react/src/cypress-component-tests.test.ts`<br>`e2e/react/src/module-federation/core-rspack-basic-host-remote-generation.test.ts`<br>`e2e/react/src/module-federation/core-rspack-basic-playwright.test.ts`<br>`e2e/react/src/module-federation/core-rspack-name-and-root.test.ts`<br>`e2e/react/src/module-federation/core-rspack-query-params.test.ts`<br>`e2e/react/src/module-federation/core-webpack-basic-host-remote-generation.test.ts`<br>`e2e/react/src/module-federation/core-webpack-basic-playwright.test.ts`<br>`e2e/react/src/module-federation/core-webpack-name-and-root.test.ts`<br>`e2e/react/src/module-federation/core-webpack-query-params.test.ts`<br>`e2e/react/src/module-federation/core-webpack-ssr.test.ts`<br>`e2e/react/src/module-federation/dynamic-federation.rspack.test.ts`<br>`e2e/react/src/module-federation/dynamic-federation.webpack.test.ts`<br>`e2e/react/src/module-federation/federate-module.rspack.test.ts`<br>`e2e/react/src/module-federation/federate-module.webpack.test.ts`<br>`e2e/react/src/module-federation/independent-deployability.rspack.test.ts`<br>`e2e/react/src/module-federation/independent-deployability.webpack.test.ts`<br>`e2e/react/src/module-federation/misc-rspack-convert-to-rspack.test.ts`<br>`e2e/react/src/module-federation/misc-rspack-interoperability.test.ts`<br>`e2e/react/src/module-federation/ssr.rspack.test.ts`<br>`e2e/react/src/module-federation/ts-solution-mf.test.ts`<br>`e2e/react/src/module-federation/utils.ts`<br>`e2e/react/src/playwright.test.ts`<br>`e2e/react/src/react-package-legacy.test.ts`<br>`e2e/react/src/react-package.test.ts`<br>`e2e/react/src/react-router-ts-paths.test.ts`<br>`e2e/react/src/react-router-ts-solution.test.ts`<br>`e2e/react/src/react-rsbuild.test.ts`<br>`e2e/react/src/react-rspack.test.ts`<br>`e2e/react/src/react-ts-solution.test.ts`<br>`e2e/react/src/react-vite.test.ts`<br>`e2e/react/src/react-webpack.test.ts`<br>`e2e/react/src/react.test.ts`<br>`e2e/release/src/circular-dependencies.test.ts`<br>`e2e/release/src/conventional-commits-config.test.ts`<br>`e2e/release/src/conventional-commits-config.workspaces.test.ts`<br>`e2e/release/src/create-github-release.test.ts`<br>`e2e/release/src/custom-registries.test.ts`<br>`e2e/release/src/first-release.test.ts`<br>`e2e/release/src/independent-projects.test.ts`<br>`e2e/release/src/independent-projects.workspaces.test.ts`<br>`e2e/release/src/lock-file-updates.test.ts`<br>`e2e/release/src/multiple-release-branches.test.ts`<br>`e2e/release/src/nx-release-git-operations.test.ts`<br>`e2e/release/src/pre-version-command.test.ts`<br>`e2e/release/src/preserve-local-dependency-protocols.test.ts`<br>`e2e/release/src/preserve-matching-dependency-ranges.test.ts`<br>`e2e/release/src/private-js-packages.test.ts`<br>`e2e/release/src/release-tag-pattern.test.ts`<br>`e2e/release/src/release.test.ts`<br>`e2e/release/src/source-tag-selection.test.ts`<br>`e2e/release/src/utils.ts`<br>`e2e/release/src/version-plans-check.test.ts`<br>`e2e/release/src/version-plans-filtered-release.test.ts`<br>`e2e/release/src/version-plans-only-touched.test.ts`<br>`e2e/release/src/version-plans.test.ts`<br>`e2e/remix/src/nx-remix.test.ts`<br>`e2e/remix/src/remix-ts-solution.test.ts`<br>`e2e/rollup/src/rollup-legacy.test.ts`<br>`e2e/rollup/src/rollup.test.ts`<br>`e2e/rspack/tests/rspack.legacy.spec.ts`<br>`e2e/rspack/tests/rspack.spec.ts`<br>`e2e/storybook/src/storybook-angular.test.ts`<br>`e2e/storybook/src/storybook-nested.test.ts`<br>`e2e/storybook/src/storybook.test.ts`<br>`e2e/vite/src/vite-esm.test.ts`<br>`e2e/vite/src/vite-legacy.test.ts`<br>`e2e/vite/src/vite-ts-solution.test.ts`<br>`e2e/vite/src/vite.test.ts`<br>`e2e/vue/src/vue-storybook.test.ts`<br>`e2e/vue/src/vue-tailwind.test.ts`<br>`e2e/vue/src/vue-ts-solution.test.ts`<br>`e2e/vue/src/vue.test.ts`<br>`e2e/web/src/file-server.test.ts`<br>`e2e/web/src/web-legacy.test.ts`<br>`e2e/web/src/web-vite.test.ts`<br>`e2e/web/src/web.test.ts`<br>`e2e/webpack/src/webpack.legacy.test.ts`<br>`e2e/webpack/src/webpack.test.ts`<br>`e2e/workspace-create/src/create-nx-plugin.test.ts`<br>`e2e/workspace-create/src/create-nx-workspace-angular.test.ts`<br>`e2e/workspace-create/src/create-nx-workspace-base-templates.test.ts`<br>`e2e/workspace-create/src/create-nx-workspace-frameworks-next.test.ts`<br>`e2e/workspace-create/src/create-nx-workspace-frameworks-nuxt.test.ts`<br>`e2e/workspace-create/src/create-nx-workspace-frameworks-vue.test.ts`<br>`e2e/workspace-create/src/create-nx-workspace-npm.test.ts`<br>`e2e/workspace-create/src/create-nx-workspace-other-presets-basic.test.ts`<br>`e2e/workspace-create/src/create-nx-workspace-package-managers.test.ts`<br>`e2e/workspace-create/src/create-nx-workspace-react-template.test.ts`<br>`e2e/workspace-create/src/create-nx-workspace-react.test.ts`<br>`nx-dev/data-access-courses/src/lib/courses.api.ts`<br>`nx-dev/data-access-documents/src/lib/blog.api.ts`<br>`packages/angular-rspack/src/lib/plugins/loaders/hmr-accept.ts`<br>`packages/angular-rspack/src/lib/plugins/prerender-plugin.ts`<br>`packages/angular-rspack/src/lib/plugins/tools/render-worker.ts`<br>`packages/angular-rspack/src/lib/plugins/tools/routes-extractor-worker.ts`<br>`packages/angular-rspack/src/lib/utils/index-file/add-event-dispatch-contract.ts`<br>`packages/angular-rspack/src/lib/utils/postcss-configuration.ts`<br>`packages/angular/src/executors/ng-packagr-lite/ng-packagr-adjustments/ng-package/entry-point/write-bundles.transform.ts`<br>`packages/angular/src/generators/add-linting/add-linting.spec.ts`<br>`packages/angular/src/generators/application/application.spec.ts`<br>`packages/angular/src/generators/application/lib/add-proxy-config.ts`<br>`packages/angular/src/generators/application/lib/enable-strict-type-checking.ts`<br>`packages/angular/src/generators/application/lib/update-tsconfig-files.ts`<br>`packages/angular/src/generators/component/component.spec.ts`<br>`packages/angular/src/generators/convert-to-application-executor/convert-to-application-executor.spec.ts`<br>`packages/angular/src/generators/convert-to-application-executor/convert-to-application-executor.ts`<br>`packages/angular/src/generators/convert-to-rspack/convert-to-rspack.spec.ts`<br>`packages/angular/src/generators/convert-to-rspack/convert-to-rspack.ts`<br>`packages/angular/src/generators/convert-to-rspack/lib/update-tsconfig.ts`<br>`packages/angular/src/generators/cypress-component-configuration/cypress-component-configuration.spec.ts`<br>`packages/angular/src/generators/directive/directive.spec.ts`<br>`packages/angular/src/generators/federate-module/lib/add-file-to-remote-tsconfig.ts`<br>`packages/angular/src/generators/federate-module/lib/add-path-to-ts-config.ts`<br>`packages/angular/src/generators/host/host.spec.ts`<br>`packages/angular/src/generators/init/init.spec.ts`<br>`packages/angular/src/generators/library-secondary-entry-point/lib/add-path-mapping.ts`<br>`packages/angular/src/generators/library-secondary-entry-point/lib/normalize-options.ts`<br>`packages/angular/src/generators/library-secondary-entry-point/lib/update-tsconfig-included-files.ts`<br>`packages/angular/src/generators/library-secondary-entry-point/library-secondary-entry-point.spec.ts`<br>`packages/angular/src/generators/library/lib/add-project.ts`<br>`packages/angular/src/generators/library/lib/update-lib-package-npm-scope.ts`<br>`packages/angular/src/generators/library/lib/update-tsconfig-files.ts`<br>`packages/angular/src/generators/library/library.spec.ts`<br>`packages/angular/src/generators/move/lib/update-ng-package.ts`<br>`packages/angular/src/generators/move/move.spec.ts`<br>`packages/angular/src/generators/ng-add/migrate-from-angular-cli.spec.ts`<br>`packages/angular/src/generators/ng-add/migrate-from-angular-cli.ts`<br>`packages/angular/src/generators/ng-add/migrators/builders/angular-devkit-ng-packagr.migrator.ts`<br>`packages/angular/src/generators/ng-add/migrators/builders/angular-eslint-lint.migrator.ts`<br>`packages/angular/src/generators/ng-add/migrators/migrator.ts`<br>`packages/angular/src/generators/ng-add/migrators/projects/app.migrator.spec.ts`<br>`packages/angular/src/generators/ng-add/migrators/projects/app.migrator.ts`<br>`packages/angular/src/generators/ng-add/migrators/projects/e2e.migrator.spec.ts`<br>`packages/angular/src/generators/ng-add/migrators/projects/e2e.migrator.ts`<br>`packages/angular/src/generators/ng-add/migrators/projects/lib.migrator.spec.ts`<br>`packages/angular/src/generators/ng-add/utilities/dependencies.ts`<br>`packages/angular/src/generators/ng-add/utilities/projects.ts`<br>`packages/angular/src/generators/ng-add/utilities/workspace.ts`<br>`packages/angular/src/generators/ngrx-feature-store/lib/normalize-options.ts`<br>`packages/angular/src/generators/ngrx-feature-store/ngrx-feature-store.spec.ts`<br>`packages/angular/src/generators/ngrx-root-store/ngrx-root-store.spec.ts`<br>`packages/angular/src/generators/ngrx/lib/normalize-options.ts`<br>`packages/angular/src/generators/pipe/pipe.spec.ts`<br>`packages/angular/src/generators/remote/remote.spec.ts`<br>`packages/angular/src/generators/scam-directive/scam-directive.spec.ts`<br>`packages/angular/src/generators/scam-pipe/scam-pipe.spec.ts`<br>`packages/angular/src/generators/scam/scam.spec.ts`<br>`packages/angular/src/generators/setup-mf/lib/add-remote-to-host.ts`<br>`packages/angular/src/generators/setup-mf/lib/move-angular-plugin-to-dependencies.ts`<br>`packages/angular/src/generators/setup-mf/lib/update-tsconfig.ts`<br>`packages/angular/src/generators/setup-mf/setup-mf.spec.ts`<br>`packages/angular/src/generators/setup-ssr/lib/generate-server-ts-config.ts`<br>`packages/angular/src/generators/setup-ssr/setup-ssr.spec.ts`<br>`packages/angular/src/generators/setup-tailwind/lib/detect-tailwind-installed-version.ts`<br>`packages/angular/src/generators/setup-tailwind/setup-tailwind.application.spec.ts`<br>`packages/angular/src/generators/setup-tailwind/setup-tailwind.library.spec.ts`<br>`packages/angular/src/generators/storybook-configuration/storybook-configuration.spec.ts`<br>`packages/angular/src/generators/utils/add-jest.ts`<br>`packages/angular/src/generators/utils/add-vitest.ts`<br>`packages/angular/src/generators/utils/ensure-angular-dependencies.spec.ts`<br>`packages/angular/src/generators/utils/ensure-angular-dependencies.ts`<br>`packages/angular/src/generators/utils/entry-point.ts`<br>`packages/angular/src/generators/utils/storybook-ast/entry-point.ts`<br>`packages/angular/src/generators/utils/update-app-editor-tsconfig-excluded-files.ts`<br>`packages/angular/src/generators/utils/update-project-root-tsconfig.ts`<br>`packages/angular/src/generators/utils/version-utils.spec.ts`<br>`packages/angular/src/migrations/update-17-1-0/browser-target-to-build-target.spec.ts`<br>`packages/angular/src/migrations/update-17-1-0/replace-nguniversal-builders.spec.ts`<br>`packages/angular/src/migrations/update-17-1-0/replace-nguniversal-engines.spec.ts`<br>`packages/angular/src/migrations/update-17-1-0/replace-nguniversal-engines.ts`<br>`packages/angular/src/migrations/update-17-1-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-17-1-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-17-2-0/rename-webpack-dev-server.spec.ts`<br>`packages/angular/src/migrations/update-17-3-0/add-autoprefixer-dependency.spec.ts`<br>`packages/angular/src/migrations/update-17-3-0/add-browser-sync-dependency.spec.ts`<br>`packages/angular/src/migrations/update-17-3-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-17-3-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-18-1-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-18-1-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-18-2-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-18-2-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-19-1-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-19-1-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-19-2-1/add-typescript-eslint-utils.spec.ts`<br>`packages/angular/src/migrations/update-19-5-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-19-5-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-19-6-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-19-6-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-20-2-0/remove-tailwind-config-from-ng-packagr-executors.spec.ts`<br>`packages/angular/src/migrations/update-20-2-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-20-2-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-20-4-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-20-4-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-20-5-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-20-5-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-21-0-0/change-data-persistence-operators-imports-to-ngrx-router-store-data-persistence.ts`<br>`packages/angular/src/migrations/update-21-2-0/migrate-provide-server-rendering-import.spec.ts`<br>`packages/angular/src/migrations/update-21-2-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-21-2-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-21-2-0/update-module-resolution.spec.ts`<br>`packages/angular/src/migrations/update-21-2-0/update-module-resolution.ts`<br>`packages/angular/src/migrations/update-21-3-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-21-3-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-21-5-0/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-21-5-0/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-21-5-0/utils/karma-config-comparer.ts`<br>`packages/angular/src/migrations/update-21-6-1/update-angular-cli.spec.ts`<br>`packages/angular/src/migrations/update-21-6-1/update-angular-cli.ts`<br>`packages/angular/src/migrations/update-22-3-0/set-isolated-modules.spec.ts`<br>`packages/angular/src/migrations/update-22-3-0/set-isolated-modules.ts`<br>`packages/angular/src/migrations/update-22-3-0/update-module-resolution.spec.ts`<br>`packages/angular/src/migrations/update-22-3-0/update-module-resolution.ts`<br>`packages/angular/src/migrations/update-22-3-0/update-ssr-webpack-config.spec.ts`<br>`packages/angular/src/migrations/update-22-3-0/update-ssr-webpack-config.ts`<br>`packages/angular/src/migrations/update-22-3-0/update-typescript-lib.spec.ts`<br>`packages/angular/src/migrations/update-22-3-0/update-typescript-lib.ts`<br>`packages/angular/src/utils/nx-devkit/ast-utils.spec.ts`<br>`packages/angular/src/utils/nx-devkit/testing.ts`<br>`packages/cypress/src/generators/base-setup/base-setup.ts`<br>`packages/cypress/src/generators/component-configuration/component-configuration.spec.ts`<br>`packages/cypress/src/generators/component-configuration/component-configuration.ts`<br>`packages/cypress/src/generators/configuration/configuration.spec.ts`<br>`packages/cypress/src/generators/configuration/configuration.ts`<br>`packages/cypress/src/generators/init/init.spec.ts`<br>`packages/cypress/src/generators/migrate-to-cypress-11/conversion.util.ts`<br>`packages/cypress/src/generators/migrate-to-cypress-11/migrate-to-cypress-11.ts`<br>`packages/cypress/src/migrations/update-20-8-0/update-component-testing-mount-imports.spec.ts`<br>`packages/cypress/src/migrations/update-21-0-0/remove-tsconfig-and-copy-files-options-from-cypress-executor.spec.ts`<br>`packages/cypress/src/migrations/update-22-1-0/update-angular-component-testing-support.spec.ts`<br>`packages/detox/src/generators/application/application.spec.ts`<br>`packages/detox/src/generators/init/init.spec.ts`<br>`packages/detox/src/migrations/update-22-0-0/remove-config-plugins-detox-for-expo-54.spec.ts`<br>`packages/detox/src/migrations/update-22-0-0/remove-config-plugins-detox-for-expo-54.ts`<br>`packages/devkit/src/generators/format-files.ts`<br>`packages/devkit/src/generators/project-name-and-root-utils.spec.ts`<br>`packages/devkit/src/generators/project-name-and-root-utils.ts`<br>`packages/devkit/src/generators/update-ts-configs-to-js.ts`<br>`packages/devkit/src/utils/add-plugin.spec.ts`<br>`packages/devkit/src/utils/add-plugin.ts`<br>`packages/devkit/src/utils/catalog/index.ts`<br>`packages/devkit/src/utils/package-json.spec.ts`<br>`packages/devkit/src/utils/package-json.ts`<br>`packages/devkit/src/utils/replace-package.spec.ts`<br>`packages/devkit/src/utils/replace-package.ts`<br>`packages/esbuild/src/generators/configuration/configuration.ts`<br>`packages/esbuild/src/generators/init/init.spec.ts`<br>`packages/eslint/src/generators/convert-to-flat-config/converters/json-converter.spec.ts`<br>`packages/eslint/src/generators/convert-to-flat-config/generator.spec.ts`<br>`packages/eslint/src/generators/convert-to-flat-config/generator.ts`<br>`packages/eslint/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/eslint/src/generators/init/init-migration.ts`<br>`packages/eslint/src/generators/init/init.spec.ts`<br>`packages/eslint/src/generators/init/init.ts`<br>`packages/eslint/src/generators/lint-project/lint-project-convert-monorepo.spec.ts`<br>`packages/eslint/src/generators/lint-project/lint-project.spec.ts`<br>`packages/eslint/src/generators/lint-project/lint-project.ts`<br>`packages/eslint/src/generators/utils/eslint-file.spec.ts`<br>`packages/eslint/src/generators/utils/eslint-file.ts`<br>`packages/eslint/src/generators/workspace-rules-project/workspace-rules-project.spec.ts`<br>`packages/eslint/src/generators/workspace-rules-project/workspace-rules-project.ts`<br>`packages/eslint/src/migrations/update-20-2-0/update-typescript-eslint-v8-13-0.spec.ts`<br>`packages/expo/src/generators/application/application.spec.ts`<br>`packages/expo/src/generators/application/lib/add-project.ts`<br>`packages/expo/src/generators/init/init.spec.ts`<br>`packages/expo/src/generators/library/library.spec.ts`<br>`packages/expo/src/generators/library/library.ts`<br>`packages/expo/src/migrations/update-21-4-0/remove-deprecated-deps.ts`<br>`packages/expo/src/migrations/update-21-4-0/update-splash-screen-config.spec.ts`<br>`packages/expo/src/migrations/update-21-4-0/update-splash-screen-config.ts`<br>`packages/expo/src/migrations/update-22-2-0/add-expo-system-ui.ts`<br>`packages/expo/src/migrations/update-22-2-0/update-jest-for-expo-54.ts`<br>`packages/expo/src/utils/update-tsconfig-files.ts`<br>`packages/express/src/generators/application/application.spec.ts`<br>`packages/express/src/generators/application/application.ts`<br>`packages/express/src/generators/init/init.spec.ts`<br>`packages/jest/src/generators/configuration/configuration.spec.ts`<br>`packages/jest/src/generators/configuration/lib/ensure-dependencies.spec.ts`<br>`packages/jest/src/generators/configuration/lib/update-tsconfig.ts`<br>`packages/jest/src/generators/configuration/lib/update-vscode-recommended-extensions.spec.ts`<br>`packages/jest/src/generators/configuration/lib/update-vscode-recommended-extensions.ts`<br>`packages/jest/src/generators/convert-to-inferred/convert-to-inferred.spec.ts`<br>`packages/jest/src/generators/init/init.spec.ts`<br>`packages/jest/src/migrations/update-21-0-0/remove-tsconfig-option-from-jest-executor.spec.ts`<br>`packages/jest/src/migrations/update-21-3-0/rename-test-path-pattern.spec.ts`<br>`packages/jest/src/migrations/update-22-2-0/convert-jest-config-to-cjs.spec.ts`<br>`packages/jest/src/migrations/update-22-2-0/convert-jest-config-to-cjs.ts`<br>`packages/jest/src/utils/config/config-file.ts`<br>`packages/js/src/executors/node/node.impl.ts`<br>`packages/js/src/generators/convert-to-swc/convert-to-swc.spec.ts`<br>`packages/js/src/generators/convert-to-swc/convert-to-swc.ts`<br>`packages/js/src/generators/init/init.spec.ts`<br>`packages/js/src/generators/init/init.ts`<br>`packages/js/src/generators/library/library.spec.ts`<br>`packages/js/src/generators/library/library.ts`<br>`packages/js/src/generators/library/utils/add-release-config.spec.ts`<br>`packages/js/src/generators/setup-build/generator.ts`<br>`packages/js/src/generators/setup-prettier/generator.spec.ts`<br>`packages/js/src/generators/setup-verdaccio/generator.spec.ts`<br>`packages/js/src/generators/setup-verdaccio/generator.ts`<br>`packages/js/src/generators/typescript-sync/typescript-sync.spec.ts`<br>`packages/js/src/migrations/update-21-5-0/migrate-development-custom-condition.spec.ts`<br>`packages/js/src/migrations/update-21-5-0/migrate-development-custom-condition.ts`<br>`packages/js/src/migrations/update-22-0-0/remove-external-options-from-js-executors.spec.ts`<br>`packages/js/src/migrations/update-22-1-0/remove-redundant-ts-project-references.spec.ts`<br>`packages/js/src/release/version-actions.ts`<br>`packages/js/src/utils/add-local-registry-scripts.ts`<br>`packages/js/src/utils/buildable-libs-utils.ts`<br>`packages/js/src/utils/find-npm-dependencies.ts`<br>`packages/js/src/utils/package-json/get-npm-scope.ts`<br>`packages/js/src/utils/package-json/sort-fields.ts`<br>`packages/js/src/utils/package-json/update-package-json.ts`<br>`packages/js/src/utils/package-manager-workspaces.ts`<br>`packages/js/src/utils/prettier.ts`<br>`packages/js/src/utils/typescript/create-ts-config.spec.ts`<br>`packages/js/src/utils/typescript/create-ts-config.ts`<br>`packages/js/src/utils/typescript/ts-config.ts`<br>`packages/js/src/utils/typescript/ts-solution-setup.ts`<br>`packages/nest/src/generators/application/application.spec.ts`<br>`packages/nest/src/generators/application/lib/update-tsconfig.ts`<br>`packages/nest/src/generators/library/lib/update-tsconfig.ts`<br>`packages/nest/src/generators/library/library.spec.ts`<br>`packages/nest/src/generators/library/library.ts`<br>`packages/next/src/generators/application/application.spec.ts`<br>`packages/next/src/generators/application/application.ts`<br>`packages/next/src/generators/application/lib/add-jest.ts`<br>`packages/next/src/generators/application/lib/add-linting.spec.ts`<br>`packages/next/src/generators/application/lib/create-application-files.ts`<br>`packages/next/src/generators/application/lib/update-cypress-tsconfig.ts`<br>`packages/next/src/generators/custom-server/custom-server.spec.ts`<br>`packages/next/src/generators/custom-server/custom-server.ts`<br>`packages/next/src/generators/cypress-component-configuration/cypress-component-configuration.spec.ts`<br>`packages/next/src/generators/init/init.spec.ts`<br>`packages/next/src/generators/init/init.ts`<br>`packages/next/src/generators/library/library.spec.ts`<br>`packages/next/src/generators/library/library.ts`<br>`packages/next/src/generators/setup-tailwind/setup-tailwind.spec.ts`<br>`packages/next/src/utils/add-swc-to-custom-server.ts`<br>`packages/node/src/generators/application/application.spec.ts`<br>`packages/node/src/generators/application/application.ts`<br>`packages/node/src/generators/application/lib/add-dependencies.ts`<br>`packages/node/src/generators/e2e-project/e2e-project.spec.ts`<br>`packages/node/src/generators/e2e-project/e2e-project.ts`<br>`packages/node/src/generators/init/init.spec.ts`<br>`packages/node/src/generators/library/library.spec.ts`<br>`packages/node/src/generators/library/library.ts`<br>`packages/node/src/utils/vscode-debug-config.ts`<br>`packages/nuxt/src/generators/application/application.spec.ts`<br>`packages/nuxt/src/generators/application/lib/add-vitest.ts`<br>`packages/nuxt/src/generators/init/init.spec.ts`<br>`packages/nuxt/src/generators/storybook-configuration/configuration.ts`<br>`packages/nuxt/src/migrations/update-18-1-0/add-include-tsconfig.ts`<br>`packages/nuxt/src/utils/version-utils.spec.ts`<br>`packages/nx/src/internal-testing-utils/temp-fs.ts`<br>`packages/nx/src/project-graph/utils/retrieve-workspace-files.spec.ts`<br>`packages/nx/src/tasks-runner/cache.ts`<br>`packages/nx/src/tasks-runner/default-tasks-runner.ts`<br>`packages/playwright/src/generators/configuration/configuration.spec.ts`<br>`packages/playwright/src/generators/configuration/configuration.ts`<br>`packages/plugin/src/generators/create-package/create-package.spec.ts`<br>`packages/plugin/src/generators/create-package/create-package.ts`<br>`packages/plugin/src/generators/e2e-project/e2e.spec.ts`<br>`packages/plugin/src/generators/e2e-project/e2e.ts`<br>`packages/plugin/src/generators/executor/executor.spec.ts`<br>`packages/plugin/src/generators/executor/executor.ts`<br>`packages/plugin/src/generators/generator/generator.spec.ts`<br>`packages/plugin/src/generators/generator/generator.ts`<br>`packages/plugin/src/generators/lint-checks/generator.spec.ts`<br>`packages/plugin/src/generators/lint-checks/generator.ts`<br>`packages/plugin/src/generators/migration/migration.spec.ts`<br>`packages/plugin/src/generators/migration/migration.ts`<br>`packages/plugin/src/generators/plugin/plugin.spec.ts`<br>`packages/plugin/src/generators/plugin/plugin.ts`<br>`packages/plugin/src/generators/preset/generator.spec.ts`<br>`packages/plugin/src/generators/preset/generator.ts`<br>`packages/plugin/src/utils/has-generator.ts`<br>`packages/plugin/src/utils/testing-utils/utils.ts`<br>`packages/react-native/src/generators/application/application.spec.ts`<br>`packages/react-native/src/generators/application/application.ts`<br>`packages/react-native/src/generators/application/lib/add-project.ts`<br>`packages/react-native/src/generators/init/init.spec.ts`<br>`packages/react-native/src/generators/library/library.spec.ts`<br>`packages/react-native/src/generators/library/library.ts`<br>`packages/react-native/src/migrations/update-21-4-0/remove-deprecated-deps.ts`<br>`packages/react/src/generators/application/application.spec.ts`<br>`packages/react/src/generators/application/application.ts`<br>`packages/react/src/generators/application/lib/add-jest.ts`<br>`packages/react/src/generators/application/lib/add-linting.ts`<br>`packages/react/src/generators/application/lib/add-project.ts`<br>`packages/react/src/generators/application/lib/create-application-files.ts`<br>`packages/react/src/generators/application/lib/update-jest-config.ts`<br>`packages/react/src/generators/component/component.spec.ts`<br>`packages/react/src/generators/federate-module/federate-module.ts`<br>`packages/react/src/generators/host/host.rspack.spec.ts`<br>`packages/react/src/generators/host/host.ts`<br>`packages/react/src/generators/host/host.webpack.spec.ts`<br>`packages/react/src/generators/host/lib/update-module-federation-tsconfig.ts`<br>`packages/react/src/generators/init/init.spec.ts`<br>`packages/react/src/generators/library/library.spec.ts`<br>`packages/react/src/generators/redux/redux.spec.ts`<br>`packages/react/src/generators/redux/redux.ts`<br>`packages/react/src/generators/remote/lib/setup-package-json-exports-for-remote.ts`<br>`packages/react/src/generators/remote/lib/update-host-with-remote.ts`<br>`packages/react/src/generators/remote/remote.rspack.spec.ts`<br>`packages/react/src/generators/remote/remote.ts`<br>`packages/react/src/generators/remote/remote.webpack.spec.ts`<br>`packages/react/src/generators/setup-ssr/setup-ssr.spec.ts`<br>`packages/react/src/generators/setup-tailwind/setup-tailwind.spec.ts`<br>`packages/react/src/migrations/update-21-0-0/update-babel-loose.ts`<br>`packages/react/src/utils/create-ts-config.ts`<br>`packages/remix/src/executors/build/build.impl.ts`<br>`packages/remix/src/generators/application/application.impl.spec.ts`<br>`packages/remix/src/generators/application/application.impl.ts`<br>`packages/remix/src/generators/application/lib/ignore-vite-temp-files.ts`<br>`packages/remix/src/generators/application/lib/update-unit-test-config.ts`<br>`packages/remix/src/generators/init/init.spec.ts`<br>`packages/remix/src/generators/library/lib/add-tsconfig-entry-points.ts`<br>`packages/remix/src/generators/library/lib/update-buildable-config.ts`<br>`packages/remix/src/generators/library/library.impl.spec.ts`<br>`packages/remix/src/generators/setup-tailwind/setup-tailwind.impl.spec.ts`<br>`packages/remix/src/generators/setup/setup.impl.ts`<br>`packages/rollup/src/generators/configuration/configuration.legacy.spec.ts`<br>`packages/rollup/src/generators/configuration/configuration.spec.ts`<br>`packages/rollup/src/generators/configuration/configuration.ts`<br>`packages/rollup/src/generators/init/init.spec.ts`<br>`packages/rollup/src/utils/ensure-dependencies.spec.ts`<br>`packages/rspack/src/generators/convert-to-inferred/utils/serve-post-target-transformer.ts`<br>`packages/rspack/src/migrations/update-22-0-0/remove-deprecated-options.ts`<br>`packages/storybook/src/generators/configuration/configuration-nested.spec.ts`<br>`packages/storybook/src/generators/configuration/configuration.spec.ts`<br>`packages/storybook/src/generators/configuration/lib/edit-root-tsconfig.ts`<br>`packages/storybook/src/generators/configuration/lib/ensure-dependencies.ts`<br>`packages/storybook/src/generators/configuration/lib/util-functions.ts`<br>`packages/storybook/src/generators/convert-to-inferred/lib/utils.ts`<br>`packages/storybook/src/generators/init/init.spec.ts`<br>`packages/storybook/src/generators/init/init.ts`<br>`packages/storybook/src/generators/migrate-10/migrate-10.ts`<br>`packages/storybook/src/generators/migrate-8/helper-functions.ts`<br>`packages/storybook/src/generators/migrate-8/migrate-8.ts`<br>`packages/storybook/src/generators/migrate-9/helper-functions.ts`<br>`packages/storybook/src/generators/migrate-9/migrate-9.ts`<br>`packages/storybook/src/migrations/update-22-1-0/migrate-to-storybook-10.spec.ts`<br>`packages/vite/src/generators/configuration/configuration.spec.ts`<br>`packages/vite/src/generators/configuration/configuration.ts`<br>`packages/vite/src/generators/init/init.spec.ts`<br>`packages/vite/src/generators/init/lib/utils.ts`<br>`packages/vite/src/generators/vitest/vitest.spec.ts`<br>`packages/vite/src/migrations/update-20-5-0/install-jiti.spec.ts`<br>`packages/vite/src/migrations/update-22-2-0/migrate-vitest-to-vitest-package.spec.ts`<br>`packages/vite/src/migrations/update-22-2-0/migrate-vitest-to-vitest-package.ts`<br>`packages/vite/src/utils/ensure-dependencies.spec.ts`<br>`packages/vite/src/utils/generator-utils.spec.ts`<br>`packages/vite/src/utils/generator-utils.ts`<br>`packages/vite/src/utils/ignore-vite-temp-files.ts`<br>`packages/vitest/src/generators/configuration/configuration.ts`<br>`packages/vitest/src/utils/generator-utils.ts`<br>`packages/vitest/src/utils/ignore-vitest-temp-files.ts`<br>`packages/vue/src/generators/application/application.spec.ts`<br>`packages/vue/src/generators/init/init.spec.ts`<br>`packages/vue/src/generators/library/library.spec.ts`<br>`packages/vue/src/generators/library/library.ts`<br>`packages/vue/src/generators/setup-tailwind/setup-tailwind.spec.ts`<br>`packages/vue/src/utils/create-ts-config.ts`<br>`packages/web/src/generators/application/application.spec.ts`<br>`packages/web/src/generators/application/application.ts`<br>`packages/web/src/generators/init/init.spec.ts`<br>`packages/webpack/src/generators/convert-to-inferred/utils/serve-post-target-transformer.ts`<br>`packages/webpack/src/generators/init/init.legacy.spec.ts`<br>`packages/webpack/src/generators/init/init.spec.ts`<br>`packages/webpack/src/utils/fs.ts`<br>`packages/workspace/src/generators/ci-workflow/ci-workflow.spec.ts`<br>`packages/workspace/src/generators/ci-workflow/ci-workflow.ts`<br>`packages/workspace/src/generators/convert-to-monorepo/convert-to-monorepo.from-nx-init.spec.ts`<br>`packages/workspace/src/generators/convert-to-monorepo/convert-to-monorepo.ts`<br>`packages/workspace/src/generators/convert-to-nx-project/convert-to-nx-project.ts`<br>`packages/workspace/src/generators/move/lib/normalize-schema.spec.ts`<br>`packages/workspace/src/generators/move/lib/update-cypress-config.spec.ts`<br>`packages/workspace/src/generators/move/lib/update-eslint-config.spec.ts`<br>`packages/workspace/src/generators/move/lib/update-imports.spec.ts`<br>`packages/workspace/src/generators/move/lib/update-imports.ts`<br>`packages/workspace/src/generators/move/lib/update-package-json.spec.ts`<br>`packages/workspace/src/generators/move/lib/update-package-json.ts`<br>`packages/workspace/src/generators/move/lib/update-project-root-files.ts`<br>`packages/workspace/src/generators/move/move.spec.ts`<br>`packages/workspace/src/generators/new/generate-workspace-files.spec.ts`<br>`packages/workspace/src/generators/new/generate-workspace-files.ts`<br>`packages/workspace/src/generators/new/new.spec.ts`<br>`packages/workspace/src/generators/npm-package/npm-package.spec.ts`<br>`packages/workspace/src/generators/remove/lib/update-tsconfig.spec.ts`<br>`packages/workspace/src/generators/remove/lib/update-tsconfig.ts`<br>`packages/workspace/src/utilities/fileutils.ts`<br>`packages/workspace/src/utilities/get-import-path.ts`<br>`packages/workspace/src/utilities/package-manager-workspaces.ts`<br>`packages/workspace/src/utilities/typescript/ts-solution-setup.ts`<br>`packages/workspace/src/utils/ts-solution-setup.ts`<br>`tools/workspace-plugin/src/executors/legacy-post-build/executor.ts`<br>`tools/workspace-plugin/src/generators/bump-maven-version/generator.spec.ts`<br>`tools/workspace-plugin/src/generators/bump-maven-version/generator.ts`<br>`tools/workspace-plugin/src/generators/create-nodes-plugin/generator.ts`<br>`tools/workspace-plugin/src/generators/remove-migrations/generator.ts` |

</details>

## Where peers win

Generated from the scorer's `wherePeersWin` output: every metric cell, the arm or arms leading it, and each arm's value.

| Metric cell | Leading arm(s) | `devscout-base` | `devscout-head` | `crg` |
| --- | --- | --- | --- | --- |
| refs recall (pooled) | `devscout-head` | 0.000 | 0.652 | 0.478 |
| tests recall (pooled) | `devscout-head` | 0.000 | 0.333 | 0.222 |
| refs recall, FileMapCache | `devscout-head` | 0.000 | 0.750 | 0.000 |
| tests recall, FileMapCache | `devscout-head` | 0.000 | 0.500 | 0.000 |
| refs recall, Not | none (no truth) | n/a | n/a | n/a |
| tests recall, Not | none (no truth) | n/a | n/a | n/a |
| refs recall, ReleaseGraph | `devscout-head` | 0.000 | 1.000 | 0.000 |
| tests recall, ReleaseGraph | `crg`, `devscout-head` | 0.000 | 1.000 | 1.000 |
| refs recall, checkFilesMatchingPatternExist | `crg` | 0.000 | 0.000 | 1.000 |
| tests recall, checkFilesMatchingPatternExist | `crg`, `devscout-base`, `devscout-head` | 0.000 | 0.000 | 0.000 |
| refs recall, getReactDependenciesVersionsToInstall | `crg` | 0.000 | 0.667 | 1.000 |
| tests recall, getReactDependenciesVersionsToInstall | `crg`, `devscout-head` | 0.000 | 1.000 | 1.000 |
| impact precision depth 1, declaring:packages/nx/src/command-line/release/utils/release-graph.ts | `devscout-head` | n/a | 1.000 | 0.577 |
| impact precision depth 1, declaring:packages/nx/src/project-graph/nx-deps-cache.ts | `devscout-head` | n/a | 1.000 | 0.375 |
| impact precision depth 1, diff | `devscout-head` | n/a | 1.000 | 0.692 |

Cells a peer leads or ties:

| Metric cell | Leading arm(s) | `devscout-base` | `devscout-head` | `crg` |
| --- | --- | --- | --- | --- |
| tests recall, ReleaseGraph | `crg`, `devscout-head` | 0.000 | 1.000 | 1.000 |
| refs recall, checkFilesMatchingPatternExist | `crg` | 0.000 | 0.000 | 1.000 |
| tests recall, checkFilesMatchingPatternExist | `crg`, `devscout-base`, `devscout-head` | 0.000 | 0.000 | 0.000 |
| refs recall, getReactDependenciesVersionsToInstall | `crg` | 0.000 | 0.667 | 1.000 |
| tests recall, getReactDependenciesVersionsToInstall | `crg`, `devscout-head` | 0.000 | 1.000 | 1.000 |

## Manifest check

Every file `bench/truth/typescript/manifest.json` hashed at pre-registration, checked against the file as rendered. A code entry may change by a disclosed scorer fix; a registered input may not.

| File | Kind | Manifest sha256 | Status |
| --- | --- | --- | --- |
| `../../peers/code-review-graph/install.sh` | code | `3159c4d18cc5c85e` | differs |
| `../../peers/code-review-graph/requirements.in` | registered input | `bc9915ee1ed4aad8` | matches |
| `../../peers/code-review-graph/requirements.txt` | registered input | `a757ac4a9cc2cc2c` | matches |
| `../../test_ts_parity.py` | code | `7050e3266a377c54` | differs |
| `../../ts-parity.sh` | code | `376f739a7fb809ee` | differs |
| `../../ts_parity.py` | code | `214424d8ca7935a3` | differs |
| `adjudication.json` | registered input | `cc3cfb8092d59077` | matches |
| `flags.json` | registered input | `250e645090aae317` | matches |
| `preregistration.md` | registered input | `0e38b09a726950cc` | matches |
| `seeds.json` | registered input | `80db9fa3ca9623fb` | matches |
| `templates.tsv` | registered input | `6ff8ab1b886f9e83` | matches |
| `truth-raw.json` | registered input | `a0d3972149202263` | matches |
| `truth-sealed.json` | registered input | `c645f002f8d58a5e` | matches |

| Pin | Registered | Status |
| --- | --- | --- |
| `bench/corpus.lock` `[typescript]` `sha` | `1ce5e91f5ec13cf8812f3e67e1fae33079336876` | matches |

## Scorer-fix disclosure

Scored before: `bench/ts_parity.py` as pre-registered (its manifest sha256 `214424d8ca7935a3`). Scored after: the committed scorer (sha256 `671b69ac081e4189`). Both read the same stored arm outputs with the same arguments.

| Fix | Change |
| --- | --- |
| `relative()` | a peer answer path outside the corpus root is refused instead of kept as spelled |
| `load_answers()` | a run that exits outside its arm's answer codes, or whose payload status is not an answer, answers nothing |
| `gate()` | an impact check whose answer is missing or failed fails instead of being dropped |
| `registered_answers()` | a registered invocation missing from the record is scored as failed |
| `run_record_problems()` | a record of another arm, another corpus revision, or an unregistered or repeated invocation is refused |
| `evidence()` | the run summary, the impact answer totals and the miss and extra classes are added; no figure or gate check reads them |

**Registered figures and gate checks equal before and after: 105 of 105.**

<details><summary>Every registered figure and gate check, before and after</summary>

| Figure | Before | After | Status |
| --- | --- | --- | --- |
| devscout-base refs recall, sealed, ReleaseGraph | 0/8 (0.000) | 0/8 (0.000) | equal |
| devscout-base refs recall, sealed, getReactDependenciesVersionsToInstall | 0/6 (0.000) | 0/6 (0.000) | equal |
| devscout-base refs recall, sealed, checkFilesMatchingPatternExist | 0/5 (0.000) | 0/5 (0.000) | equal |
| devscout-base refs recall, sealed, FileMapCache | 0/4 (0.000) | 0/4 (0.000) | equal |
| devscout-base refs recall, sealed, Not | 0/0 (n/a) | 0/0 (n/a) | equal |
| devscout-base refs recall, sealed, pooled | 0/23 (0.000) | 0/23 (0.000) | equal |
| devscout-base tests recall, sealed, ReleaseGraph | 0/1 (0.000) | 0/1 (0.000) | equal |
| devscout-base tests recall, sealed, getReactDependenciesVersionsToInstall | 0/1 (0.000) | 0/1 (0.000) | equal |
| devscout-base tests recall, sealed, checkFilesMatchingPatternExist | 0/5 (0.000) | 0/5 (0.000) | equal |
| devscout-base tests recall, sealed, FileMapCache | 0/2 (0.000) | 0/2 (0.000) | equal |
| devscout-base tests recall, sealed, Not | 0/0 (n/a) | 0/0 (n/a) | equal |
| devscout-base tests recall, sealed, pooled | 0/9 (0.000) | 0/9 (0.000) | equal |
| devscout-base impact precision depth 1, sealed, declaring:packages/nx/src/command-line/release/utils/release-graph.ts | n/a (no rows) | n/a (no rows) | equal |
| devscout-base impact precision depth 1, sealed, declaring:packages/nx/src/project-graph/nx-deps-cache.ts | n/a (no rows) | n/a (no rows) | equal |
| devscout-base impact precision depth 1, sealed, diff | n/a (no rows) | n/a (no rows) | equal |
| devscout-base refs recall, raw, ReleaseGraph | 0/9 (0.000) | 0/9 (0.000) | equal |
| devscout-base refs recall, raw, getReactDependenciesVersionsToInstall | 0/6 (0.000) | 0/6 (0.000) | equal |
| devscout-base refs recall, raw, checkFilesMatchingPatternExist | 0/5 (0.000) | 0/5 (0.000) | equal |
| devscout-base refs recall, raw, FileMapCache | 0/4 (0.000) | 0/4 (0.000) | equal |
| devscout-base refs recall, raw, Not | 0/35 (0.000) | 0/35 (0.000) | equal |
| devscout-base refs recall, raw, pooled | 0/59 (0.000) | 0/59 (0.000) | equal |
| devscout-base tests recall, raw, ReleaseGraph | 0/2 (0.000) | 0/2 (0.000) | equal |
| devscout-base tests recall, raw, getReactDependenciesVersionsToInstall | 0/1 (0.000) | 0/1 (0.000) | equal |
| devscout-base tests recall, raw, checkFilesMatchingPatternExist | 0/5 (0.000) | 0/5 (0.000) | equal |
| devscout-base tests recall, raw, FileMapCache | 0/2 (0.000) | 0/2 (0.000) | equal |
| devscout-base tests recall, raw, Not | 0/5 (0.000) | 0/5 (0.000) | equal |
| devscout-base tests recall, raw, pooled | 0/15 (0.000) | 0/15 (0.000) | equal |
| devscout-base impact precision depth 1, raw, declaring:packages/nx/src/command-line/release/utils/release-graph.ts | n/a (no rows) | n/a (no rows) | equal |
| devscout-base impact precision depth 1, raw, declaring:packages/nx/src/project-graph/nx-deps-cache.ts | n/a (no rows) | n/a (no rows) | equal |
| devscout-base impact precision depth 1, raw, diff | n/a (no rows) | n/a (no rows) | equal |
| devscout-base gate: impact precision >= 0.5 on declaring:packages/nx/src/command-line/release/utils/release-graph.ts | missed | missed | equal |
| devscout-base gate: impact precision >= 0.5 on declaring:packages/nx/src/project-graph/nx-deps-cache.ts | missed | missed | equal |
| devscout-base gate: impact precision >= 0.5 on diff | missed | missed | equal |
| devscout-base gate: refs recall >= 0.9 | missed | missed | equal |
| devscout-base gate: tests recall >= 0.9 | missed | missed | equal |
| devscout-head refs recall, sealed, ReleaseGraph | 8/8 (1.000) | 8/8 (1.000) | equal |
| devscout-head refs recall, sealed, getReactDependenciesVersionsToInstall | 4/6 (0.667) | 4/6 (0.667) | equal |
| devscout-head refs recall, sealed, checkFilesMatchingPatternExist | 0/5 (0.000) | 0/5 (0.000) | equal |
| devscout-head refs recall, sealed, FileMapCache | 3/4 (0.750) | 3/4 (0.750) | equal |
| devscout-head refs recall, sealed, Not | 0/0 (n/a) | 0/0 (n/a) | equal |
| devscout-head refs recall, sealed, pooled | 15/23 (0.652) | 15/23 (0.652) | equal |
| devscout-head tests recall, sealed, ReleaseGraph | 1/1 (1.000) | 1/1 (1.000) | equal |
| devscout-head tests recall, sealed, getReactDependenciesVersionsToInstall | 1/1 (1.000) | 1/1 (1.000) | equal |
| devscout-head tests recall, sealed, checkFilesMatchingPatternExist | 0/5 (0.000) | 0/5 (0.000) | equal |
| devscout-head tests recall, sealed, FileMapCache | 1/2 (0.500) | 1/2 (0.500) | equal |
| devscout-head tests recall, sealed, Not | 0/0 (n/a) | 0/0 (n/a) | equal |
| devscout-head tests recall, sealed, pooled | 3/9 (0.333) | 3/9 (0.333) | equal |
| devscout-head impact precision depth 1, sealed, declaring:packages/nx/src/command-line/release/utils/release-graph.ts | 1.000 (15/15) | 1.000 (15/15) | equal |
| devscout-head impact precision depth 1, sealed, declaring:packages/nx/src/project-graph/nx-deps-cache.ts | 1.000 (6/6) | 1.000 (6/6) | equal |
| devscout-head impact precision depth 1, sealed, diff | 1.000 (9/9) | 1.000 (9/9) | equal |
| devscout-head refs recall, raw, ReleaseGraph | 8/9 (0.889) | 8/9 (0.889) | equal |
| devscout-head refs recall, raw, getReactDependenciesVersionsToInstall | 4/6 (0.667) | 4/6 (0.667) | equal |
| devscout-head refs recall, raw, checkFilesMatchingPatternExist | 0/5 (0.000) | 0/5 (0.000) | equal |
| devscout-head refs recall, raw, FileMapCache | 3/4 (0.750) | 3/4 (0.750) | equal |
| devscout-head refs recall, raw, Not | 0/35 (0.000) | 0/35 (0.000) | equal |
| devscout-head refs recall, raw, pooled | 15/59 (0.254) | 15/59 (0.254) | equal |
| devscout-head tests recall, raw, ReleaseGraph | 1/2 (0.500) | 1/2 (0.500) | equal |
| devscout-head tests recall, raw, getReactDependenciesVersionsToInstall | 1/1 (1.000) | 1/1 (1.000) | equal |
| devscout-head tests recall, raw, checkFilesMatchingPatternExist | 0/5 (0.000) | 0/5 (0.000) | equal |
| devscout-head tests recall, raw, FileMapCache | 1/2 (0.500) | 1/2 (0.500) | equal |
| devscout-head tests recall, raw, Not | 0/5 (0.000) | 0/5 (0.000) | equal |
| devscout-head tests recall, raw, pooled | 3/15 (0.200) | 3/15 (0.200) | equal |
| devscout-head impact precision depth 1, raw, declaring:packages/nx/src/command-line/release/utils/release-graph.ts | 1.000 (15/15) | 1.000 (15/15) | equal |
| devscout-head impact precision depth 1, raw, declaring:packages/nx/src/project-graph/nx-deps-cache.ts | 1.000 (6/6) | 1.000 (6/6) | equal |
| devscout-head impact precision depth 1, raw, diff | 1.000 (9/9) | 1.000 (9/9) | equal |
| devscout-head gate: impact precision >= 0.5 on declaring:packages/nx/src/command-line/release/utils/release-graph.ts | met | met | equal |
| devscout-head gate: impact precision >= 0.5 on declaring:packages/nx/src/project-graph/nx-deps-cache.ts | met | met | equal |
| devscout-head gate: impact precision >= 0.5 on diff | met | met | equal |
| devscout-head gate: refs recall >= 0.9 | missed | missed | equal |
| devscout-head gate: tests recall >= 0.9 | missed | missed | equal |
| crg refs recall, sealed, ReleaseGraph | 0/8 (0.000) | 0/8 (0.000) | equal |
| crg refs recall, sealed, getReactDependenciesVersionsToInstall | 6/6 (1.000) | 6/6 (1.000) | equal |
| crg refs recall, sealed, checkFilesMatchingPatternExist | 5/5 (1.000) | 5/5 (1.000) | equal |
| crg refs recall, sealed, FileMapCache | 0/4 (0.000) | 0/4 (0.000) | equal |
| crg refs recall, sealed, Not | 0/0 (n/a) | 0/0 (n/a) | equal |
| crg refs recall, sealed, pooled | 11/23 (0.478) | 11/23 (0.478) | equal |
| crg tests recall, sealed, ReleaseGraph | 1/1 (1.000) | 1/1 (1.000) | equal |
| crg tests recall, sealed, getReactDependenciesVersionsToInstall | 1/1 (1.000) | 1/1 (1.000) | equal |
| crg tests recall, sealed, checkFilesMatchingPatternExist | 0/5 (0.000) | 0/5 (0.000) | equal |
| crg tests recall, sealed, FileMapCache | 0/2 (0.000) | 0/2 (0.000) | equal |
| crg tests recall, sealed, Not | 0/0 (n/a) | 0/0 (n/a) | equal |
| crg tests recall, sealed, pooled | 2/9 (0.222) | 2/9 (0.222) | equal |
| crg impact precision depth 1, sealed, declaring:packages/nx/src/command-line/release/utils/release-graph.ts | 0.577 (15/26) | 0.577 (15/26) | equal |
| crg impact precision depth 1, sealed, declaring:packages/nx/src/project-graph/nx-deps-cache.ts | 0.375 (6/16) | 0.375 (6/16) | equal |
| crg impact precision depth 1, sealed, diff | 0.692 (9/13) | 0.692 (9/13) | equal |
| crg refs recall, raw, ReleaseGraph | 0/9 (0.000) | 0/9 (0.000) | equal |
| crg refs recall, raw, getReactDependenciesVersionsToInstall | 6/6 (1.000) | 6/6 (1.000) | equal |
| crg refs recall, raw, checkFilesMatchingPatternExist | 5/5 (1.000) | 5/5 (1.000) | equal |
| crg refs recall, raw, FileMapCache | 0/4 (0.000) | 0/4 (0.000) | equal |
| crg refs recall, raw, Not | 0/35 (0.000) | 0/35 (0.000) | equal |
| crg refs recall, raw, pooled | 11/59 (0.186) | 11/59 (0.186) | equal |
| crg tests recall, raw, ReleaseGraph | 2/2 (1.000) | 2/2 (1.000) | equal |
| crg tests recall, raw, getReactDependenciesVersionsToInstall | 1/1 (1.000) | 1/1 (1.000) | equal |
| crg tests recall, raw, checkFilesMatchingPatternExist | 0/5 (0.000) | 0/5 (0.000) | equal |
| crg tests recall, raw, FileMapCache | 0/2 (0.000) | 0/2 (0.000) | equal |
| crg tests recall, raw, Not | 0/5 (0.000) | 0/5 (0.000) | equal |
| crg tests recall, raw, pooled | 3/15 (0.200) | 3/15 (0.200) | equal |
| crg impact precision depth 1, raw, declaring:packages/nx/src/command-line/release/utils/release-graph.ts | 0.577 (15/26) | 0.577 (15/26) | equal |
| crg impact precision depth 1, raw, declaring:packages/nx/src/project-graph/nx-deps-cache.ts | 0.375 (6/16) | 0.375 (6/16) | equal |
| crg impact precision depth 1, raw, diff | 0.692 (9/13) | 0.692 (9/13) | equal |
| crg gate: impact precision >= 0.5 on declaring:packages/nx/src/command-line/release/utils/release-graph.ts | met | met | equal |
| crg gate: impact precision >= 0.5 on declaring:packages/nx/src/project-graph/nx-deps-cache.ts | missed | missed | equal |
| crg gate: impact precision >= 0.5 on diff | met | met | equal |
| crg gate: refs recall >= 0.9 | missed | missed | equal |
| crg gate: tests recall >= 0.9 | missed | missed | equal |

</details>

## Rerunning

The steps are in
[`methodology.md` § TypeScript reference parity](../methodology.md#typescript-reference-parity).

## Corrections

- 2026-12-16 — metadata: Added benchmark contact and corrections history.
