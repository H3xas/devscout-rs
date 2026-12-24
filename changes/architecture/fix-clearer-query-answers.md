## Modules

| `src/cli/tests/printable.rs` | Escaped text output of every query verb, `at` and `batch`, driven from one list of verbs. | A new query verb is covered when it joins the verb list. |
| `src/printable.rs` | Repository text as text output shows it: `inline`, `path`, `source_line` and `block` write control characters and direction marks as escapes, and `needs_escape` says whether a text holds one. | A value of one row stays on one line. Ordinary text keeps its bytes, a backslash included. Text output, diagnostics and the read hook call it; `--json` holds the exact value. |

## Language extraction and resolution

| `tests/cli_printable_output.rs` | The binary's text output for names, paths and source lines with control characters or direction marks. | Each value stays on its own row, and `--json` keeps the exact value. |
