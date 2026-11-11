# csharp-compiler-facts fixture

A package-free multi-file fixture for the engine's `--emit compiler-facts` protocol mode.
`compiler-facts.json` is the committed snapshot: `--emit compiler-facts` run against
`Fixture.csproj` with `--tfm net9.0 -p Configuration=Debug -p Platform=AnyCPU --no-git` and no
`--capabilities` flag (the engine's own default, which now includes `occurrences`), reproduced by
CI's `semantic-audit` job and diffed byte-for-byte, the same way `fixtures/csharp-flowtrace/` pairs
a fixture solution with its own committed fact document.

`Widgets.cs` is unchanged from before per-reference occurrence facts existed, and keeps exercising
the declared-symbol/diagnostic facts the protocol document must be able to carry:

- `Widget.Render()` and `Widget.Render(bool)` are declared on the same source line. `Callers.cs`
  supplies the two same-line invocations, so one name has two declarations and two overloads at
  once.
- `Widget.Load()` calls a method that does not exist (`CS1061`) -- a failed binding, which demotes
  the whole unit's `coverage.state` to `incomplete` with the compiler's own reason.
- `Widget.Reference()` references an undeclared identifier (`CS0103`) -- an unresolved site,
  carried as a second diagnostic, and (as `occurrences.sites`) the control case proving the
  unresolved occurrence is recorded rather than dropped: the oracle's own `refs.jsonl` would have
  dropped this site; this producer does not.
- `Gadget` is a second, unrelated type in the same file, proving a qualified unit's other facts are
  retained rather than discarded wholesale alongside the failing ones.

`Callers.cs` and `Other.cs` are new, added to exercise per-reference occurrence facts specifically,
each shape kept in exactly one deliberate call:

- `widget.Render(); widget.Render(true);` (same line as each other) -- two same-line occurrences of
  one *name* bound to two different overloads (two different targets), both `confirmed`.
- `helper.Assist(); helper.Assist();` (same line as each other) -- two same-line occurrences of the
  same target, proving the walker keeps both records rather than deduplicating by
  `(file, line, target)`. The target (`Helper`, in `Other.cs`) is also declared in a document other
  than the caller's own, so both occurrences' `targetDocumentContentIdentities` name a document
  distinct from their own `file`.
- `helper.Secret()` -- a private member referenced from outside its declaring type: `inaccessible`,
  one candidate, `candidateReason: "Inaccessible"`.
- `widget.Render("mismatched")` -- a string argument neither `Render()` nor `Render(bool)` accepts:
  `ambiguous`, two candidates, `candidateReason: "OverloadResolutionFailure"`.
- `widget.Render(dynamicArgument)` -- a `dynamic`-typed argument against a target with exactly one
  arity-compatible overload: still resolved at compile time (`confirmed`), `candidateReason` still
  reports `"LateBound"` for the informational record even though a symbol was found.
- `helper.Choose(dynamicArgument)` -- a `dynamic`-typed argument against a target with two
  arity-compatible overloads (`Choose(int)`/`Choose(string)`, declared only for this case): no
  symbol can be chosen at compile time at all, `dynamic`, two candidates,
  `candidateReason: "LateBound"`.
- `Callers.Nested<T>.Go()` calls `Helper.Assist()` -- a call inside a generic, nested caller, so the
  occurrence's `caller.type` carries a nested, generic type id
  (`CompilerFacts.Widgets.Callers.Nested<T>`) in exactly the same encoding `symbols[].type` uses for
  the same type -- not devscout's own `Outer+Inner` graph def-id form.

Two runs over these pinned inputs are byte-identical (no timestamp, no path outside the fixture,
`--no-git` so no source-snapshot identity is stamped). `dependencyFingerprint` is the sha256 of
`tools/scout-semantic/packages.lock.json`. `context.envelope` is the real embedded build-context
envelope (one record per compilation, the same shape `--emit context` itself writes);
`context.contextFingerprint` is the derived summary folded from that envelope's own per-compilation
`identity`/`fingerprint` pairs -- the Rust admission path recomputes it the same way rather than
comparing two producer-written copies of one value, and reads nothing else from the envelope body.
`occurrences.identityEncoding` is `"fully-qualified-display-format"`: every `caller`/`target`/
`candidates[].type` in `occurrences.sites` uses the identical encoding `symbols[].type` uses
(Roslyn's `SymbolDisplayFormat.FullyQualifiedFormat`, `global::` stripped -- a nested type reads
`Outer.Inner`, a generic type keeps its type parameters, `Outer.Inner<T>`), so a nested or generic
type reads the same way everywhere in one artifact.

This snapshot's diff from the pre-occurrence-facts snapshot is exactly: the new
`Callers.cs`/`Other.cs`-derived `symbols`/`diagnostics` growth, the new top-level `occurrences` key,
the real embedded `context.envelope` (replacing a frozen placeholder), and the two header literals
`artifactSchemaVersion`/`producer.engineRevision` this delta deliberately moves -- each checked
field by field, not assumed clean by precedent.

Regenerate with, from the repository root, against the dedicated pinned SDK install
(`tools/scout-semantic/README.md` documents obtaining and validating one, and what the pin covers):

```sh
python3 tools/dotnet-snapshots.py --sdk-root "$SNAPSHOT_DOTNET_ROOT" --write
```

That command regenerates this snapshot and `fixtures/csharp-context/context.json` together -- both
are produced from one validated root in one transaction -- and `--check` in place of `--write`
compares them without touching a tracked file. `compiler-facts.json` records the resolved SDK and
MSBuild versions, the MVID of every reference assembly and the hash of every import, so it only
reproduces from an install of the pinned patch laid out the same way; the command refuses any other
root rather than writing bytes that would diff on another machine.

A run restricted to the pre-existing capabilities (no `occurrences` key, otherwise byte-identical)
is produced the same way, adding `--capabilities symbols,diagnostics`:

```sh
dotnet run --project tools/scout-semantic --no-build -c Release -- \
  fixtures/csharp-compiler-facts/Fixture.csproj --root fixtures/csharp-compiler-facts \
  --emit compiler-facts --compiler-facts /tmp/compiler-facts-restricted.json \
  --tfm net9.0 -p Configuration=Debug -p Platform=AnyCPU --capabilities symbols,diagnostics --no-git
```
