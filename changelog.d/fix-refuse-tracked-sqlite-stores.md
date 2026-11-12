### Security

- Refuse repository-tracked SQLite caches, content stores and their WAL/SHM sidecars before
  opening them. See [manual storage recovery](../docs/reference/storage.md#sqlite-store-admission-and-recovery).
