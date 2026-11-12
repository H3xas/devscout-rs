# devscout 0.9.0 cinematic demo

Open `cinematic-demo.html` directly in a modern browser. This is the selected **A · Cinematic** one-page demo: one request becomes a progressively revealed graph, with recorded assistant decisions, actual command results and a proposed change plan. Everything is embedded; no installation, server, external assets or API key is required.

The story is to raise the wick cap from 10 to 12 while preserving the polishing boost and below-cap behavior in `fixtures/rust-edges`. The story's Rust changes are proposed, not applied.

## Explore the selected demo

- Play or pause the eight-scene recording, step forward/back, or select a scene.
- Select a graph node to inspect pinned source and supporting recorded output.
- Switch between the actual calls in a scene and expand their stdout/stderr.
- Follow solid indexed references and the dashed source-inspected receiver call separately.
- Inspect the proposed cap/assertion edits and download the complete evidence JSON.

Playback uses a presentation pace. The visible graph is a selected task slice revealed as evidence is retrieved, not the complete repository graph being indexed incrementally.

## Actual recording

`cinematic-run.json` records a guided investigation performed by the Codex assistant on 2026-10-15: eight decisions and twelve actual tool calls. Public decision summaries were recorded before the associated calls, and observations after the results. The assistant already had fixture context from the earlier prototype. This is neither an independent nor a cold-start benchmark, and not live inference in the viewer's browser. It does not expose hidden model chain-of-thought.

Run: `devscout-demo-db815a329833`. It uses the release commit and binary recorded below. A fresh scratch copy of the fixture was initialized with `git init` and mapped using that binary. The recording preserves command arguments, timestamps, durations, exit codes, stdout/stderr and twelve source files matching the pinned release. Only the scratch-root spelling in output is normalized to `<fixture-root>`. Source files remained unchanged.

The actual existing `cargo test --offline` run exits 101: three tests pass, and `light_reaches_the_polish` in `tests/wiring.rs` fails with actual **3**, expected **2**, before any story patch. The replay includes this baseline failure. The `devscout tests` command itself only discovers candidate test references; it does not execute tests.

The missing receiver relationship is also real: `refs src/glow.rs#Lamp::beam` returns zero inbound references while the source of `light` calls `lamp.beam()`. That graph link is explicitly source-inspected.

## Rebuild the cinematic page

The editable presentation is `cinematic-demo.fragment.html`; the recording is `cinematic-run.json`. Re-embed the recording and regenerate the standalone page with:

```sh
node docs/prototypes/build-cinematic-demo.mjs
```

The builder checks capture completion and decision/call/observation ordering. It does not make model calls or repeat the investigation. Replaying the commands described below reproduces tool evidence, not the original assistant decisions.

Both embedded recordings match `cinematic-run.json`, and all twelve embedded source files match the pinned commit byte for byte. HTML structure, JavaScript syntax, capture ordering and graph evidence were inspected. No tests were written. On 2026-10-21, an independent review opened the page in Chrome at 1280 px and 390 px widths. It stepped through all eight scenes and every control. It found no horizontal scroll, no console error and no network request other than the page itself. That check covered the recorded scenes, the controls and those two viewport widths. It predates this wording revision, so it is not a fresh check of the current page and not a continuing compatibility guarantee. Representative-user learning validation remains pending.

## Earlier explorations

The following notes describe the original workbench and the three-layout concept. Their verification status predates the actual recording above. A is now selected; the cinematic page is the current deliverable.

### Original release explorer

Open `release-explorer.html` directly in a modern browser. It is one self-contained file with no installation, external assets, server, or persistence.

This first proof of concept asks whether a visitor can connect a task to commands, evidence, and a justified change plan. It demonstrates devscout 0.9.0 using the existing `fixtures/rust-edges` example. The story (raise the wick cap from 10 to 12) is illustrative; no fixture or CLI behavior is changed.

### Workbench interactions

- Replay six real command captures: map, find, read, refs, tests, impact.
- Switch between captured output and line-numbered pinned source.
- Inspect reference nodes and jump from plan items to evidence.
- Answer the zero-reference question and inspect the real missing receiver-call case.
- Move the input slider to compare the source-derived behavior under caps 10 and 12.
- Reset, copy commands, and download the embedded raw evidence JSON.

### Release provenance

Release commit: `3231fd548ed4f965e8742278b7df1c9a89723091` (`v0.9.0`).

Build: `cargo build --release --locked --offline` with a temporary target directory, from the release-pinned worktree. Binary SHA256: `14bfb18b610a0cee0850814532715459390d4cd9e55e70cb3eae6a401329e0dd` (platform-specific build).

Captured 2026-10-15. A temporary copy of `fixtures/rust-edges` was initialized with `git init` and mapped using that binary. The page embeds 12 invocations with raw stdout/stderr/exit status and seven fixture source files. Use the evidence notebook to download those records. Capture timing may differ when repeated.

To reproduce, build the release binary, copy `fixtures/rust-edges` to a scratch directory, run `git init` in the copy, and run `devscout map . --refresh`. Replay the commands listed in the downloaded evidence with that binary from the scratch root. Do not map an existing working repository merely to reproduce this demo.

### Original workbench verification and limits

The release binary was built successfully. HTML structure, embedded JSON, JavaScript syntax, and captures were inspected. No tests were written. On 2026-10-21, an independent review loaded this page in Chrome at a 390 px width, with no console message and no horizontal scroll. Its interactions were not checked in a browser. Representative-user learning validation is also pending.

This is a replay, not live code analysis. `tests` discovers indexed test references; it does not execute tests. Existing fixture tests were not run. Source inspection identifies an existing wiring-test inconsistency: `light(1)` evaluates to 3, while `common::expected()` returns 2. The proposed cap change and calculation are explanations, not an implemented or runtime-verified fix. The Rust receiver-method omission is demonstrated by the real `Lamp::beam` capture and the source call in `light`.

### Graph-led visual concept

`graph-demo-concept.html` is the next visual concept, delivered as an inline preview for signoff. It is an HTML fragment for a host page that supplies a variant carousel, with three layouts: Cinematic, Agent console, and Guided story. The earlier standalone explorer remains as a source/evidence reference.

The same seven-beat sequence drives each layout: task, locate the rule, reveal callers, identify test obligations, expand review scope, expose a source-only relationship, and propose edits. Play/pause, step selection and source inspection are local. The index exists before this task-level reveal; the graph is a selected slice, not the full repository.

Actual captured commands and fixture source are reused from the prior page. Agent narration is explicitly illustrative. Indexed arrows, source-inspected dashed links, and proposed edits have distinct labels and styles. The operator then selected the Cinematic layout, and the recorded investigation in `cinematic-demo.html` replaced the illustrative narration. No tests were added. Syntax was checked. Browser and user validation of this concept remain pending.
