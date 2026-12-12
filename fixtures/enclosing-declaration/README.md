# Enclosing-declaration fixtures

These files are parsed directly by `devscout at` and need no compilation or index.
The expected rows for each case are written in
`tests/enclosing_declaration.rs`, its `enclosing_declaration/kind_audit.json` literal corpus,
and its `enclosing_declaration/decorator_spans.rs` module.

## Parenthesized arrows

`parenthesized.ts`, `.mts`, `.cts`, `.tsx`, `.js`, `.jsx`, `.mjs` and `.cjs`
share the same source to check all three grammars and each supported extension.
They hold single and nested parentheses around variable, class-field and object-property
arrows, with expression bodies, block bodies, async arrows and comments around the value.
A nested `outer.inner.leaf` chain checks qualification and row order. Multiline bindings
check the binding, body and closing-parenthesis spans in text and JSON. Plain arrows,
parenthesized calls with anonymous callbacks, a number and a function expression are controls.

## JavaScript class-field bindings

`class-field-bindings.js`, `.jsx`, `.mjs` and `.cjs` share plain and parenthesized
arrows, direct function values and direct object-literal fields. Identifier and quoted
field names keep their class qualifier. Object fields qualify their nested arrows and
functions without adding a row or depth. Multiline queries pin binding spans, nested
row order, kinds and names in text and JSON.

## `csharp/`

- `BlockNamespace.cs`: a block namespace. Its class holds a nested class, a
  constructor, a destructor, a property with accessors and an indexer. It also
  holds an operator, a conversion operator, an event with accessors and an
  attributed method. A local function and a lambda sit in a method body.
- `FileScoped.cs`: a file-scoped namespace. Its declaration follows it in the
  tree and does not nest inside it.

## `typescript/`

- `widget.ts`: a class with a decorated method, a constructor, a getter and a
  field bound to an arrow.
- `handlers.ts`: an object literal bound to a `const`. It holds a shorthand
  method and a key bound to an arrow, beside a function with a nested arrow.
- `anonymous.ts`: a named arrow that holds an anonymous callback.
- `shapes.ts`: a namespace, an interface with a method signature, an enum, a
  type alias and a default-exported function with no name.
- `declarations.ts`: an abstract class and an abstract method signature. It
  also holds a generator and an overloaded function, a `declare function` and a
  `module` with an identifier name. Last, it holds an ambient module with a
  string name and a class expression bound to a `const`.
- `panel.tsx`: a function component with a nested handler arrow.
- `siblings.ts`: two named arrows on one line, and a three-level nesting.

## `javascript/`

- `module.js`, `module.jsx`, `module.mjs` and `module.cjs`: one file per
  extension. Each holds a class method, a function, a nested arrow bound to a
  `const` and an object-literal method.

## `rust/`

- `lib.rs`: an inline `mod`, an `impl Type` block and an `impl Trait for Type`
  block. It also holds a trait with a default method and a signature without a
  body, and a nested function with a closure. It holds a `macro_rules!` macro,
  an enum and a struct whose span starts at its first attribute. Last, it holds
  a generic `impl` for a reference, an `impl` for a tuple type and a `mod` with
  no body.

## `errors/`

- `broken.cs` and `broken.ts`: files whose parse trees hold an error node. The
  answer comes from the recovered tree and says so.
- `method-names.json`: source strings and the binary's text/JSON baseline for malformed,
  unrepresentable and excluded computed method keys, through TypeScript, TSX and JavaScript.
  The regression compares the complete output, exit and recovered-tree diagnostic.

The generated method-name matrix in `tests/enclosing_declaration/method_names.rs` labels
object, instance and static ordinary, async, generator, async-generator, getter and setter
forms, TypeScript signatures and modifier controls. It covers both quote styles, decoded
escapes, direct literal computed keys, excluded expressions, all eight extensions and LF/CRLF.
Additional cases pin empty segments, nested qualification, binding controls and current-byte
binary output with isolated stores.

## Decorator matrix

`decorator-classes`, `decorator-members` and `decorator-boundaries` appear as `.ts`, `.tsx`
and `.js` sources in the matching language folders. TSX sources include JSX. The four targets
(classes, methods, fields and explicit getters/setters) each cover single decorators with line
and block comments, stacked decorators with line comments, and stacked decorators with mixed
multiline block/line comments and blank lines. The comments are input syntax.

Classes cover decorators before and after named/default export keywords, named declarations
and anonymous default classes. Members include scalar, uninitialized, direct arrow, direct
function and object-valued fields, with a nested method to pin qualification/depth. Getters
and setters of the same name have separate expected rows.

Boundary sources pin prefix/doc comments, undecorated rows and scalar-field absence, and
following targets across fields, methods, semicolons and static blocks, including same-line
siblings. Tests query both CLI formats across target spans and preceding/following lines,
copy the matrix under the eight supported suffixes with LF/CRLF, and verify current-byte
edits without changing an existing mapped store.

## Decorated parenthesized arrows

`decorated-parenthesized.ts` combines attached decorator/comment spans with a wrapped async
class-field arrow and a nested named arrow. The integration test copies it under all eight
TypeScript and JavaScript suffixes, with single/nested parentheses and LF/CRLF, and checks
literal text/JSON chains on the decorator, binding, body and closing-parenthesis lines.

## Kind audit

`kind-audit/` covers the complete enclosing-declaration vocabulary in C#, TypeScript,
TSX, JavaScript and Rust. Each source has literal text and JSON expectations, including
names, spans, depths, row order, schema/key order, exit status and error markers.
TypeScript and TSX have separate cases; the JavaScript and TypeScript extension routes
include constructors. JavaScript fields cover plain and wrapped arrows, direct function
values, identifier/string bindings and object qualifiers.

Constructors include declaration/body queries, nested classes, quoted names and
TypeScript overload/ambient signatures. Unicode escapes in constructor identifiers and
quoted names keep their existing display spelling while receiving the constructor kind. Paired sources distinguish real constructors
from static, computed, accessor, object and interface/type-literal methods. Modifier
words inside comments and strings do not turn a constructor into a method.
C# accessor queries retain their property, indexer or event owner; abstract members,
record structs and conversion operators keep their applicable kinds. Rust includes
trait signatures, nested functions, inherent/trait impls and sibling/nesting order.
Static blocks retain their enclosing class row and any separately bound functions.

No-row controls cover anonymous callbacks, assignments, destructured/computed bindings,
class expressions, ambient string modules, ordinary fields, external Rust modules,
closures and macro invocations. Their existing enclosing declarations still appear.
TypeScript-only declarations and signatures have no JavaScript counterparts; C# and
Rust use their own kind vocabularies rather than importing TypeScript kind words.

## Line-broken static methods

The `kind-audit/line-broken-*` sources distinguish detached bare `static` modifiers from
independent fields. The original constructor-named method appears under all eight supported
JavaScript/TypeScript suffixes. Trivia and decorated sources cover LF/CRLF, blank lines,
comments, non-ASCII prefixes, decorators attached to either fragment, and inner functions.
Nested classes and same-line siblings pin qualification, depth and source order.

Boundary controls retain real constructors, same-line static and instance methods, terminated
and initialized fields, intervening members/static blocks, misleading comments/strings,
escaped/computed field names and TypeScript field annotations. A modifier before an already
static method remains a separate field. Damaged fields/methods, missing tokens and an
unclosed comment preserve the pinned grammar's existing recovered rows and error marker;
an unrelated syntax error leaves a valid local association available. Every manifest entry
pins exact text/JSON bytes, status and stderr. Current-byte tests insert a terminator or
initializer and remove it again without creating an index.
