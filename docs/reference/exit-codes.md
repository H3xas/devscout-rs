# Exit codes

> **Generated.** Every byte of this page is written by `tests/docs_sync.rs` from
> the definitions the binary itself uses, and the page is never edited by hand: a change that
> belongs here belongs in the source. Regenerate it with `BLESS=1 cargo test --test docs_sync`,
> and resolve a merge conflict in it by regenerating rather than by merging edits.

| Code | Constant | Meaning | Produced by |
| --- | --- | --- | --- |
| 0 | `EXIT_OK` | The command completed and answered. | `help`, `--help`, `-h` and every verb's own `--help` or `-h` answer; `noop`; `hook <read\|bash>`; a `batch` run that answered its last line; and any `init`, with or without `--no-map`, `map`, `stats`, `clear`, `import-edges`, `compiler-facts` or `export` run that finished its work. Also an answer without a row: `refs` and `read` about a C# type, an enum member or a Rust item, `read` about a TypeScript declaration, and every resolved `tests` answer. |
| 1 | `EXIT_FAILURE` | The command ran and could not answer: a refusal, an ambiguous seed, an environment it cannot read. | an ambiguous seed; a refusal (`export`); an unreadable environment; `--json` together with `--compact`; a `-C <dir>` that cannot be applied; a Git ignore query that cannot be run or read, which stops `map` before it writes; an `init` whose first map failed, after it registered the root and installed the hooks, or one that finds no place for the registry, before it writes; a query, `find` included, without an index that this version can read; an `at` switch refusal or file refusal; a `batch` switch refusal, or a `batch` stdin that cannot be read; the usage paths of the plumbing verbs — `parse`, `spans` and `extract-dump` with no file, `hook` with no filter, an `audit` argument error, and the unknown-command line; and an unknown-flag refusal on a plumbing verb. |
| 2 | `EXIT_USAGE` | The invocation was malformed, and the verb printed its usage line instead of doing any work. | a query verb's missing argument or unknown flag; an out-of-range `--pick N`, or a `--pick` value that is neither a positive integer nor `all`; `init` refusing a directory that itself contains git repositories; a malformed `clear` form -- bare `clear`, a positional argument, two forms or an unknown flag; an ambiguous `clear --session` prefix; a malformed `export` invocation; a `batch` with an argument; and an unknown-flag refusal on any verb other than a plumbing verb. |
| 3 | `EXIT_NO_RESULT` | The search ran and the answer is empty: the index was read, and it holds either no row for the name or no such name. Neither success nor failure. | `find`, `refs`, `read`, `impact` and `tests`, when nothing matches the seed; `impact`, when the seed reaches no other file, also for a C# type or a Rust item; `refs` and `read` about a C# member that is not an enum member, and `refs` about a TypeScript declaration, when the answer holds no row; and `at`, when no declaration holds the line. |

`hook` exits 0 when it runs a filter, and exits 1 on a usage error or an unknown-flag refusal. The plumbing verbs' usage paths and refusals exit 1 where a query verb's would exit 2.

A status devscout does not choose — a panic, a signal, a failure before `main` — is reported by the runtime rather than by a verb, and is not one of these four.

## Where the values live

Each status is a named constant in the library's `exit` module, and a verb names the constant rather than passing a bare number: `cargo test --test docs_sync` fails when a numeric status appears in the source, or when a constant's value changes without this page being regenerated with `BLESS=1 cargo test --test docs_sync`.
