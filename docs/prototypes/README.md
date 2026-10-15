# Interactive release explorer — prototype

Open `release-explorer.html` directly in a modern browser. It is one self-contained file with no installation, external assets, server, or persistence.

This throwaway proof of concept asks whether a visitor can connect a task to commands, evidence, and a justified change plan. It demonstrates devscout 0.9.0 using the existing `fixtures/rust-edges` example. The story (raise the wick cap from 10 to 12) is illustrative; no fixture or CLI behavior is changed.

## Interactions

- Replay six real command captures: map, find, read, refs, tests, impact.
- Switch between captured output and line-numbered pinned source.
- Inspect reference nodes and jump from plan items to evidence.
- Answer the zero-reference question and inspect the real missing receiver-call case.
- Move the input slider to compare the source-derived behavior under caps 10 and 12.
- Reset, copy commands, and download the embedded raw evidence JSON.

## Provenance

Release commit: `3231fd548ed4f965e8742278b7df1c9a89723091` (`v0.9.0`).

Build: `cargo build --release --locked --offline` with a temporary target directory, from the release-pinned worktree. Binary SHA-256: `14bfb18b610a0cee0850814532715459390d4cd9e55e70cb3eae6a401329e0dd` (platform-specific build).

Captured 2026-10-15. A temporary copy of `fixtures/rust-edges` was initialized with `git init` and mapped using that binary. The page embeds 12 invocations with raw stdout/stderr/exit status and seven fixture source files. Use the evidence notebook to download those records. Capture timing may differ when repeated.

To reproduce, build the release binary, copy `fixtures/rust-edges` to a scratch directory, run `git init` in the copy, and run `devscout map . --refresh`. Replay the commands listed in the downloaded evidence with that binary from the scratch root. Do not map an existing working repository merely to reproduce this demo.

## Verification and limits

The release binary was built successfully. HTML structure, embedded JSON, JavaScript syntax, and captures were inspected. No tests were written. Browser interaction and visual verification remain pending because no browser session was available. Representative-user learning validation is also pending.

This is a replay, not live code analysis. `tests` discovers indexed test references; it does not execute tests. Existing fixture tests were not run. Source inspection identifies an existing wiring-test inconsistency: `light(1)` evaluates to 3, while `common::expected()` returns 2. The proposed cap change and calculation are explanations, not an implemented or runtime-verified fix. The Rust receiver-method omission is demonstrated by the real `Lamp::beam` capture and the source call in `light`.

Keep this prototype on its throwaway branch until a production direction is chosen.


## Graph-led visual concept

`graph-demo-concept.html` is the next visual concept, delivered as an inline preview for signoff. It is an HTML fragment using the conversation's variant carousel, with three layouts: Cinematic, Agent console, and Guided story. The earlier standalone explorer remains as a source/evidence reference.

The same seven-beat sequence drives each layout: task, locate the rule, reveal callers, identify test obligations, expand review scope, expose a source-only relationship, and propose edits. Play/pause, step selection and source inspection are local. The index exists before this task-level reveal; the graph is a selected slice, not the full repository.

Actual captured commands and fixture source are reused from the prior page. Agent narration is explicitly illustrative. Indexed arrows, source-inspected dashed links, and proposed edits have distinct labels and styles. A live LLM tool/evidence trace and further implementation are deferred until visual signoff. No tests were added; syntax was checked. Browser and user validation remain pending.
