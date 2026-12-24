### Changed

- Text output, error messages and the read hook show a control character or a direction mark in a
  name, a path or a source line as an escape, so each row stays on one line. `--json` keeps the
  exact value.
- A text answer from an index that files have moved away from says so in one line on stdout.
- Rust library: `DefSite`, `ReadSpan`, `InboundRow`, `OutboundRow` and `ImportRow` have a new public
  field, `stale`. Code that builds one of them must set it. `GraphIndex` has a private field, so
  only `load_graph_index` and `load_graph_index_with` can build one.

### Fixed

- `refs` and `read` keep a recorded caller after its file changed. The row shows its recorded line
  and `(file changed since map)`, `--json` adds `"stale": true`, and `find` rows, `def:`
  lines and the candidates of an ambiguous name get the same mark.
- `Nested.Member`, `Outer.Nested.Member` and `Outer.Nested` find a nested C# type and its members,
  and `impact` accepts a namespace tail such as `App.User`.
