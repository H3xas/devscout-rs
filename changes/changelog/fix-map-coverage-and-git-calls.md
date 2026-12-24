### Changed

- Git runs without the repository's own monitor, hooks and content filters, and never fetches a
  missing object. `map` names on stderr each such setting that it left out. The user's own Git
  configuration still applies.
