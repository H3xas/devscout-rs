# How names resolve

devscout answers from a graph of definitions and references built from source alone. This page
explains how a reference becomes an edge, which tier the edge carries, and the shapes the resolver
decides differently from a compiler. The user-facing summary of each limit is in
[Limitations](../limitations.md); the terms are defined in [Concepts](../concepts.md#glossary).

## Heuristic tiers

**Heuristic `uses-member` edges carry a `tier`: `ext` or `guess`.** `ext` is C#'s own
extension-method lookup — an exact `(member, this-type)` bucket, matched arity, generic unification,
and namespace visibility including enclosing namespaces, vetoed the moment an in-graph receiver
already declares the member — whose one unverifiable case is a receiver outside the graph that
itself declares the member. `guess` is a name match among the defs that declare the member, bounded
by a uniqueness cap, the call-shape rule (a call is never vouched by a property or field), and the
receiver-assignability rule (an external receiver's guess must be nominally assignable to it).
Neither tier's edges become the premise of a further `impact` hop; `--no-guess` drops the `guess`
tier from `refs`/`read`/`impact`/`tests` while keeping `ext`; compact output marks the two `x`/`h`.
Precise edges carry neither `heuristic` nor `tier`.

**A name an eligible alias answers is settled, not unanswered.** A `using` alias names a namespace or a
type. When its target names nothing the graph holds, the name is something outside the graph. The
`guess` tier draws an empty pool for that name, as it does for a narrowed-away qualifier. So no
edge goes to a same-named member. The rule covers a bare name and a dotted name whose head the
alias rewrote. It covers both consumers: a type qualifier and a recorded receiver type. It applies
at every alias level, including a compilation unit and a `global using`.
An alias skipped because its name carries type arguments does not settle the name; ordinary
lookup, including global uniqueness, continues.

### Receiver typing

Receiver typing covers `this.` and `base.` qualifiers, `?.` bindings, a local's `await`ed
initializer, cast- and pattern-designated locals, typed `out` parameters, and a one-hop call-chain
tail. A chain more than one hop deep or through `?.`, a lambda parameter neither lambda rule below
types, a receiver typed only by inference the syntax itself does not show, a `dynamic` receiver, and
a `using static` import stay unrecorded, so those shapes resolve through the untyped name-only tiers
or not at all.

### Names without a receiver

A C# call written `M(…)` or `M<T>(…)`, and a field, property or constant read as `Name`, follow the
order of the language: names bound in the member first, then each enclosing type from the inside
out, and in each type the type itself before its base classes. For a read, the first
type that holds the name decides. For a call, it is the first type with an overload that takes the
number of arguments. The answer is one precise edge or none; no heuristic tier guesses at such a
name. As for every reference, the edge names the type, and its file is the first part of a partial
type by path, also when the member stands in another part.

A name bound in the member counts only where C# keeps it in scope: a lambda parameter inside its
lambda, a loop variable inside the loop, a range variable from its clause to the end of the query.
`@Name` and `Name` are the same name in the member.

Something the index does not know never counts as agreement. A name gives no edge when its lookup
reaches:

- a type with more than one declaration, unless each one is `partial` and all are in one known
  project. The index holds one entry for a full name, so two declarations can be two types. A folder
  with two project files leaves the project of its files unknown. In a repository without a project
  file, two declarations prove nothing, and a base name is read as if all files were one project;
- a type with two base classes, one in each branch of an `#if`;
- a type, a namespace, an import or a member that is written with `@` or an escaped letter, because
  the index holds the two spellings as two names. Types are compared by their simple name in the
  whole index, and a read whose name is such a type name gives no edge either.

A base class counts as one that the index does not hold when its name can mean another type: the
name is qualified or generic in a way that no indexed type matches, only a unique name elsewhere in
the index fits it, the project of one of the files is unknown, or a type nested in an enclosing type
could have the name. A name that starts with `global::` or an extern alias counts so too, because the
index keeps it without that part. A base name is read under the `using` directives of the file that writes it.

A call gives no edge when:

- a local, a parameter, a local function, or a field or event of the type carries the name;
- a type farther up the base chain has a method of that name that takes the same number of
  arguments, because C# then chooses by the arguments. Two equal signatures decide nothing either:
  a named argument, a constraint or `static` can rule the nearer one out. One shape keeps the edge:
  each type has one method of the name, none with a `ref`, `out` or `in` parameter, and the nearer
  ones are overrides, and the index holds every base and every part of these types. The overloads of
  `object.Equals` and `object.ReferenceEquals` count;
- a type in the chain has a base outside the index, is `partial` with one part in the index, or has
  text that the parser could not read, and the call passes an argument or a type argument, or no
  method of the name without parameters is found. A method that the index does not hold could then
  take the call;
- the nearest type that holds the name has no overload for the argument count;
- a type in the chain has a field, property or event of that name, or a primary-constructor
  parameter, in any part of a partial type;
- only a `using static` import supplies the name.

A read is recorded only where the syntax proves that the value is used: an argument, an operand, an
initializer, a condition, a returned value and similar places. The target of an assignment, the
operand of `++` and `--`, a deconstruction target, and a `ref` or `out` argument are not reads. An
attribute argument, the operand of `nameof`, a name that is itself the source or a key of
a `join` clause (`join y in _rows`), and a constant in a pattern other than a relational one
(`> Max`) give no edge either. Nor does the start of a path in a pattern: in `{ Chains.Count: > 0 }`
the member is one of the matched value, and in `e is Events.Placed` C# takes a type first. A read
also gives no edge when:

- a local, a parameter, a local function, a type parameter of the member or of an enclosing type,
  or an event of the type carries the name, or an accessor binds it (`value`, but not in `get`, and `field`);
- a type in the chain has a method, an event or a nested type of that name, or a primary-constructor
  parameter;
- the name stands before a `.` and equals the name of its declared type (`Status.Active` beside
  `Status Status`), because C# can then take the type. An array or a nullable type
  counts by its element type. When the index has no type recorded for the field or
  property itself, as for a predefined type such as `string`, any indexed type of that name is
  enough;
- the name stands before a `.` and a `using` alias of the file has it;
- two base interfaces declare it.

Neither a call nor a read gives an edge when the parser could not read a part of the member that
holds it, because the names that the member binds are then not known. The grammar has neither the C#
14 assignment `a?.B = c` nor `extension` blocks. Where one of them hides the end of a member, the
rest of the type gives no edge either, and no use gets an edge to a name that only the rest
declares. The parser can then also end the type too early and take its last members as members of
the type around it, so the same holds for that type. A type that is declared behind such a place
keeps the edges to its own members, but gives none to its bases or to the types around it.

Neither a call nor a read gives an edge to a farther type when:

- only an outer type could answer, and a nearer type has a base outside the index;
- the use is in an interface that has a base outside the index, and another base holds the name;
- a nearer type is `partial` with one part in the index, or the parser could not read a part of it,
  because the missing text can declare the name;
- a base type declares the member `private` or `internal`, because the calling type may not see it.
  For a call, one such method of the name in any base is enough, also when a nearer type has the name;
- a method of `System.Object` has the name, and only an outer type declares it.

### Lambda parameters

The collection-element rule reads the receiver's shape, not its meaning: a call's first
single-parameter lambda takes the element type of any array or single-type-argument generic receiver
(`Task<T>`, `Lazy<T>`) the way `List<T>` gives it.

A lambda handed straight to an in-graph method or extension method has each of its parameters typed
positionally from that method's delegate parameter (`Action<T, ..>`, `Func<T, ..>`, `Predicate<T>`,
`Expression<>` of those, or a declared `delegate`) when every overload that can take it agrees; a
callee outside the graph, a generic delegate parameter, a callee reached through a chain or through
another untyped lambda parameter, a named argument, and a parameter name that two lambdas in one
member bind to different callees leave the parameter untyped.

## Declaring-type binding

**A precise `uses-member` edge binds the type that declares the member, as far as names, arity and
known argument types can tell.** The declaring type in the receiver's static chain — inherited,
overridden and hidden members, interface members through interface, implementing-class and
base-interface receivers, static members through bare, qualified and generic derived type names — is
what the edge targets. An explicit interface implementation is a member only of its interface, so
`this.M()` in a class that both inherits a public `M` and explicitly implements an interface's `M`
binds the base. A same-count overload whose parameter types reject a written argument's known type
is skipped, and the walk continues to the base, sibling-interface or extension overload that accepts
it; an argument of unknown type leaves every same-count overload available.
Without compiler facts, a read of a private property or field from outside its declaring type gets
no precise edge to that type. This holds for a property or field that a class, struct or record
declares. The lookup goes on to the in-graph bases, so a private `new` field or property hides no
base member from outside. A read from inside the type, from a type nested in it, or from another
part of a partial type keeps its precise edge. A private member in one duplicate declaration does not
suppress the read when another declaration exposes that name.
One shape is decided by information the graph does not carry and binds the wrong side of an
`inherits` edge: an `internal new` member hiding a public base member (only `public` counts as
visible to a receiver other than `this`, so an `internal override` is a silent miss instead). It is
pinned as a known false positive in `fixtures/csharp-direction`.

## Type-argument counts

**A written type-argument count picks between same-named generic siblings.** A receiver written
`Foo<X>` and a base written `Foo` each bind the declaration with that many type parameters, not
whichever of `Foo` and `Foo<T>` the index met first; a name with no declaration at that count keeps
the count-blind answer. A name whose exact count is declared only outside the site's imports now
answers through the same global-uniqueness step a type reference already uses, so a few such sites
resolve elsewhere or turn external instead of binding the wrong count. Explicitly declared generic
`foreach` receivers retain their type arguments, including bounded recovery of a `Box<Item>` header
the parser reads as a comparison. Within a member, same-name declarations share one fact: agreeing
types retain it; conflicting types or a recognized but unrecovered header make it unknown regardless
of loop order, including beside an ordinary typed sibling. This uses the existing flat member table
and construct visibility.
Element-type inference for a `foreach` variable or lambda parameter still records the element type
without its arguments. The bare `IFoo` of `class X : IFoo, IFoo<int>` also reads as no type arguments:
its base list keeps one entry per name and carries the generic one.

**A bare name written with type arguments skips same-named using aliases.** `Box<int>` searches
ordinary types and imports at each namespace level, passing over aliases named `Box` at the site,
outer namespaces, compilation unit and global-using level. Receiver and base probes keep this
distinction even when an internal retry relaxes the type-argument count. Generic heads in argument
compatibility follow the same rule, including nested descriptors and arrays, in each side's file
context. A skipped alias leaves the existing ordinary fallback available: a sole eligible global
type may answer, several remain ambiguous and none leaves the name external.

A name with no written arguments keeps alias eligibility, including internal probes with an
unknown or zero count and a bare alias of a closed generic type. In `Kit.Box<int>`, the plain
namespace-alias head `Kit` is still eligible; in `Envelope<Alias>`, the argument `Alias` is too.

## Qualified names

**A fully qualified name never falls back to its bare last segment.** A dotted reference whose
exact-qualified lookup fails matches only a def whose full path (a nested type's `+` read as `.`)
ends with the text as written, and is external otherwise: `RabbitMQ.Client.ExchangeType.Fanout` does
not bind an in-tree `ExchangeType`, `System.Text.Json.JsonSerializer.Serialize(x)` does not bind an
in-tree `JsonSerializer`, and `expr.Member.Name` does not bind a nested type named `Member`.
`Outer.Inner` still reaches `Outer+Inner`, `Box<string>.Slot` and `global::App.Widget` are read as
the def paths they spell, `Derived.Item` reaches an `Item` declared inside a base of `Derived`, and
a `using` alias at the head of a dotted name is rewritten to its target and looked up exactly. An
alias target, or an alias head's expanded text, that misses by exact id gets one more reading as a
nested type path: the shortest dot-joined head that is a def id, then one `{id}+{segment}` lookup
per remaining segment, so `using S = Lib.Outer.Seal;` binds `Lib.Outer+Seal` and
`using Kit = Lib.Outer;` binds `Kit.Seal` to it alone. A
receiver declared with a qualified generic type (`Widgets.Box<int> b`) takes that same
exact-qualified step with its final segment's type-argument list removed, held to the argument
count the declaration recorded or, with none recorded, to the count the written list carries, so
it binds what the non-generic twin `Widgets.Gadget g` binds. Only the final segment's list comes
off, because a nested type's id joins its container with `+` and a dot-joined candidate can never
name one: a list on an earlier segment, an alias-qualified path, an unbalanced or empty list keeps
the lookup verbatim. A text that several def paths end with stays ambiguous. The scored `guess`
tier is unchanged for a foreign dotted qualifier written in full, so `Vendor.Pkg.Seal.Make()` can
still carry a tagged heuristic edge. The alias exception is the settled name above: an alias head
that finds no def ends the lookup in the scored tier, and no edge goes to a same-named member.

## Nested-type qualifiers

**A static qualifier walks through nested types before its next segment reads as a member.**
`Outer.Inner.Leaf.Value`, with or without a namespace prefix on `Outer`, binds one nested-type
segment at a time from the shortest head that names a type, and emits a single precise edge to
`Outer+Inner+Leaf` with `member` `Value`. The shorter windows of the same chain no longer emit an
edge that names a nested type as if it were a member of its container, which is where a
namespace-qualified head used to bind `Outer` with member `Inner`, and a nested type whose simple
name repeats across containers now binds the container the qualifier names instead of dropping out
as ambiguous. Both the walk and that suppression stand aside for a qualifier the extractor already
typed as an instance receiver, whose name merely coincides with a type's. A chain with no segment
after the nested type, such as `nameof(Outer.Inner)`, emits no `uses-member` edge at all, and a
generic nested type is walked by its arity-less name.

## DI registrations

**A two-type-argument DI service registration records an `implements` edge.** An invocation whose
method name begins `Add` or `TryAdd` and ends `Singleton`, `Scoped` or `Transient` and carries
exactly two type arguments (`services.AddScoped<IContract, Widget>()`) — the keyed and named
spellings included, since the rule is a prefix/suffix shape rather than a fixed name list — records
a type-level `implements` edge from the implementation to the service type, plus a member-level
`implements`/`overrides` edge per implementing/`override` member matched by name and arity; an
ambiguous arity match (two or more candidates) emits nothing. This is what lets `refs`/`read` on a
service interface list its implementations and `impact` on an implementation reach the interface's
own callers through the same widened interface hop a base-list `inherits` edge already uses.
`--no-dispatch` drops both edge kinds from `refs`/`read`/`impact`/`tests`, the same way `--no-guess`
drops the `guess` tier — neither edge kind is ever itself a guess.

## Project model

**The project model reads only `.csproj` and `Directory.Build.props`.** It hand-scans
`ProjectReference`, `Microsoft.NET.Test.Sdk`, and `IsTestProject` — no MSBuild evaluation, no
conditions, no NuGet resolution, and no `.sln`. A file belongs to the nearest ancestor directory
holding exactly one `.csproj`; a directory holding two or more is left unmapped. When a model
exists, a guess never names a def in a project the reference site's project cannot reach, nor a def
in a test project from a non-test site, and a `global using` scopes to the project that declared it.
Without any `.csproj` files, nothing changes.

## Conditional compilation

**Conditional compilation uses the no-build symbol model.** `#if`/`#elif`/`#else`/`#endif` are
evaluated before parsing with no symbol predefined — not `DEBUG`, not `TRACE`, not a
target-framework symbol — so `#if SYMBOL` is inactive, `#else` and `#if !SYMBOL` are active, and at
most one arm of every group is indexed. `#define`/`#undef` inside the file are honored;
`DefineConstants` from a `.csproj` is not read. A condition combines symbols and the `true`/`false`
literals with `!`, `==`, `!=`, `&&`, `||` and parentheses, in that precedence order. A condition
that does not parse is inactive, an `#elif`/`#else`/`#endif` with no group open is ignored, and an
unclosed `#if` runs to the end of the file. Inactive lines are blanked in place (line numbers and
offsets do not move), `#region`/`#pragma`/`#nullable`/`#line`/`#error`/`#warning` are left to the
parser, and a directive-looking line inside a block comment, a verbatim string, or a raw string
literal is not treated as a directive. The `parse` and `spans` diagnostics show the raw tree, both
arms included.

## Generic delegates

**Generic-delegate `typeParams` divergence is under review.** Type-parameter handling for generic
delegate declarations does not yet agree with the rest of the generic ladder; the affected shapes
are under review rather than pinned.

## Compiler facts and the precise tier

**Compiler-fact enrichment measurably moves the `precise` tier's own precision figure.** Once an
admitted artifact is consumed, most references a confirmed compiler fact covers move from the
`precise`/`ext`/`guess` tiers into the `semantic` tier — including references where the compiler
fact merely agrees with what the syntax ladder already found, not only the ones it corrects. What
remains in `tiers.precise` is therefore a different, smaller population (the references no confirmed
fact reached), and its own precision can read measurably lower than the same corpus's syntax-only
`tiers.precise` figure even though the `semantic` tier and the `precise`+`semantic` union both hold
a high floor — see the shipping-gate note in the [compiler facts
guide](../guides/compiler-facts.md#consuming-an-admitted-artifact).

## TypeScript imports

TypeScript and JavaScript file-scope declarations, including declarations in recursively collected IIFE bodies,
become definitions even when they are not exported. Calls, JSX tags and dispatch references to a
definition that its file does not export resolve within the same file only, except for one binding.
A definition that `export { <name> as default }` names counts as exported there. A default import
binds a definition that its file names in `export default <name>` or `export { <name> as default }`,
including through a default re-export barrel and through `ns.default`. Only the statement form
`export default <name>` keeps the definition `"local": true`. A named import, a named re-export and
a namespace member that use its own name bind it no more than before. The clause form
`export { <name> as default }` exports the definition, so its row omits `"local"`. An import by its
own name binds it as for any exported definition. A bare name shared by an exported definition and
a file-local definition resolves to the exported one; an exact `<file>#<name>` id can name the
local definition. Manifest purposes still describe exports only.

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

Import specifiers use the owning `tsconfig.json` chain's `paths`, `baseUrl` and declared
`moduleResolution`, then the package and workspace rules that mode selects. A nested config that
declares no mode can inherit one from an ancestor. The resolver reads `package.json` format and
entry points, conditional `exports` and `imports`, and npm, yarn or pnpm workspace members by name.
It maps a declared build output to its source only through `outDir` with `rootDir` or `composite`.
Node16 and nodenext ESM imports require an extension and forbid a directory import; bundler and
node10 allow extensionless relatives. A declaration of `classic` or no mode retains the earlier
resolution. A rejected configuration input is disclosed instead of supplying guessed package
facts. The [mode table and reason vocabulary](../reference/typescript-modules.md) give the exact
scope. Re-export barrels are followed up to eight hops, with the named barrel kept as `via`.

**TypeScript references cover imports, calls, JSX tags, dispatches and the bounded value-use forms above.** A literal dynamic
`import()` now records its module edge, as do import-equals and namespace re-exports. A non-literal
dynamic import is counted without an edge. `require('name')` is recorded only as the direct
initializer of a top-level, non-exported variable declaration; a nested or standalone `require`
call is not. A type annotation, an `extends`/`implements` clause, a value passed as an argument,
a member reached through a chain or a local (`store.total()`) still records no reference edge.
A named re-export of a name its target module only re-exports again binds no definition. Packages
outside the repository's workspace and aliases remain external. JavaScript query answers are read
but have not had a separate query-level parity measurement. A query does not re-resolve the graph
after a configuration edit. It reads `stale` until the next `map` resolves the graph again:
[TypeScript modules](../reference/typescript-modules.md).

## Angular templates

For devscout 0.11.0, Angular 18.2.x, pinned to 18.2.10, is the single template baseline.
Binding follows the compiler binder's lexical declaration identities, rather than runtime
evaluation order or TypeScript type checking.

A component is a class in a `.ts` file with a `@Component({...})` decorator. The decorator is
matched on the identifier `Component`, and its argument must be an object literal. Each field, get
or set accessor, method and constructor parameter property of an exported component class is a
name row. Its kind is `field`, `property` or `method`, and its owner is the class def id
`file#Class`. A static member gets no row.

The template is the `templateUrl` file or the inline `template` string. A `templateUrl` is read
relative to the component file's directory, with or without `./`, and `../` is allowed. Both
values must be one plain string literal. An external template is its own graph source, so an edit
to only the `.html` file is seen by the next `map`. An inline template counts its lines from the
line where its string starts. Unmodeled JavaScript escapes, including Unicode/hex escapes
and line continuations, refuse the complete inline literal with `unparsed-expression`; their raw
spelling cannot safely stand in for declarations or delimiters. Exact cooking/source-span
conformance is outside this scope baseline.

The scanner reads `*ngIf`, `*ngFor` and other structural directives, `[x]`, `[attr.x]`,
`[class.x]`, `[style.x]`, `(x)`, `[(x)]`, and `{{ }}` in text and in plain attribute values. The
root identifier of each expression is the read: `user.profile.name` reads `user`, and a pipe name
is not a read. A read of a member is a precise `uses-member` edge from the template line to the
component class.

A member read through `this` binds when the next step names it. The root is `this` with any `!`
and any parentheses around it, so `this`, `this!`, `(this)` and `((this!))` all bind. The step is
`.name`, `?.name`, `[key]` or `?.[key]`. A key binds when it is one string in single or double
quotes. The string has no backslash, is not empty, does not start with `#`, and is not a reserved
name. The reserved names are `true`, `false`, `null`, `undefined`, `this`, `$any` and `$event`.
The read has the line of the name or key token. A key names a member exactly, and a quoted member
name such as `'my-prop'` counts. A read that names no member gives the `unknown-member` row. Later
steps keep their rules, so `this['user'].name` reads `user` and `this['save'](item)` reads `save`
and `item`.

Each other use of `this` in an expression position refuses the whole expression. It gives one
`unparsed-expression` row and no reads. Examples are `this[key]`, `this()`, `$any(this)['title']`
and `handle(this)`. A computed key, a key built with `+`, an empty key, a key that starts with `#`
and a reserved key or step all refuse.

Angular 18.2.x is the template-expression baseline; quoted character-reference behavior is
pinned to Angular 18.2.14. The lexer decodes characters as it reads them, with one quote and
backslash state. Outside a quoted literal, five case-sensitive named references decode:
`&amp;`, `&lt;`, `&gt;`, `&quot;` and `&apos;`. Decimal (`&#38;`) and hexadecimal
(`&#x26;`, `&#X26;`) references must end in `;` and name a nonzero Unicode scalar.
Thus `firstTerm &amp;&amp; ready` reads both operands.

Inside a quoted property, two-way, event or structural-directive expression, a name consisting
of ASCII letters followed by `;` decodes using the pinned Angular vocabulary, including
multi-scalar values such as `&NotEqualTilde;`. An unknown terminated name refuses the expression.
A name with digits or without a terminator stays text: `'a&b'`, `'&amp'`, `'&page='`,
`'Tom&Jerry'` and `'&frac12;'` are accepted unchanged. A numeric declaration still requires its
terminator, so `'&#38'` refuses in these attribute expressions.

Text and plain-attribute interpolation use a single replacement pass inside quoted literals.
Known names, including digit-containing names such as `&frac12;`, decode; unknown matched
spellings and unterminated references stay text. An unknown matched span is opaque, so its
nested ampersand is not retried. `'&#38'` stays text here. The `&ngsp;` pseudo-entity produces
U+E500 in an attribute expression and a space in interpolation. This does not extend general
HTML parsing, numeric coercion, unquoted grammar or TypeScript string cooking.

A decoded quote opens or closes the same string state as a raw quote; a backslash escapes the
next decoded character. Decoding runs once: `'&amp;lt;'` becomes the literal `&lt;`.
Only physical source newlines advance source lines. Decoded characters retain their reference's
physical line, including encoded newlines and multi-scalar output. Raw markup boundaries are
already fixed, so decoded quotes and angles cannot end attributes or open tags. A refused
reference or malformed expression gives one `unparsed-expression` row and no partial reads;
the following independent expression still scans.

The number grammar is Angular's: digits, a `.` fraction (also a leading `.5`), a `_` between two
digits and an exponent with an optional sign are read, while a bad separator, an exponent with no
digit, a number that an identifier follows and a number object key give one
`unparsed-expression` row and no reads.

A raw `&&` is copied as one pair before a declaration can start at its second ampersand. `a&&b`,
`a &&b` and `a&& b` therefore read both operands, in an action binding too. A complete reference
at that second ampersand still decodes, so `a&&amp;b` reads the same as `a&&b`. Outside quoted
literals, any other ampersand before a letter or `#` starts a declaration;
an unreadable declaration refuses the whole expression. Quoted literals use the context rules
above.

Declarations belong to views. Ordinary HTML elements share their containing view; loop,
conditional branch, empty, switch-case, defer main/placeholder/loading/error, plain `ng-template`
and `ng-content` fallback bodies have child views. The first declaration of a name in a view
wins, and lookup uses the nearest view before its parents. Closing an HTML element cannot end a
block view.

`@for` declares its item, `$index`, `$first`, `$last`, `$even`, `$odd`, `$count` and comma-separated
`let` aliases. Its iterable uses the containing view; tracking and body expressions use the loop
view. A `track` expression is required. `@empty` is a sibling view, so it sees outer declarations
but none of that loop's declarations. A primary `@if` alias belongs only to its branch and its
descendants. The condition, sibling `@else if`/`@else` and following text do not acquire it.
Angular 18.2.10 rejects an alias on `@else if`.

`@let` and references (`#ref` or `ref-`) are collected before expressions are resolved. Reads
before a declaration, and a let's own initializer, therefore bind to that declaration. This does
not certify runtime use-before-initialization. References on a plain `ng-template` belong to the
containing view; references inside its body belong to its child view. Neither kind of declaration
leaks to sibling views. A dotted `this.name` bypasses a let declaration but retains the pinned
binder behavior for references and older variable kinds. A keyed `this['name']` is always a
component read. `$event` is local only to its event binding.

Structural-directive microsyntax uses the containing view for each expression, before the new
`let` and `as` locals apply. Thus `*ngIf="title as title"` reads the component's `title`, and
`*ngFor="let item of item.children; trackBy: item.id"` reads the containing `item` at both
expression sites. Export names such as `index as i` and `let item = $implicit` declare locals;
they are not component reads. A visible enclosing local or reference still hides a component
read in these expressions.

The shorthand element's ordinary bindings and children use its embedded view:
`<li *ngFor="let item of items" [title]="item">` binds its title to the new local. Explicit
`ng-template` property and event bindings use the containing view, independent of attribute
order, while its `let-` locals apply only to the inner body. For example,
`<ng-template let-title [ngIf]="title">{{title}}</ng-template>` reads the component's `title`
on the input and the local inside. Event-only `$event` and keyed `this` retain the rules above.
Nested names restore the enclosing binding on exit; following text uses its containing view.
These rules use the same Angular 18.2.x baseline and [oracle corpus](../../bench/angular-scope/README.md)
as built-in blocks. General lexical/span conformance and unmodeled syntax retain their explicit
refusal boundary.

A site the index cannot bind is a `template_unsupported` row in graph.json, with one of six
reasons: `control-flow-block`, `unparsed-expression`, `template-url-unresolved`,
`template-url-non-literal`, `unknown-member` and `inline-template-substitution`
([JSON output](../reference/json-output.md#angular-template-reads)). Supported block headers and
bodies bind normally. Malformed or unmodeled declarations and uncertain scope boundaries give
`unparsed-expression` and discard reads from the uncertain region; if its boundary cannot be
proven, the whole template is refused. Missing tracking, invalid aliases, crossed HTML/block
boundaries, ICU text and unmodeled defer triggers are examples. The comparison retains each
refusal's input, region, concrete reason and production diagnostic. Syntax from newer Angular
versions, including exponentiation and template literals, is not accepted as 18.2.10 syntax.
Interpolation owns quoted delimiters and block words before markup scanning; a damaged string
such as `{{ 'a }} {{ later }}` gives one bounded refusal and retains the independently valid
`later` read, including in plain attributes and escaped inline templates with physical source lines.
A local produces neither a member edge nor an `unknown-member` row. An actual missing or inherited
component member keeps `unknown-member`, because base members are not followed.

TypeScript member reads are not indexed. A `refs` member answer whose owner is a TypeScript class
prints a note that its rows are Angular template reads only, and `--json` carries
`memberReads`.

## Rust paths

Rust (`.rs`) is indexed and graphed: every `.rs` file in the mapped scope, in every repository,
gives one definition per item (modules, types, traits, functions and methods, constants, statics,
type aliases, `macro_rules!`), which `find` lists and `read` quotes with its doc comments and
attributes, and `refs`, `impact` and `tests` answer on Rust through path resolution: the module tree
from `mod` declarations and `Cargo.toml` crate roots, `use` scope and `pub use` re-exports, calls
(including those inside macro arguments), type uses, `impl Trait for T`, and `#[test]` functions —
with no method-call typing.

**Rust edges come from path resolution only.** `refs`, `impact` and `tests` answer on Rust through
the module tree and `use` scope, but a method call is never typed by its receiver, so `x.f()` gives
no edge; trait dispatch, generics, macro expansion, `cfg` evaluation (every branch is recorded and
resolved) and build-script `include!` are not followed; a `#[path]` carried by `cfg_attr`, or on a
`mod x;` inside an inline module that itself carries `#[path]`, reaches nothing; a path two imports
both provide stays ambiguous rather than guessed. Ids use the file path
(`src/shelf.rs#Widget::new`), not the crate path. A file with an inline `#[cfg(test)]` module is a
test file for `tests` and `impact`, and a helper file with no `#[test]` function is not. Every `.rs`
file in the mapped scope is indexed in every repository, `src/bin/` excepted with every other `bin`
directory; in a mixed repository a Rust item shares the symbol lookup with C# and TypeScript
definitions, so a bare name they share can become ambiguous or resolve to the Rust item — narrow the
scope with `map <dir>` or the `init` scope. See [the Rust construct
catalogue](../reference/rust-constructs.md#known-gaps).
