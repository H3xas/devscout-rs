### Changed

- Git runs without the repository's own monitor, hooks and content filters, and never fetches a
  missing object. `map` names on stderr each such setting that it left out. The user's own Git
  configuration still applies.
- `map` counts the Razor, Web Forms and Visual Basic files that it does not read. An answer without
  a row about a C# symbol, or for an unknown name, repeats the counts, and `--json` answers carry
  them in `indexCoverage`.
- An answer from an index with a narrower scope names the mapped folders, in text and in
  `indexCoverage.scope`. `map` says how many source files a narrower scope took out of the index.
- An edit of an indexed file in a folder that the walk skips, such as `bin`, makes an answer stale
  if that folder was named as a scope. Folders with such a name below it are still skipped.
- `map` skips a C# file that is nested more than 4,000 levels deep, names it, and indexes the other
  files.
