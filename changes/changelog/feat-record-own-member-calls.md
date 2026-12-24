### Added

- C# calls without a receiver (`Save()`) and bare reads of a field, property or constant give a
  precise edge when the [owner is proven](docs/explanation/resolution.md#names-without-a-receiver).
  `refs` and `read` show each use; `impact`, `tests` and `find` count only those from other files.
- A Rust call `self.f(…)` in an `impl` gives the edge that `Self::f(…)` gives. It is a guess when
  `f` belongs to a trait that is not known to be in scope at the call
  ([Rust constructs](docs/reference/rust-constructs.md)).

### Changed

- `devscout audit --semantic` no longer counts an edge as an external-receiver leak when the
  compiler confirms it as a use without a receiver, unless the line also uses that name on an
  external receiver ([Methodology](docs/benchmarks/methodology.md#resolver-precision)).
- `impact` no longer raises the score of a file for uses inside that same file. This changes the
  order only: the set of affected files stays the same, but when there are more files than the row
  limit, other files can be shown ([Ranking](docs/concepts.md#ranking)).
- `find` can order files with the same text match differently, because it ranks them by precise
  uses from other files and the index now has more of them.
- `refs` and `read` with a bare member name can list candidates and exit 1 where they answered for
  one type, because uses without a receiver now count for their own type too. No edge is lost.
- The reverse also occurs: `refs` and `read` can answer for one type and exit 0 where they listed
  candidates, if only that type has a recorded use
  ([Bare member names](docs/reference/cli.md#bare-member-names)).

### Upgrade

- A script that passes a bare member name to `refs` or `read` must handle both changes. Name the
  type, as in `refs Type.Member`, or add `--pick all` for a section for each candidate
  ([Bare member names](docs/reference/cli.md#bare-member-names)).
