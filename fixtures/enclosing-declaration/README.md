# Enclosing-declaration fixtures

These files are parsed directly by `devscout at`. None of them is compiled or
mapped. The expected rows for each case are written in
`tests/enclosing_declaration.rs`, beside the test that asserts them.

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
