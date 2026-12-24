### Changed

- Text output, error messages and the read hook show a control character or a direction mark in a
  name, a path or a source line as an escape, so each row stays on one line. `--json` keeps the
  exact value.
- A text answer from an index that files have moved away from says so in one line on stdout.
- `find` exits 1 instead of 3 when there is no index or an index of an older version, as `refs` and
  `read` do. Exit 3 still means that the search ran and found nothing. A script that treats 3 as
  "no match" must handle 1 by running `devscout map`.
- `init` exits 1 instead of 0 when its map fails. The repository is registered and the hooks step is
  done by then, and the output says so. A script that only registers repositories can use
  `devscout init --no-map`, which still exits 0.
- `init` exits 1 instead of 0 when there is neither a home folder nor `SCOUT_REGISTRY`, and writes
  nothing. Before, it put the registry into the repository. Set one of the two in the script.
- Rust library: `DefSite`, `ReadSpan`, `InboundRow`, `OutboundRow` and `ImportRow` have a new public
  field, `stale`. Code that builds one of them must set it. `GraphIndex` has a private field, so
  only `load_graph_index` and `load_graph_index_with` can build one.
- An empty `refs`, `read`, `tests` or `impact` answer about a C#, Rust, TypeScript or JavaScript
  symbol lists the uses that the index does not record, such as a C# call on a cast.
  `--json` carries them in `indexCoverage.unindexedCallShapes`. No exit code changes for this.

### Fixed

- `refs` and `read` keep a recorded caller after its file changed. The row shows its recorded line
  and `(file changed since map)`, `--json` adds `"stale": true`, and `find` rows, `def:`
  lines and the candidates of an ambiguous name get the same mark.
- `Nested.Member`, `Outer.Nested.Member` and `Outer.Nested` find a nested C# type and its members,
  and `impact` accepts a namespace tail such as `App.User`.
- A query in a submodule or nested repository that the outer index answers names both folders and
  `devscout init`, instead of advice that could not help.
- `map` and `init` show Git's own text when Git refuses the folder, and name the path when they
  cannot write ([Troubleshooting](docs/guides/troubleshooting.md#map-or-init-fails)).
- The agent guide and the exit-code page give the codes that the binary returns. An unknown name is
  3. An empty `impact` is 3, also for a C# type or a Rust item, and an empty `tests` is 0.
- An empty `refs` or `read` is 0 for a C# type, a C# enum member or a Rust item, and 3 for any other
  C# member. For a TypeScript declaration, an empty `refs` is 3 and an empty `read` is 0.
