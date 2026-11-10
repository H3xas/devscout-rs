# IIFE require shadow fixtures

`s.js` holds the two-IIFE pair in require-first order. The first wrapper binds
`helper` to a literal `require` call. The second wrapper declares a concrete
`function helper` and calls it. The concrete declaration must survive as the
file's one local `helper` definition. Only the second wrapper's call references
it.

`concrete-first.js` holds the same pair in the opposite order. The concrete
declaration comes first and keeps its place, and the later require binding
still hides only its own wrapper's call.

`same-line.js` puts both wrappers on one source line. The two bodies are told
apart by their parsed ranges, never by their line.

`nested.js` puts a nested wrapper inside the require-bearing body. A call in
that nested wrapper is still inside the binding's scope and must not reach the
sibling concrete declaration.

`nested-concrete.js` puts a concrete `helper` declaration inside a nested
collected wrapper beneath a literal-require binding. That declaration owns the
file's retained definition at line 5, so its own call at line 6 references it;
the enclosing require-bound call at line 3 stays withheld. `nested.js` keeps
the control with no nearer declaration, whose nested call stays withheld.

`program.js` declares `helper` at program level and then binds the same name
to a `require` inside a wrapper. The program declaration keeps its definition.
The wrapper's `helper()` call does not reference it. It names the require
binding only.

`consumer.js` imports `helper` by name and through a namespace from `s.js`.
The declaration in `s.js` is file-private, so neither access binds it.
