# The `--json` answer contract

`refs`, `read`, `impact` and `tests` all answer the same way under `--json`: a single JSON
object, its first key always `schema_version`, one of its keys always `outcome`, and every hit
row inside it carrying a `why`. This document is the contract for those three things. Nothing
here documents the rest of each verb's shape -- that lives in `README.md`'s command table and in
`src/query/json.rs`'s own builder comments, which pin key order field by field.

**Forward compatibility.** A consumer should ignore any key it does not recognise. New keys are
added to these answers over time (`schema_version` and `why` are themselves two such additions);
an existing key is never renamed, removed, or given a different meaning without `schema_version`
changing.

The `at` answer has its own shape, described under [`at`](#at): it shares the `schema_version`
and `outcome` keys, and it carries no `next`, `why` or `freshness` key.

A `batch` record has its own shape too, described under [`batch`](#batch).

## `schema_version`

`schema_version` is the version of the answer *shape* -- not of the graph (`graph.json` carries
its own, unrelated `GRAPH_SCHEMA_VERSION`), and not of the CLI. It is always the first key in
every object this document covers, so a consumer reading keys positionally sees it before
anything else.

Shared query answers use version `2`. It bumps only when an existing key is renamed, removed, or given a
different meaning; adding a new key -- the ordinary way this contract grows -- never bumps it.

## Source paths and identifiers

UTF-8 source paths retain their strings. A Unix source path with non-UTF-8 bytes is an object:

```json
{"encoding":"unix-bytes","hex":"7372632fff2e7473"}
```

The lowercase hex encodes the complete repository-relative native path. A file-derived identifier
in that file is `{"file":{"encoding":"unix-bytes","hex":"7372632fff2e7473"},"symbol":"run"}`.
Ordinary identifiers remain strings. These shapes apply to nested answers, candidates, declaration
sites, endpoints, test and impact rows, and references to the same identity. Source text and raw
import text keep their existing content decoding; they are not path encodings.

Human output quotes native filename bytes with an explicit `unix-bytes` label. Use UTF-8 symbol
queries and candidate picks to read these files. Encoded keys and output objects are not CLI or
batch input syntax; direct native path arguments are unsupported. Suggested commands contain only
arguments the UTF-8 input grammar can express. Repository roots, configured scopes and required
project/configuration paths must still be UTF-8. The separate batch envelope and experimental
`at` answer keep their own versions; an embedded shared query answer uses version 2.

## `outcome`

Every answer names one of four outcomes, defined once in `src/query/outcome.rs` as the `Outcome`
enum so no caller can spell a fifth one into existence:

| `outcome` | Meaning |
| --- | --- |
| `hit` | The seed resolved (a type, a member, or a file) and the answer is the ordinary shape a caller reads. It can hold no row: `refs` and `read` on a C# type, an enum member or a Rust item, `read` on a TypeScript declaration, and every resolved `tests` answer keep `hit` and exit code 0 then. |
| `zero-hit` | The seed resolved but the answer itself is empty: `impact`'s "resolved seed, zero affected rows" case, or `refs`/`read` on a member declared by exactly one type with nothing referencing it -- `read`'s answer there is `refs`' own inbound list, so the two are byte-identical on stdout. Exit code 3; `impact` adds its zero-hit note on stderr, `refs`/`read` leave stderr empty. |
| `ambiguous` | The seed named more than one candidate (a type, or a member across more than one declaring type) and nothing was guessed between them. |
| `fallback-advised` | Nothing in the graph carries the seed at all; the caller's zero-hit note advises a text-search fallback. Exit code 3. |

## `next`

Every resolved answer -- a zero-hit one included -- carries a `next` key: the follow-up verbs worth
running, as an array of argv arrays without the binary name. It sits immediately before `outcome`,
and it is `[]` when the answer leaves nothing to suggest.

For `read InMemoryCatalogStore`, that key holds
`[["tests", "Widgetworks.Catalog.InMemoryCatalogStore"], ["impact", "InMemoryCatalogStore.cs"]]`.

| Verb | What it suggests |
| --- | --- |
| `refs`, `read` | `tests <id>`, then `impact <the file declaring it>` |
| `tests` | `impact <the file declaring the symbol>` |
| `impact` | `refs <the first top symbol of the highest-ranked row>` |
| `find` | `read <the def id of the first declaration row>` -- text only, as `find` has no `--json` |

For `find`, the suggestion comes from the first row that declares something `read` opens: a markup
name or a resource key printed ahead of the code is stepped over rather than standing in for the
declaration behind it.

The suggestions are derived from the answer already computed: no second query runs to produce them.
Each candidate is then resolved with the resolver the *suggested* verb itself uses, and a candidate
that would not resolve to exactly one target is dropped rather than printed. Any argv in `next` can
therefore be run as it stands -- it exits `0`, or `3` with `outcome: "zero-hit"` when the symbol it
names turns out to resolve to nothing. Nothing here can exit `1` or `2`.

`next` is present on `hit` and `zero-hit` answers, on the wrapper object and on every member object
of a `members` answer, on the `sections` wrapper and on every section answer under it, and it is
absent from the `ambiguous` envelope, from the `fallback-advised` answer and from `freshness`.

## The text count line

The text and `--compact` renderers of `refs`, `read`, `impact` and `tests` open with the same
numbers these JSON tables carry: `N inbound (showing M)` on `refs`/`read`, where N is the sum of the
five inbound tables' `total` and M the sum of their row counts, and `N files (showing M)` on
`impact`, where N is the answer's `rows.length + dropped` -- every file the walk reached, which is
`totalAffected + heuristicAffected`, since the line counts the heuristic rows the tables mark and
`totalAffected` alone does not -- and M the printed rows, and on `tests`, where no row cap applies
and the two numbers agree.

The line belongs to those four verbs and those two formats. `refs`, `read`, `impact` and `tests`
under `--json` state the same numbers as their own table fields and print no such line, and `find`
has neither. A resolved answer that reached nothing still opens with `0 inbound (showing 0)` or
`0 files (showing 0)`, while an `ambiguous` or `fallback-advised` answer states no count at all.

Nothing in the JSON changed to make that possible -- the totals were always here, and the text
output now states them rather than leaving a capped table looking complete. The
[CLI reference](cli.md#output-formats) describes the line and the `next:` trailer under it.

## `at`

`at` is Experimental, so it answers only when `SCOUT_EXPERIMENTAL` names `at`; see the
[stability page](stability.md#experimental). It parses the current bytes of the file at query
time and reads no index, so its answer carries no `next`, no `why` and no `freshness` key.

The answer is one object, with its keys in this order:

| Key | Meaning |
| --- | --- |
| `schema_version` | Always `1`. |
| `file` | The repository-relative file, with `/` separators. |
| `line` | The line asked for. |
| `chain` | The declarations that hold the line, innermost first. Empty when none does. |
| `parseErrors` | `true` when the parse tree holds an error or missing node, so the spans come from the recovered tree. |
| `outcome` | `hit` with exit code 0 on a non-empty chain, `zero-hit` with exit code 3 on an empty one. |

Each `chain` row has its keys in this order: `kind`, `name`, `startLine`, `endLine` and `depth`.
`depth` counts the rows that hold the row, so the outermost row is `0`.

For TypeScript and JavaScript methods, `name` uses the decoded value of a quoted key:
`handlers."onSubmit"` becomes `handlers.onSubmit`, and `'a\u0062'` names `ab`.
A computed key containing only a string or non-BigInt number literal also loses its brackets:
`['foo']` names `foo`, `["a\u0062"]` names `ab`, and `[0x10]` names `0x10`.
Comments and whitespace around that literal are ignored. Numbers keep their source spelling,
including `1.5`, `1e2` and `1_000`; they are not evaluated or canonicalized.

Other computed expressions keep their complete source spelling, including brackets: `[key]`,
`['f' + 'oo']`, `[-1]`, `[('foo')]`, `` [`foo`] `` and `[1n]` remain unchanged.
If a declaration or key is damaged, or the string decoder refuses a value, the method keeps its
original raw name and existing row behavior. For example, `'\uD800'` retains its quotes and
escape rather than publishing an unpaired surrogate. `parseErrors` still reports only the parser's
result. A valid empty key keeps an empty name segment, so `handlers['']()` names `handlers.`.
Nested declarations inherit normalized method segments. Pair-bound functions, arrows and object
qualifiers retain their existing naming rules. JSON escapes decoded control characters as usual;
text output uses the same decoded value through its existing renderer.

For TypeScript, TSX and JavaScript classes, methods, fields and getters/setters, an attached
decorator run starts the inclusive span at its first decorator. Intervening line/block comments
and blank lines belong to that span; a comment before the first decorator stays outside.
The end remains the declaration's parser end. Export keywords before the first decorator do
not move that start. Undecorated declarations retain their existing boundaries.

A decorated non-callable or uninitialized field yields a class-qualified `property` row.
A direct arrow/function field retains `arrow`/`function`, and each getter/setter remains a
separate `method` row. A decorated object-valued property adds one row and one depth level;
its descendants include the property name once. Undecorated scalar fields add no row;
other undecorated field behavior is unchanged.

The worked example below runs on `fixtures/conformance/csharp/`, copied into its own throwaway
git repository. Line 11 of that fixture is inside `CountItems`.

```
devscout at InMemoryCatalogStore.cs:11 --json
```

```json
{
  "schema_version": 1,
  "file": "InMemoryCatalogStore.cs",
  "line": 11,
  "chain": [
    {
      "kind": "method",
      "name": "Widgetworks.Catalog.InMemoryCatalogStore.CountItems",
      "startLine": 9,
      "endLine": 12,
      "depth": 1
    },
    {
      "kind": "class",
      "name": "Widgetworks.Catalog.InMemoryCatalogStore",
      "startLine": 5,
      "endLine": 18,
      "depth": 0
    }
  ],
  "parseErrors": false,
  "outcome": "hit"
}
```

## `batch`

`batch` is Experimental. If `SCOUT_EXPERIMENTAL` does not name `batch`, the verb refuses. The
[stability page](stability.md#experimental) gives the tier rules. It reads lines from stdin. Each line is one JSON
array of strings: the arguments of one `find`, `refs`, `read`, `impact` or `tests` call, without
the program name. `-C <dir>` pairs can come before the verb, and they start from the directory
that the batch started in.

Each line gets one record on stdout: one JSON object on one line. The records come in input order,
and each record is written before the batch reads the next line. A record has its keys in this
order:

| Key | Meaning |
| --- | --- |
| `schema_version` | The version of the record shape, separate from the `schema_version` of a query answer. Always `1`. |
| `line` | The one-based number of the input line. |
| `argv` | The array that the line holds. For a line that holds no array of strings, `null`. |
| `exit` | The exit status of the single call with the same arguments. |
| `stdout` | The stdout text of that single call. |
| `stderr` | The stderr text of that single call, the freshness warning and the zero-hit note included. |

The record carries no `outcome` key. The `stdout` of a `--json` line holds the answer with its own
`outcome`.

A line that is not one JSON array of one or more strings gets a usage record: `exit` is `2`,
`stdout` is the `batch` usage with a newline, and `stderr` is empty. A line whose verb is not one
of the five gets the same usage record, with the array in `argv`. A usage record runs nothing.
JSON white space can come before and after the array, and a last line without a newline counts.

The worked example below runs on `fixtures/conformance/csharp/`, copied into its own throwaway
git repository, with these three input lines:

```
SCOUT_EXPERIMENTAL=batch devscout batch < lines.jsonl
```

```jsonl
["refs","ICatalogStore","--compact"]
["find","NoSuchName"]
["map"]
```

The batch writes these three records:

```jsonl
{"schema_version":1,"line":1,"argv":["refs","ICatalogStore","--compact"],"exit":0,"stdout":"Widgetworks.Catalog.ICatalogStore  (interface)  1 inbound (showing 1)\ndef: ICatalogStore.cs:3\nin:inherits (1):\n  InMemoryCatalogStore.cs:5\nsummary: edges=1 shown=1 dropped=0 ambiguous=0\nnext: devscout tests Widgetworks.Catalog.ICatalogStore | devscout impact ICatalogStore.cs\n","stderr":""}
{"schema_version":1,"line":2,"argv":["find","NoSuchName"],"exit":3,"stdout":"no matches for \"NoSuchName\" (run 'devscout map' if manifest is missing)\n","stderr":"devscout find: zero hits — the manifest was searched and nothing matched. Not an error; fall back to text search (rg/grep) rather than rephrasing.\n"}
{"schema_version":1,"line":3,"argv":["map"],"exit":2,"stdout":"usage: devscout batch < lines.jsonl\n       each line is a JSON array of arguments for find, refs, read, impact or tests\n","stderr":""}
```

## The `ambiguous` envelope

`refs`, `read`, `impact` and `tests` share one JSON shape for `ambiguous`, whichever of the two
candidate vocabularies below produced it: `schema_version` first, `outcome: "ambiguous"`, the
`query` string, and a `candidates` array, at exit code 1. A type seed's candidates carry `{id,
file, line, kind}` (`ambiguous_candidates_out` in `src/cli.rs`); a member seed's carry `{owner,
name, file, line}` (`member_ambiguous_out`), naming the declaring type and the member instead of
a graph id. A candidate of a changed file ends with [`stale`](#stale).

The two examples below are real `--json` runs on `fixtures/candidate-sections/`, copied into its
own throwaway git repository and mapped.

A type seed (`Manifest` declared in two namespaces):

```
devscout refs Manifest --json
```

```json
{
  "schema_version": 2,
  "outcome": "ambiguous",
  "query": "Manifest",
  "candidates": [
    { "id": "Harbor.Office.Manifest", "file": "Office.cs", "line": 3, "kind": "class" },
    { "id": "Nautical.Crew.Manifest", "file": "Manifest.cs", "line": 3, "kind": "class" }
  ],
  "freshness": { "state": "fresh" }
}
```

A member seed (`Stow` declared on `Nautical.Crew.Hold` and `Nautical.Crew.IHold`):

```
devscout refs Stow --json
```

```json
{
  "schema_version": 2,
  "outcome": "ambiguous",
  "query": "Stow",
  "candidates": [
    { "owner": "Nautical.Crew.Hold", "name": "Stow", "file": "Hold.cs", "line": 5 },
    { "owner": "Nautical.Crew.IHold", "name": "Stow", "file": "IHold.cs", "line": 5 }
  ],
  "freshness": { "state": "fresh" }
}
```

## The `sections` envelope

`--pick all` answers every candidate of an ambiguous seed, each in its own section, on all four
verbs. The `--json` shape is `schema_version` first, `status: "sections"`, the `query` string as
typed, a `sections` array, `next`, `outcome`, and `freshness` once at the end -- the key order the
`members` wrapper already uses, so a consumer learns one arrangement.

Each `sections` entry carries `pick` (its one-based number, matching `--pick N`), `candidate` (the
refusal's own candidate object at that position, in the refusal's own order) and `answer` (that
candidate's `--json` answer, byte for byte what `--pick N --json` prints, minus the `freshness`
key the wrapper carries once). The sections are never merged, deduplicated or reordered, so a row
always belongs to exactly one candidate.

`next` is the union of the sections' own `next` lists, by the same merge the `members` wrapper
applies to its members. `outcome` is `hit` when at least one section is, and `zero-hit` otherwise,
with exit code 0 or 3 to match. `schema_version` stays 2 and the `outcome` set keeps its four
values: `sections` is a `status`, not a fifth outcome.

The example below is a real run of `devscout refs Stow --pick all --json` on
`fixtures/candidate-sections/`, copied into its own throwaway git repository and mapped.

```
devscout refs Stow --pick all --json
```

```json
{
  "schema_version": 2,
  "status": "sections",
  "query": "Stow",
  "sections": [
    {
      "pick": 1,
      "candidate": { "owner": "Nautical.Crew.Hold", "name": "Stow", "file": "Hold.cs", "line": 5 },
      "answer": {
        "schema_version": 2,
        "status": "members",
        "query": "Stow",
        "members": [
          {
            "schema_version": 2,
            "status": "resolved",
            "query": "Nautical.Crew.Hold.Stow",
            "id": "Nautical.Crew.Hold.Stow",
            "kind": "member",
            "sites": [{ "file": "Hold.cs", "line": 5 }],
            "inbound": {
              "inherits": { "total": 0, "dropped": 0, "rows": [] },
              "uses-type": { "total": 0, "dropped": 0, "rows": [] },
              "uses-member": {
                "total": 1,
                "dropped": 0,
                "rows": [
                  { "file": "Dock.cs", "line": 7, "source": "hold.Stow(5);", "why": "uses-member-precise" }
                ]
              }
            },
            "ambiguous": {
              "inbound": { "total": 0, "dropped": 0, "rows": [] },
              "outbound": { "total": 0, "dropped": 0, "rows": [] }
            },
            "manifestGap": 0,
            "next": [["tests", "Nautical.Crew.Hold.Stow"], ["impact", "Hold.cs"]],
            "outcome": "hit"
          }
        ],
        "next": [["tests", "Nautical.Crew.Hold.Stow"], ["impact", "Hold.cs"]],
        "outcome": "hit"
      }
    },
    {
      "pick": 2,
      "candidate": { "owner": "Nautical.Crew.IHold", "name": "Stow", "file": "IHold.cs", "line": 5 },
      "answer": {
        "schema_version": 2,
        "status": "members",
        "query": "Stow",
        "members": [
          {
            "schema_version": 2,
            "status": "resolved",
            "query": "Nautical.Crew.IHold.Stow",
            "id": "Nautical.Crew.IHold.Stow",
            "kind": "member",
            "sites": [{ "file": "IHold.cs", "line": 5 }],
            "inbound": {
              "inherits": { "total": 0, "dropped": 0, "rows": [] },
              "uses-type": { "total": 0, "dropped": 0, "rows": [] },
              "uses-member": {
                "total": 1,
                "dropped": 0,
                "rows": [
                  { "file": "Crane.cs", "line": 7, "source": "hold.Stow(3);", "why": "uses-member-precise" }
                ]
              }
            },
            "ambiguous": {
              "inbound": { "total": 0, "dropped": 0, "rows": [] },
              "outbound": { "total": 0, "dropped": 0, "rows": [] }
            },
            "manifestGap": 0,
            "next": [["tests", "Nautical.Crew.IHold.Stow"], ["impact", "IHold.cs"]],
            "outcome": "hit"
          }
        ],
        "next": [["tests", "Nautical.Crew.IHold.Stow"], ["impact", "IHold.cs"]],
        "outcome": "hit"
      }
    }
  ],
  "next": [
    ["tests", "Nautical.Crew.Hold.Stow"],
    ["impact", "Hold.cs"],
    ["tests", "Nautical.Crew.IHold.Stow"],
    ["impact", "IHold.cs"]
  ],
  "outcome": "hit",
  "freshness": { "state": "fresh" }
}
```

Without `--pick`, the same seed still refuses under the `ambiguous` envelope above. `--pick N`
alone answers candidate `N` and prints that candidate's own shape, with no wrapper.

## `why`

Every hit row -- an inbound/outbound/import row on `refs`/`read`, a row of `impact`'s blast
radius, a row of `tests`' coverage, and `read`'s declaration span -- carries a `why`: which rule
or tier produced it. The vocabulary is defined once, in `src/query/why.rs`, as the `Why` enum, the
same closed-vocabulary discipline `Outcome` uses. `why` is never stamped on an ambiguous or
candidate-count row: those already carry their own `origin`/`candidateCount` fields describing
why they are *unresolved*, a different question from which rule produced a settled hit.

| `why` | Meaning |
| --- | --- |
| `inherits` | A base-list (`inherits`) edge -- a class or interface named in a base list. |
| `uses-type` | A `uses-type` edge -- a type used as a field/property/parameter/return type, a generic argument, and similar. |
| `uses-member-precise` | A `uses-member` edge the resolver proved outright, with no guessing. |
| `uses-member-ext` | A `uses-member` edge found through C#'s own extension-method lookup, which can see the `(member, this-type)` pair but not the receiver's real members. |
| `uses-member-guess` | A `uses-member` edge the scored-guess tier picked because exactly one type in the graph declares a member of that name (or, for a heuristic edge from a graph written before tiers were recorded, an edge that cannot prove which of the two it was). |
| `ctor-di` | A constructor-injection edge: the row was reached through a parameter whose type is injected. |
| `imports` | A C# `using` directive. |
| `declaration` | `read`'s declaration span -- the def's own source, not an edge at all. |
| `test-attribute` | A `tests` row earned because a def declared in the file carries a test-runner attribute (`[Fact]`, `[Test]`, `[TestMethod]`, and their qualified/targeted/shared-bracket forms). |
| `test-project` | A `tests` row earned because the project model places the file's unit inside a project marked `test`, with no attributed def of its own. |
| `imported-edge` | An `impact` row reached only through an imported cross-repo edge -- never one of this graph's own -- carrying the foreign `repo` id and the export's `provenance` id. The weakest evidence this vocabulary names: a foreign, producer-asserted fact never outranks anything this crate resolved for itself. |
| `bus-hop` | A recognized publish or dispatch site's message reaches a registered consumer/handler across project and assembly boundaries. A possible route, runtime routing unverified -- see [`bus-hop`](#bus-hop) below. |
| `call` | A TS/TSX/JS `call` edge: a call or `new` naming the definition. |
| `value-use` | A direct identifier in a JSX attribute or object value; a static dependency. |
| `jsx-use` | A TS/TSX/JS `jsx-use` edge: a JSX tag naming the component. |
| `dispatch` | A TS/TSX/JS `dispatch` edge: an action creator handed to a dispatching call (`dispatch(...)`, `ofType(...)`). |
| `import` | A TS/TSX/JS `import` edge whose bindings name the definition: a named, default or type-only import, or a named re-export. |
| `test-path` | A `tests` row earned because the file has one of the eight TypeScript/JavaScript suffixes (`.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs`, `.cjs`) and is either named `*.spec.*` or `*.test.*`, or below a directory segment exactly `__tests__`, with neither an attributed def nor a test project behind it. |

**Vocabulary growth.** `why` and `outcome` may each gain a new word over time without a
`schema_version` bump, the same way an added key never bumps it. A consumer must treat a `why`
or `outcome` value it does not recognise as opaque -- skip it rather than fail.

**TypeScript-family tables.** `refs` and `read` answer the five TS/TSX/JS edge kinds in tables of
their own, keyed by the edge-kind name: `call`, `jsx-use`, `dispatch`, `import` and `value-use`, in that order,
appended to `inbound` after `overrides` and, under `--out`, to `outbound` after `imports`. A table
joins the object -- and the default and `--compact` renderers print it -- only when its total is
non-zero, the rule `implements`/`overrides` already follow, so an answer with no TS edge keeps the
exact bytes it had before these tables existed. They share the one inbound cap and ranking (and,
outbound, the one outbound cap) with every other kind. An inbound `import` row is an import
statement or named re-export binding the queried definition; an outbound `import` row is one bound
definition of one statement, so a statement binding two names is two rows, each naming its own
`to`. The kinds are read by edge kind, not by the file's language, so a JavaScript caller answers
too; that surface is not measured.

**`local`.** A TS/JS file-scope definition that is not exported carries `"local": true` after
`endLine` in `graph.json` and the fragment cache. A definition named by statement-form
`export default <name>` does not clear the marker. It stays `"local": true`, and access by its own
name from another file stays unbound. A definition named by clause-form
`export { <name> as default }` is exported, so its row omits the key. An import by its own name
binds it as for any exported definition. A default import binds the definition in both forms.
Exported definitions omit the key, as do C# and Rust definitions. Each TS/JS definition also
contributes a `names` row with its declaration line and no `owner`; this lets `find` show the
declaration. `read` and `refs` do not add a local marker to their output. An exported definition
wins a bare-name tie, while an exact id selects the local.

**`bound_defs`.** In `graph.json`, a TS `import` edge carries `bound_defs` after `via`, present
only when non-empty: the ids of the definitions its named, default and type-only bindings (or a
named re-export's names) resolve to, in binding order with duplicates dropped. Each id is declared
in that edge's own `to_file` -- a name reached through a barrel sits on the `via` edge to its
declaring file -- so the field never adds an edge. A namespace, whole-module `require`,
side-effect or `export *` statement binds no name and yields no `import` row; its namespace member
calls still answer as `call` rows. A `graph.json` written before the field existed loads and
answers with no `import` table until the next `map` rewrites it.

**`inside`.** In `graph.json` schema 4, an edge of the nine inbound kinds (`inherits`,
`uses-type`, `uses-member`, `import`, `call`, `jsx-use`, `dispatch`, `implements` and `overrides`)
carries `inside` as its last key when its reference lies inside the declaration of its target in
the same file. The value `"target"` marks a reference inside the target's own declaration. The
value `"enum"` marks a reference to an enum member that lies inside the declaration of its enum
but outside the member. `map` decides from the parser points it records in the fragment cache. So
a reference from a sibling declaration or from top-level code on the first or last line of the
declaration gets no key. An edge without a recorded point, which is a compiler-discovered
`uses-member` edge or an inline Angular template edge, gets the key when its line is inside the
line span of the target. `read` hides each row whose edge has the key: `"target"` always, and
`"enum"` only when `read` names the enum itself. `refs` and the other verbs do not read the key,
and no query answer shows it. On a schema-3 `graph.json`, `read` hides a row when its line is
inside the line span of the declaration, until the next `map` rebuilds the graph.

**Unresolved TypeScript imports.** `graph.json` schema 3 appends `unresolved_imports` only when a
declared-mode scope has imports without an indexed implementation target. A row has `from_file`,
`from_line`, `target` (the source specifier) and one closed `reason`; see the
[reason vocabulary](typescript-modules.md#unresolved-imports). `stats.ts` appends
`unresolved_import_reasons` (reason to count), `unsupported_mode_scopes` (config and mode),
`refused_config` (file and failing field), and `non_literal_dynamic_import_count` when those values
are non-empty. An absent key means there are no records of that kind. These graph additions do not
change its schema version or the query-answer `schema_version`.

**Test files by name.** `tests` counts a file ending in `.ts`, `.tsx`, `.mts`, `.cts`,
`.js`, `.jsx`, `.mjs` or `.cjs` when its name matches the `test-path` rule above
and neither the attribute nor the project vouch reaches it. Such a row
writes `via: "path"` where a project-vouched row writes `via: "project"`, and the default
renderer marks it ` (test path)`. `impact`'s `testsAffected` reads the same definition.

None of these additions changes the query-answer [schema_version](#schema_version).

`why` is derived entirely from what the graph already persists on the edge that produced the row:
its kind, and, for a `uses-member` edge, its `tier` (`ext`, `guess`, or absent, meaning precise).
An `impact` row can fold more than one edge kind into a single per-file summary; when it does,
the strongest evidence wins -- an explicit `ctor-di` site over a plain resolved reference, over
the broader interface hop, over a guess, in that order. The TS kinds are resolved references;
within that slot the lowest referencing line wins, so a TS row usually reports `import`.

A `bus-hop` joins that same fold, one step past a guess: `ctor-di`, then a resolved reference, then
an ambiguous one, then the interface hop, then a guess, then a `bus-hop` -- never displacing any of
the five, since every one of them is at least a confirmed edge the resolver merely guessed the
target of, where a `bus-hop` is a candidate the analyzer found in source with runtime routing still
unverified. A file whose only path back to the seed crosses a `bus-hop` keeps that possible-route
marker through later ordinary-reference hops; one that also has an independent non-bus path drops
it and reports that path's stronger `why` instead (`impact`'s `busOnly` row key -- see
[`bus-hop`](#bus-hop)).

## `freshness`

`refs`, `read`, `impact` and `tests` (`find` has no `--json` shape) append a top-level `freshness`
object after `outcome`. Only the optional [`indexCoverage`](#indexcoverage) can follow it.
`occurrenceIndex` is a *row* key nested
inside `inbound`/`outbound` several levels down, never a top-level sibling of `freshness` -- the
two never share an adjacency to describe. `freshness` is always present under `--json`, on every
outcome, not only a resolved hit: it is a property of the index at query time, not of the specific
query.

`freshness.state` is one of three words:

| `state` | Meaning | Other keys |
| --- | --- | --- |
| `"fresh"` | The worktree asking published this index, at the working tree's current HEAD, and no indexed byte differs from what the index recorded. | none |
| `"stale"` | The index is behind the working tree. | `indexedHead`, `currentHead` (both full-length, unlike the truncated stderr warning), `changedFiles` (indexed files and configuration inputs whose bytes differ from the indexed bytes, plus added and deleted relevant files) |
| `"unknown"` | Freshness could not be established either way. | `reason`, one of the words below |

`freshness.reason` is one of six words:

| `reason` | Meaning |
| --- | --- |
| `"no-index-state"` | No `index-state.json`, an unreadable or older record, or graph/manifest identities already inconsistent with the publication certificate when the query begins. A missing record stays silent; static uncertifiability asks for a rebuild. |
| `"digest-table-unavailable"` | The digest table is missing, unreadable/unparseable, of an unsupported format/version, or already belongs to another publication generation. Rebuild with `devscout map`. |
| `"git-unavailable"` | `git rev-parse HEAD` did not resolve, or the `git status` read failed, could not run without the [programs of the repository](../limitations.md), or produced output this build cannot parse. Also a relevant non-UTF-8 configuration path, which remains outside the supported configuration-input domain. Indexed source paths compare their exact native bytes. |
| `"other-worktree"` | The index was published by a different worktree of this repository. Run `devscout map` here to publish this worktree's own index. Also a nested repository or submodule that the index of the outer repository answered; run `devscout init` in the nested folder to give it its own index. |
| `"validation-budget"` | The change set exceeded one of the validation caps (5,000 `git status` entries, 2,048 candidate paths, or 16 MiB of candidate bytes), so freshness could not be verified inside the budget. |
| `"index-changed"` | A record/generation or graph/manifest transition was observed during the query, the digest table changed during its strict read, or a `map` is running or was interrupted. |

Freshness requires a usable digest table matching the published generation, even on a clean
working tree. A copied or restored artifact with a different file identity is uncertifiable;
equal bytes do not repair its certificate. Static metadata failures give rebuild advice without
claiming movement during the query. An observed transition takes precedence over a static failure.

`changedFiles` counts files by their bytes, never by size or modification time. It includes the
configuration inputs that model discovery reads: an edited `.csproj`, `Directory.Build.props` or
`Cargo.toml`, and a new file the walk would index. It also includes the inputs that TypeScript
resolution reads: a `tsconfig.json`, a `tsconfig.base.json`, a relative `extends` target, and the
`package.json` and `pnpm-workspace.yaml` files of a package walk. An `extends` target that was
missing at map time counts when it appears. A file that Git ignores is not counted.

Both stderr and `--json` come from one validation per invocation, so they describe one reading of
one moment. Every verdict but a genuinely fresh index and two silent cases has its own stderr
line; stderr stays silent for a missing record and for unavailable Git. The stale line keeps the
wording earlier releases used.

This exposes, to a programmatic consumer, exactly the conditions the stderr lines describe for a
human, computed from the same validation and never able to disagree with it. No native precise
tier is upgraded or downgraded by this key -- it says whether the index is current, not whether
any individual row is trustworthy.

## `stale`

A row of an inbound or outbound table on `refs`/`read` carries `"stale": true` when its file was
edited or deleted since the map. `line` is then the recorded line, and `source` is absent. The key
is the row's last key and is absent from a row of an unchanged file. It compares the file with the
content that `map` recorded, so it also works where `freshness` is `unknown`, for example in a
folder without Git or when Git cannot run without the programs of the repository.

A declaring site in `sites` carries the same key after `line` when its file changed. A candidate of
an `ambiguous` answer carries it last, on `refs`, `read`, `impact` and `tests`, and so does the
candidate object of a `--pick all` section.

`read` puts the same key last in `span` when the declaring file changed. `source` is empty when the
recorded first line no longer holds the declared name.

Text output shows `(file changed since map)` in place of the source, and `--compact` adds `s` to
the line number. A `def:` line, a candidate row and a file row of `find` end with the same words.

This key is additive under the forward-compatibility rule above, and `schema_version` does not
move.

## `indexCoverage`

`refs`, `read`, `impact` and `tests` append `indexCoverage` after `freshness` when the last `map`
left something out, or when a resolved answer holds no row. What `map` left out is a fact of the
index, so it is present on every outcome, also beside rows. The key is absent when there is nothing
to state.

```json
"indexCoverage": {
  "scope": ["src"],
  "unreadFiles": { ".cshtml": 12, ".vb": 3 }
}
```

| Key | Meaning |
| --- | --- |
| `scope` | The mapped folders, when the last `map` did not cover the whole root. A caller outside them is not in the answer. |
| `unreadFiles` | File type to count: files that can call C# code and that `map` does not read. |
| `skippedFiles` | C# files that `map` skipped because they are nested too deeply, at most 20 paths. |
| `skippedFileCount` | How many files were skipped in all. Present with `skippedFiles`. |
| `unindexedCallShapes` | Uses of the symbol that the index does not record, only on a resolved answer without a row about C#, Rust, TypeScript or JavaScript. The list depends on whether the answer is about a type or a member. `tests` and `impact` answer a member as its declaring type, so a member or a file gets both lists there. |

Each key is present only when it is not empty. The text formats print one line, `index coverage: …`,
before the `next:` line. It leaves out `unreadFiles` and `skippedFiles` where they do not matter: it
shows `unreadFiles` only when a C# symbol has no row or nothing matches the name, and `skippedFiles`
only on an answer without a row; see [the command reference](cli.md#output-formats).
The key changes no exit code and no `outcome`.

## `occurrenceIndex`

Two rows of one inbound or outbound table on `refs`/`read` can otherwise serialize to
byte-identical JSON objects -- for example, two calls to the same target on the same line. When
that happens, each of the colliding rows carries `occurrenceIndex`: a 0-based integer, assigned in
the table's existing stable emission order, appended after `why` (only [`stale`](#stale) can follow
it) and
omitted (`Option::is_none`) on every row that has no such collision. It is present **only** when
two or more rows of the *same table* of the *same answer* would otherwise be indistinguishable on
every other field they carry.

`occurrenceIndex` is scoped to one table of one answer against one graph snapshot. It is **not** a
cross-query, cross-table or cross-snapshot identity: the same call site can carry a different
`occurrenceIndex` on a later run against a changed snapshot, or none at all once a sibling that
used to collide with it is edited away. A consumer that needs a stable identity across runs must
not read this field as one.

A row truncated away by an existing cap (`INBOUND_CAP`/`OUTBOUND_CAP`/`--all` lifts both) is
counted in the table's own `dropped`, exactly as before this field existed, and is never assigned
or implied an `occurrenceIndex` -- truncation stays truncation, never a silent merge.

This key is additive under the forward-compatibility rule above: it is new, appended last, and
`schema_version` does not move.

## Angular template reads

Local declarations follow Angular 18.2.x, pinned to 18.2.10. They produce no member edge
and no `unknown-member` row. An uncertain scope region gives `unparsed-expression` and no
speculative member rows; an unbounded region refuses the complete template.

A `refs` or `read` member answer whose owner is a TypeScript class carries
`"memberReads":"angular-templates-only"` in each member object, just before `next`. Its rows are
Angular template reads only, because TypeScript member reads are not indexed. The text and
`--compact` answers print one line before the `next:` trailer:
`note: rows are Angular template reads only. TypeScript member reads are not indexed.` The key and
the line are absent from every other answer, C# member answers included.

`graph.json` appends `template_unsupported` last, only when it has a row. Each row is
`{file, line, reason}`, sorted by file, then line, then reason in the order below:

| `reason` | The site |
|---|---|
| `control-flow-block` | a specifically unmodeled header whose surrounding scope is proven. Supported built-in blocks bind normally. |
| `unparsed-expression` | a binding, event, microsyntax or interpolation expression that the scanner cannot parse or refuses whole, for example a use of `this` outside the [bound forms](../explanation/resolution.md#angular-templates) |
| `template-url-unresolved` | a literal `templateUrl` that names no file in the indexed root |
| `template-url-non-literal` | a `templateUrl` whose value is not one plain string literal |
| `unknown-member` | a read that is not a template local, not `true`, `false`, `null`, `undefined`, `this` or `$any`, and not a member of the component class. A member inherited from a base class is one. |
| `inline-template-substitution` | a `template` whose value is not one plain string literal |

`stats.ts.template_unsupported_count` is the row count, also omitted when zero. A repository
without a component class has neither key. Template edges count in
`stats.edges_by_kind.uses-member`. These graph additions do not change the graph schema version
or the query-answer [schema_version](#schema_version).

## `bus-hop`

A publish site is a call whose callee is a member access (`a.M(…)`, `this.M(…)`, `base.M(…)`), a
bare identifier or generic name (`M(…)`, `M<T>(…)`), or a conditional member binding
(`a?.M(…)`). All three callee kinds follow the same verb and message rules.

A publish-method name whose first word is `Handle` or `Bind` is excluded by the word rule,
including for member-access calls. These guard words intentionally remove previously admitted
member-call `bus-hop` rows such as `HandlePublish` and `BindSend`. `HandlerPublish` and
`BindingSend` remain admitted by the word rule: `Handle` and `Bind` are not whole words at the
start of those names.

`refs`/`read`'s `bus` table is a separate, always-built table (`RefsModel.bus`, after `memberRefs`
and before `outcome` on the top-level JSON object) combining every inbound (this symbol is the
handler) and outbound (this symbol's own file publishes) `bus-hop` row for the resolved symbol.
Neither `freshness`'s true-last-key position nor `occurrenceIndex`'s row-collision rule changes:
both are about different tables and a different scope than this one. An array message is
identified by its element's id followed by its array suffix (`[]` for one array layer): a single
message and an array of that same message are distinct identities on both sides of a hop. An
array of arrays is not yet told apart from a single further layer -- a named gap.

Every bus-hop row is a **possible route with runtime routing unverified** -- a candidate type
relationship the analyzer found in source, never a confirmed delivery. This is stated three ways:

- **Text.** Every rendered bus-hop line (`refs`/`read`) ends with the words `(possible route,
  runtime routing unverified)`.
- **`--json`.** The row's own object carries an additive `possibleRoute` key (its true last key,
  after `handlers`): `{"unverified": true, "verify": {"publisher": "<file>:<line>", "message":
  "<id>", "handler": "<id>", "handlerFile": "<file>"}, "missingEvidence": [...]}`. `verify` names
  the exact identity a human would re-check by hand; `missingEvidence` is a fixed list of the
  evidence classes this analyzer never establishes at all (receiver registration at runtime,
  endpoint/routing topology, host co-location) -- never a search this analyzer ran, only the
  classes it cannot see from source.
- **`--compact`.** The row collapses to its existing terse marker (`file:line` plus the direction
  letter) with a trailing `?`, and the block's own header names the path back to the full row
  (`bus-hop (? = possible route, rerun without --compact for the full row)`).

`impact`'s blast radius carries the same uncertainty downstream, in both directions: a seeded
handler reaches its publishers (the reverse hop `refs`/`read` also show), and a seeded publish site
-- or a symbol whose declaration contains one -- reaches its candidate handlers in turn, at every
later hop within the requested depth and the shared brake, the same as every other edge kind.
`--no-bus` reproduces the answer neither direction would have contributed, byte for byte.

A row whose only path back to the seed crosses a bus hop, at any hop depth, discloses it the same
three ways a `refs`/`read` bus-hop row does:

- **Text.** The row's line ends with the words `(possible route, runtime routing unverified` plus,
  since an `impact` row carries no message/handler fields of its own otherwise, the identity to
  re-check: `: message=<id> handler=<id> handlerFile=<file>)`.
- **`--json`.** The row carries an additive `busOnly: true` key (`--json`, after `why`) plus a
  `possibleRoute` object shaped exactly like a `refs`/`read` bus-hop row's own (`unverified`,
  `verify`, `missingEvidence`), fed from the specific hop the row's marker traces back to -- the
  lowest by (publisher file, line, message, handler) when more than one hop could have supplied it.
  `busOnly` is kept alongside `possibleRoute`, never replaced by it.
- **`--compact`.** The row carries a trailing `?` marker and a pointer to rerun without `--compact`
  for the full row, the same shape `refs`' own compact bus block uses.

A row also reached by an independent non-bus path -- at that hop or an earlier one -- carries
neither: its stronger evidence (the `why` a non-bus edge kind supplies) stands on its own, the same
way an explicit `ctor-di` site already outranks a plain reference, and it discloses no bus-hop
identity at all.

`tests` carries the same disclosure for its OWN bus-hop half: a test file that PUBLISHES to the
seeded handler, over a bus hop, is a possible route the same three ways -- its own `bus-hop` table
(text and `--compact` blocks, and a `--json` `bus-hop` key mirroring `refs`' own) reuses the
identical row shape and wording `refs`/`read` already use. These rows are counted in neither
`testFileCount`/`refCount` nor their heuristic twins: a possible route must never inflate precise
test coverage.

Nothing here adds a graph field, a schema field, a `why` word or an evidence word: this is
query-time rendering over facts the graph already carries (see [`why`](#why) for `bus-hop`'s own
weakest-evidence place in the fold-when-more-than-one-kind-fired rule).

## One worked example per verb

Each example below is a real `--json` run against a fixture in this repository
(`fixtures/conformance/csharp/`, copied into its own throwaway git repo and mapped), reformatted
for readability. `_store`/`store` are the only two callers of `InMemoryCatalogStore.CountItems`;
`CatalogStoreTests` is the only test file; `ICatalogStore` is the interface `InMemoryCatalogStore`
implements. These four examples predate the `freshness` key and are kept focused on the
pre-existing shape, so its top-level object is elided from each -- see the `## freshness` section
above for its own shape and the three states it can carry; every example below still gains it as
its true last key on every real run.

### `refs`

```
devscout refs CountItems --json
```

```json
{
  "schema_version": 2,
  "status": "members",
  "query": "CountItems",
  "members": [
    {
      "schema_version": 2,
      "status": "resolved",
      "query": "CountItems",
      "id": "Widgetworks.Catalog.InMemoryCatalogStore.CountItems",
      "kind": "member",
      "sites": [{ "file": "InMemoryCatalogStore.cs", "line": 9 }],
      "inbound": {
        "inherits": { "total": 0, "dropped": 0, "rows": [] },
        "uses-type": { "total": 0, "dropped": 0, "rows": [] },
        "uses-member": {
          "total": 2,
          "dropped": 0,
          "rows": [
            {
              "file": "CatalogController.cs",
              "line": 9,
              "source": "return _store.CountItems();",
              "why": "uses-member-precise"
            },
            {
              "file": "CatalogStoreTests.cs",
              "line": 12,
              "source": "Assert.Equal(0, store.CountItems());",
              "why": "uses-member-precise"
            }
          ]
        }
      },
      "ambiguous": {
        "inbound": { "total": 0, "dropped": 0, "rows": [] },
        "outbound": { "total": 0, "dropped": 0, "rows": [] }
      },
      "manifestGap": 0,
      "next": [["tests", "Widgetworks.Catalog.InMemoryCatalogStore.CountItems"], ["impact", "InMemoryCatalogStore.cs"]],
      "outcome": "hit"
    }
  ],
  "next": [["tests", "Widgetworks.Catalog.InMemoryCatalogStore.CountItems"], ["impact", "InMemoryCatalogStore.cs"]],
  "outcome": "hit"
}
```

`CountItems` is a bare member name, so `refs` answers under the `members` wrapper (one entry per
declaring type -- here, just `InMemoryCatalogStore`); the wrapper and each member both lead with
their own `schema_version`.

### `read`

```
devscout read InMemoryCatalogStore --json
```

```json
{
  "schema_version": 2,
  "status": "resolved",
  "query": "InMemoryCatalogStore",
  "id": "Widgetworks.Catalog.InMemoryCatalogStore",
  "kind": "class",
  "span": {
    "file": "InMemoryCatalogStore.cs",
    "startLine": 5,
    "endLine": 18,
    "source": "public class InMemoryCatalogStore : ICatalogStore\n{\n    private readonly List<string> _items = new();\n\n    public int CountItems()\n    {\n        return _items.Count;\n    }\n\n    public void AddItem(string name)\n    {\n        _items.Add(name);\n    }\n}",
    "why": "declaration"
  },
  "sites": [{ "file": "InMemoryCatalogStore.cs", "line": 5 }],
  "inbound": {
    "inherits": { "total": 0, "dropped": 0, "rows": [] },
    "uses-type": {
      "total": 3,
      "dropped": 0,
      "rows": [
        {
          "file": "CatalogController.cs",
          "line": 5,
          "source": "private readonly InMemoryCatalogStore _store = new InMemoryCatalogStore();",
          "why": "uses-type",
          "occurrenceIndex": 0
        },
        {
          "file": "CatalogController.cs",
          "line": 5,
          "source": "private readonly InMemoryCatalogStore _store = new InMemoryCatalogStore();",
          "why": "uses-type",
          "occurrenceIndex": 1
        },
        {
          "file": "CatalogStoreTests.cs",
          "line": 11,
          "source": "var store = new InMemoryCatalogStore();",
          "why": "uses-type"
        }
      ]
    },
    "uses-member": {
      "total": 2,
      "dropped": 0,
      "rows": [
        {
          "file": "CatalogController.cs",
          "line": 9,
          "source": "return _store.CountItems();",
          "why": "uses-member-precise"
        },
        {
          "file": "CatalogStoreTests.cs",
          "line": 12,
          "source": "Assert.Equal(0, store.CountItems());",
          "why": "uses-member-precise"
        }
      ]
    }
  },
  "ambiguous": {
    "inbound": { "total": 0, "dropped": 0, "rows": [] },
    "outbound": { "total": 0, "dropped": 0, "rows": [] }
  },
  "manifestGap": 0,
  "next": [["tests", "Widgetworks.Catalog.InMemoryCatalogStore"], ["impact", "InMemoryCatalogStore.cs"]],
  "outcome": "hit"
}
```

The declaration span carries `"why": "declaration"` -- it quotes the def's own source, not an
edge -- while the inbound rows below it carry the ordinary edge-derived words.

### `impact`

```
devscout impact ICatalogStore --json
```

```json
{
  "schema_version": 2,
  "query": "ICatalogStore",
  "status": "resolved",
  "kind": "symbol",
  "seedFiles": ["ICatalogStore.cs"],
  "hops": 2,
  "totalAffected": 3,
  "rows": [
    {
      "file": "InMemoryCatalogStore.cs",
      "hop": 1,
      "viaCount": 1,
      "ambiguousCount": 0,
      "topSymbols": ["ICatalogStore"],
      "topSymbolsMore": 0,
      "score": 0.3195320656137759,
      "fromLines": { "direct": 5 },
      "why": "inherits"
    },
    {
      "file": "CatalogController.cs",
      "hop": 2,
      "viaCount": 3,
      "ambiguousCount": 0,
      "topSymbols": ["InMemoryCatalogStore"],
      "topSymbolsMore": 0,
      "score": 0.15227392859677333,
      "fromLines": { "direct": 5 },
      "why": "uses-type"
    },
    {
      "file": "CatalogStoreTests.cs",
      "hop": 2,
      "viaCount": 2,
      "ambiguousCount": 0,
      "topSymbols": ["InMemoryCatalogStore"],
      "topSymbolsMore": 0,
      "score": 0.15227392859677333,
      "fromLines": { "direct": 11 },
      "why": "uses-type"
    }
  ],
  "dropped": 0,
  "manifestGap": 0,
  "heuristicAffected": 0,
  "testsAffected": 1,
  "next": [["refs", "Widgetworks.Catalog.ICatalogStore"]],
  "outcome": "hit"
}
```

`InMemoryCatalogStore.cs` is affected at hop 1 because it declares the base-list edge to
`ICatalogStore` itself (`why: "inherits"`); the other two files are affected at hop 2 because
they use `InMemoryCatalogStore`, the hop-1 file, as a type (`why: "uses-type"`).

### `tests`

```
devscout tests InMemoryCatalogStore --json
```

```json
{
  "schema_version": 2,
  "status": "resolved",
  "query": "InMemoryCatalogStore",
  "symbol": "Widgetworks.Catalog.InMemoryCatalogStore",
  "defFiles": ["InMemoryCatalogStore.cs"],
  "rows": [
    {
      "file": "CatalogStoreTests.cs",
      "testDefs": ["Widgetworks.Catalog.Tests.CatalogStoreTests"],
      "lines": [11, 12],
      "refCount": 2,
      "why": "test-attribute"
    }
  ],
  "testFileCount": 1,
  "refCount": 2,
  "heuristicFileCount": 0,
  "heuristicRefCount": 0,
  "next": [["impact", "InMemoryCatalogStore.cs"]],
  "outcome": "hit"
}
```

`CatalogStoreTests` earns its row because it declares `CountItems_StartsAtZero`, a def carrying
xUnit's `[Fact]` attribute -- `why: "test-attribute"`. The other ways a `tests` row is earned are
`test-project` (the file's unit is in a project marked `test`, with no attributed def of its own)
and `test-path` (a TypeScript/JavaScript file with one of the eight listed suffixes
named as a test, with neither of the other two).

#### `nameHint`

`nameHint` is additive. When the answer has no row and no possible route, the key can appear. A
matching test file in the index is the other condition. The value is one object per matching file,
in path order:

```json
"nameHint": [
  {
    "file": "FooTests.cs",
    "references": ["App.Bar"],
    "referenceTotal": 1
  }
]
```

The key is a file-name hint and not test evidence. A name match means the file and the symbol share
a stem. It does not mean that the file tests the symbol. A consumer must not read `nameHint` as
coverage. A symbol with at least one row carries no `nameHint` key at all. So does a file reached
over a possible route. `schema_version` stays `2`.

### JS/TS partial reference coverage

Applicable `refs` and the reference tables reused by `read` append `referenceCoverage: "partial"`
in the optional-field slot before `next`/`outcome`. Applicability follows the target, ambiguous
candidates or explicitly queried JS/TS file, including mixed-language graphs and selected sections.
An empty resolved `refs` answer retains `status: "resolved"`, uses `outcome: "zero-hit"` and exit 3,
and adds `referenceCoverageNote: "no indexed references; this does not mean the symbol is unused."`.
Requested outbound rows count toward emptiness. Hits use exit 0; misses retain not-found and
`fallback-advised`, while file-qualified JS/TS misses still carry coverage. `read` retains its
successful declaration outcome. Schema version remains 2. A bare miss with no identifiable language
and C#/Rust-only answers gain no coverage field.

## Interface member callers

C# implementing member answers from `read` and `refs` append `interfaceCallers` after the
existing payload extensions, before `next` and `outcome`. It is absent when no uniquely
attributable recorded member implements relation exists. Member answers retain their
existing `members` wrapper and schema version.

```json
{"interfaceCallers":[{"interfaceMember":"Lantern.IChime.Ring","sites":[{"file":"Chime.cs","line":4}],"callers":{"total":1,"dropped":0,"rows":[{"file":"Listener.cs","line":8,"source":"chime.Ring();","why":"uses-member-precise","possible":true}]}}]}
```

Each group names a canonical interface member and its recorded declaration sites. Its
`callers` table retains the existing inbound row fields, including source, verification tier
and occurrence index when present, and appends `possible: true` last. The original evidence
is a reference to the interface member; it does not prove dispatch to this implementation.
Possibility does not turn a precise edge into a guessed edge.

Direct inbound counts remain unchanged. One separate per-answer budget equal to the inbound
cap is spent across groups in canonical interface-member order, then existing caller order.
Every group's total equals shown rows plus dropped rows; totals count graph occurrences per
interface provenance group. Duplicate relation facts do not multiply callers. A linked
interface without callers retains an empty table. A positive possible-caller total yields
`hit` even when its rows are capped away; a counterpart alone does not change `zero-hit`.
`refs --all` lifts the possible-caller budget. `read` adds no flag. `--no-dispatch` removes
the projection and `--no-guess` applies the existing caller-edge tier filtering.
