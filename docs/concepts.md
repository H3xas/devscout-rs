# Concepts

The ideas the rest of the documentation assumes. Terms in bold are defined in the
[Glossary](#glossary).

## The index

`devscout` walks a repository once, parses it with [tree-sitter](https://tree-sitter.github.io/)
(C#, TypeScript, TSX, JavaScript, Rust), and writes a small set of JSON artifacts next to the
repo. Every later query is answered from those artifacts instead of a full-text sweep.

It is built for the case where a person or an agent needs a *name-level* answer — a definition
site, an inbound edge, a blast radius — and grep would return either nothing useful or far too
much. Where the artifacts live is in [Storage](reference/storage.md).

## Edges

The graph holds definitions and the **edges** between them. Each edge has an **edge kind**. On
C#, `refs` groups inbound references by kind: `inherits`, `uses-type`, `uses-member`, `implements`
and `overrides`, plus `bus-hop` rows for a handler or for a type whose file publishes a message:
possible routes from a recognized publish or dispatch call to a matching handler, runtime routing
unverified.

C# (`.cs`) answers have Stable shape and Stable content under the
[stability policy](reference/stability.md). Tested coverage includes declaration and relationship
queries for inheritance, type and member usage, and implementation and override edges.
Preprocessing uses a bounded no-build symbol model: no symbol is predefined and `DefineConstants`
is not read. The [C# support matrix](reference/support-matrix.md) lists capabilities and gaps.

TypeScript / TSX (`.ts`, `.tsx`, `.mts`, `.cts`) answers have Stable shape and Preview content.
Tested graph coverage includes `import`, `call`, `jsx-use` and `dispatch` edges, which `refs`,
`read`, `impact` and `tests` query. The
[TypeScript support matrix](reference/support-matrix.md) lists capabilities and gaps.

JavaScript (`.js`, `.jsx`, `.mjs`, `.cjs`) answers also have Stable shape and Preview content.
Tested graph coverage includes the same import, call, JSX and dispatch edge kinds; JavaScript
query quality is not separately measured. The
[JavaScript support matrix](reference/support-matrix.md) lists capabilities and gaps.

Rust (`.rs`) answers have Stable shape and Preview content. Tested coverage includes declarations
and path-resolved type, call and implementation edges, with module-tree and Cargo-target support.
It does not include receiver-typed method or trait dispatch, macro expansion or `cfg` evaluation.
The [Rust support matrix](reference/support-matrix.md) lists capabilities and gaps.

These language answer tiers do not change the policy's separate Preview tiers for human text
output, candidate and heuristic-tier edges, `bus-hop` rows or other Preview surfaces. How each
language's references become edges is in [How names resolve](explanation/resolution.md).

An Angular component's members are name rows too. A member read in the component's template is a
`uses-member` edge from the template line to the component class. The template is the
component's `templateUrl` file or its inline `template` string. TypeScript member reads are not
indexed, so the rows of such a member answer are Angular template reads only
([Angular templates](explanation/resolution.md#angular-templates)).

## Tiers

A `uses-member` edge is either **precise** or heuristic. A heuristic edge carries a **tier**:
**ext** for C#'s own extension-method lookup, or **guess** for a name match among the definitions
that declare the member. Neither tier's edges become the premise of a further `impact` hop, and
`--no-guess` drops the `guess` tier. With an admitted compiler-fact artifact, edges a compiler
confirmed carry the `semantic` or `semantic-discovered` source instead; see
[Compiler facts](guides/compiler-facts.md). The rules behind each tier are in
[Heuristic tiers](explanation/resolution.md#heuristic-tiers).

## Seeds

A **seed** is what a query starts from: a symbol name or, for `impact`, a file. `refs`, `read`,
`impact` and `tests` all accept a bare member name (`Show`), a `Type.Member` spelling
(`Widget.Show`), or a fully-qualified `Namespace.Type.Member` spelling (`App.Widgets.Widget.Show`)
as a seed — the type-resolution ladder runs first, so a name that resolves to a type still answers
as that type, and the member reading is only ever a fallback. A **member seed** naming exactly one
declaring type answers as that member; `impact` and `tests` answer as the member's declaring type
(they have no member-shaped answer of their own), while `refs` and `read` answer with the member's
own inbound references.

A nested C# type is indexed as `App.Outer+Nested`. A seed can spell it with dots: `Outer.Nested`,
`Nested.Member`, `Outer.Nested.Member` or the full name. This reading is the last one, so a seed that
also names something else keeps that answer, and several matching nested types are listed. When
one `Order` has a property `Status` and an `Order` of another namespace holds a nested type
`Status`, the seed `Order.Status` answers as the property; `Depot.Order.Status` names the type.

A member seed carried by more than one type lists one row per **candidate** — its declaring type,
file, and line — rather than guessing between them or printing a bare list of types. Pass
`--pick N` (one-based) to select the nth row from that list; an out-of-range `N` is a usage error
(exit code 2). A type name more than one def shares is a candidate list of the same kind, and
`--pick N` narrows that too.

Pass `--pick all` to answer every candidate instead of one, each in its own section. A section
opens with a label line, `candidate <i> of <n>: <the refusal's own row>`, and its body is exactly
what `--pick <i>` prints for that candidate. One blank line separates two sections, and no row
moves between them. The answer as a whole is a hit when at least one section is, and a
[zero hit](reference/json-output.md#outcome) otherwise. Under `--json` the sections arrive as a
`sections` array rather than as one merged answer
([JSON output](reference/json-output.md#the-sections-envelope)).

A member of an Angular component takes the class name as its qualifier (`ProfileCard.caption`),
because the component's def id is `file#ProfileCard`. Use the qualified seed when two components
declare a member with the same name.

A Rust item is named by its name, by its id (`src/shelf.rs#Widget::new`), or by a `::` path such
as `Widget::new` or `cabinet::Hinge::oil`; a path two items share within a file (two trait impls
that both define `fmt`, say) is ambiguous, and the second one's id carries a `-1` suffix
(`src/shelf.rs#Gadget::fmt-1`).

## Outcomes

Every `--json` answer on these four verbs leads with a top-level `schema_version` and carries a
top-level **outcome**: `hit`, `zero-hit`, `ambiguous`, or `fallback-advised` (nothing in the graph
carries the seed at all, and the zero-hit note on stderr advises a text-search fallback instead).
`zero-hit` means the seed resolved and the answer is empty: `impact`'s empty blast radius, or a
`refs`/`read` member declared by exactly one type with nothing referencing it; `tests` with no rows
still answers `hit`, and so does `refs` or `read` on a C# type or a Rust item. An answer without a
row names the uses that the index does not record, because zero rows never prove that a symbol is
unused ([`indexCoverage`](reference/json-output.md#indexcoverage)). Every hit row also carries a `why` naming the rule or tier that produced it.
See [JSON output](reference/json-output.md) for the full contract, the `why` vocabulary, and a
worked example per verb.

A zero-hit query is reported as a zero hit, not as an error — the tool never guesses a different
symbol on your behalf, and an ambiguous name prints every candidate instead of picking one.

## Freshness

Re-run `devscout map .` after edits; it re-parses only what changed and leaves the graph alone when
nothing moved. Reuse is keyed on content, so a file rewritten to the same bytes -- or rewritten with
its size and modification time preserved -- is still seen.

An index belongs to one worktree at a time: the worktree that last ran `map` in the repository. A
query from any other linked worktree reports `unknown` with reason `other-worktree` until that
worktree maps. Within the owning worktree, an index is `fresh` only when the bytes it recorded --
dirty files included, compared by digest -- still match the working tree, and the two artifacts it
certified are the ones still on disk. Anything else is `stale`, or `unknown` with a reason a script
can branch on; the same verdict reaches stderr as a line and `--json` as the `freshness` object,
from one validation per invocation. A later line of a `batch` compares the files that it shows, and
repeats the validation when one of them differs from it. Validation is capped (5,000 `git status`
entries, 2,048 candidate paths, 16 MiB of candidate bytes), and a tree past a cap answers `unknown`
with reason `validation-budget` rather than a verdict it could not earn.

An answer from a stale index still helps. A row whose file changed since the map keeps its recorded
line and shows `(file changed since map)` in place of the source text, because that line can hold
anything now. A `def:` line, a candidate of an ambiguous name and a file row of `find` keep their
text and get the same mark. A call that you removed stays in the answer until the next `map`. The
mark compares the file with the content that `map` recorded, so it also works in a folder without
Git. `read` shows the body of a changed file only when the recorded first line still holds the
declared name. This is a check of the text, so a comment with the name on that line counts too.

There is no watch mode: `map` is fast and incremental, but you run it; nothing watches the
filesystem for you.

**Freshness** also names two narrower records: the agent hooks' read-freshness cache, which
remembers what a session has already read (see [Agent hooks](guides/agent-hooks.md)), and the
`freshness` key of a `--json` answer (see [JSON output](reference/json-output.md#freshness)).

## Ranking

`find` ranks matching files by tokens matched, then by their precise inbound-reference count.
References originating in the same file are excluded from a file's inbound count.

`impact` uses another rule. It runs a personalized PageRank from the seed over the files that its
walk reached, where each link goes from a file to a file that depends on it. A use inside one file
makes no link, so it adds nothing to the score of that file. Rows that only a heuristic edge reaches
come last. The other rows are ordered by score, then by hop, then by file name. The score changes
the order only, never which files are reached. A longer list is cut at the row limit after the
sort, so another order can show other files.

## Lanes

A graph is built in one of two **lanes**. The syntax lane uses source-level extraction alone; it is
the default and needs nothing else. The enriched lane also consumes an admitted compiler-fact
artifact. `map` prints a `lane:` line whenever an artifact is present or `--no-semantic` is given,
and records the same answer as `stats.lane` in `graph.json`; see
[The lane line](guides/compiler-facts.md#the-lane-line).

## Glossary

| Term | Meaning |
| --- | --- |
| edge | A recorded reference from one definition or file to another in the graph. |
| edge kind | What an edge records: `inherits`, `uses-type`, `uses-member`, `implements`, `overrides` and `bus-hop` on C#; `import`, `call`, `jsx-use` and `dispatch` on TypeScript. |
| tier | How a heuristic `uses-member` edge was found: `ext` or `guess`. A precise edge carries no tier. |
| precise | A `uses-member` edge with neither `heuristic` nor `tier`: the resolver bound the declaring type as far as names, arity and known argument types can tell. |
| ext | The tier of an edge found by C#'s own extension-method lookup. |
| guess | The tier of an edge found by a bounded name match among the definitions that declare the member; `--no-guess` drops it. |
| candidate | One of several definitions a name could mean. An ambiguous answer lists every candidate instead of choosing one. |
| seed | The symbol or file a query starts from. |
| member seed | A seed that names a member: `Show`, `Widget.Show` or `App.Widgets.Widget.Show`. |
| outcome | The answer's kind: `hit`, `zero-hit`, `ambiguous` or `fallback-advised`. |
| freshness | Whether the index describes the working tree: this worktree published it, at the current `HEAD`, and no indexed byte differs. A query reports it on stderr and under `--json`. |
| lane | Which graph a `map` built: syntax-only, or enriched by an admitted compiler-fact artifact. |
