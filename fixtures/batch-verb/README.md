# Batch verb fixtures

`tests/batch_verb.rs` copies `fixtures/conformance/csharp/` into a throwaway
Git repository and then copies `csharp/` from this directory over it. The
TypeScript root is `fixtures/conformance/typescript/` as it ships.

## `csharp/`

- `Admin/CatalogController.cs`: a second class named `CatalogController`, in
  another namespace. With it, `refs CatalogController` names two types, so the
  batch answers an ambiguous type next to the ambiguous member `CountItems`.
  Its `Pending` method has no caller, so `refs Pending` resolves to one member
  and reaches nothing.
