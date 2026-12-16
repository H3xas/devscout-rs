### Changed

- Map and find use the fixed purpose `Application settings` for `appsettings.json`
  and `appsettings.<name>.json` files regardless of filename casing. Run
  `devscout map` to refresh purposes in the worktree-local manifest or the active
  manifest outside Git. In Git checkouts, map lists any retired
  `<root>/.scout/manifest.json` and `<git-common-dir>/scout/manifest.json` files
  it finds in one notice. Delete the listed files to remove settings excerpts
  that an older release may have left there.
