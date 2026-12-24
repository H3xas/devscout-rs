### Changed

- Git runs without the repository's own monitor, hooks and content filters, and never fetches a
  missing object. `map` names on stderr each such setting that it left out. The user's own Git
  configuration still applies.
- `map` counts the Razor, Web Forms and Visual Basic files that it does not read. An answer without
  a row about a C# symbol, or for an unknown name, repeats the counts, and `--json` answers carry
  them in `indexCoverage`.
