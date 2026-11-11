# Historical SQLite files

These invented, closed databases prove that the current store APIs can read and
update files written by the older bundled engine. Ordinary tests consume copies
of the committed files offline; they never fetch or run the historical writer.

The standalone `writer/` package is generation tooling, excluded from the root
dependency graph and published crate. Its lockfile pins the public historical
library at [v0.10.0, commit ce65cb1c87d4d33157d69cf6132f34b23f5cbc02](https://github.com/H3xas/devscout-rs/tree/ce65cb1c87d4d33157d69cf6132f34b23f5cbc02),
rusqlite 0.40.2 and libsqlite3-sys 0.38.2. Both the linked runtime API and a SQL
query must report SQLite 3.53.2 before any rows are seeded.

The second label represents the pre-upgrade 0.11.0 snapshot at
`442ed133700c81d7e1a9640ebb728c7639919bd1`. The complete diff of `src/store.rs`
between that snapshot and v0.10.0 changes only a test temporary-directory helper;
the production schemas, open paths and write APIs are identical. Both historical
manifest/lock graphs use the old engine above. The store-source diff from that
snapshot to `3b5050260ce72a50b63cac818317d7816fe76d94` is empty. One pinned writer
therefore represents both snapshots with distinct seeds; these labels do not
claim that two different historical binaries generated the files.

## Reproduction

From the repository root, with Cargo and a native C compiler available:

```sh
cargo fetch --locked --manifest-path fixtures/sqlite-upgrade/writer/Cargo.toml
cargo build --locked --manifest-path fixtures/sqlite-upgrade/writer/Cargo.toml
cargo tree --locked --manifest-path fixtures/sqlite-upgrade/writer/Cargo.toml -e features -i libsqlite3-sys
cargo run --locked --manifest-path fixtures/sqlite-upgrade/writer/Cargo.toml -- --verify-reproducible
```

The feature output is recorded in `writer-features.txt`, with only the absolute
writer directory replaced by `<writer>`. It shows the historical library and
generator sharing the bundled engine. Generation preparation may fetch packages;
after fetching, the commands can also use `--offline`.

`--verify-reproducible` creates two fresh scratch roots, generates all four files
independently, and compares both digest sets with each other, `SHA256SUMS` and the
committed files. A missing file, wrong engine, digest mismatch or malformed
manifest fails. It never overwrites the committed fixtures. The successful check
removes its scratch roots; failed generation leaves its evidence in the temporary
directory. Initial generation used Rust/Cargo 1.97.1 on macOS arm64.

To inspect a separate generation, pass one **new** output directory instead of
`--verify-reproducible`. The generator refuses an existing directory, including
an existing empty directory. It prints the four SHA256 lines on success.

## File and seed contract

Each label contains exactly `cache.db` and `content.db`. The old library's real
`open_store`, `open_content_store`, `record_fresh`, `record_bash_fresh` and
`record_content` create the tables and rows. SQL through those same old-engine
connections normalizes clock fields and counters. The writer fixes 4096-byte
pages and UTF-8 encoding before opening the historical APIs, uses a fixed insert
order, checks integrity, checkpoints/truncates WAL, switches to DELETE journal
mode and closes. No WAL/SHM sidecars are needed to consume the fixtures.

The application schemas and composite primary keys are the historical defaults.
Each of `reads`, `bash_reads` and `content` holds four rows:

| Seed index | Session | Agent |
| --- | --- | --- |
| 0 | session-one | agent-a |
| 1 | session-one | agent-b |
| 2 | session-two | agent-a |
| 3 | session-one | empty string |

The offset is 0 for `v0.10.0` and 1000 for `early-0.11.0`. Every seed uses
`src/shared café.rs`, bash key `printf 'hello world'`, and content root
`invented-repo`. The digest is 64 `a` characters for v0.10.0 or 64 `b` characters
for early 0.11.0. For seed index *i*, size is `40 + offset + i`, lines `7 + i`,
mtime `123456 + offset + i`, first-seen timestamp `1700000000000 + offset + i`,
last-read timestamp first-seen plus 100, and stub count *i*. Read count is `i + 1`;
bytes delivered is `size * (i + 1)` for even indices and zero for odd indices.
The repeated paths/digests deliberately require the complete composite keys.

`tests/sqlite_upgrade.rs` checks these complete rows, public lookups, schema
inventory, agent/session separation, integrity, ordinary open/reopen and current
WAL/timeout settings. Its round trip adds rows and updates existing rows through
current APIs, checks counters and bounded clock values, preserves untouched rows,
then closes and reopens twice. Content insertion retains the original naming
rights on conflict; a content stub update changes its counter and last-read time.
Each child has a fresh HOME, registry and content database path. Original fixture
digests are checked before and after the tests. No real user records are used.

`SHA256SUMS` is the four-file digest authority. Legacy pre-agent/pre-spend shapes
remain covered by existing unit tests rather than additional historical files.
Corrupt files, uncheckpointed WAL recovery, simultaneous old/new writers and
downgrade after new writes are outside this fixture proof.
