# Enclosing-declaration fixtures

These files are parsed directly by `devscout at`. None of them is compiled or
mapped. The expected rows for each case are written in
`tests/enclosing_declaration.rs`, beside the test that asserts them.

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
