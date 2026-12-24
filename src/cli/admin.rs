// `map`, `stats` and `clear`: the index build/summary/prune commands, none of
// which read the graph -- only `require_repo` and the content/read-cache
// store.

use std::path::Path;

use crate::exit::{EXIT_FAILURE, EXIT_OK, EXIT_USAGE};
use crate::layout;
use crate::mapcmd;
use crate::printable::inline;
use crate::store;
use crate::usage::{CLEAR_ALL_USAGE, CLEAR_OLDER_THAN_USAGE, CLEAR_SESSION_USAGE};

use super::args::parse_int_js;
use super::root::require_repo;

// `map`. Strips the no-op alias flag `--refresh` and the compiler-fact
// enrichment rollback flag `--no-semantic` before anything else runs; the
// remaining tokens are the scope dirs, passed straight through to
// `mapcmd::map_repo`. This function's only job is the CLI glue: `require_repo`,
// flag stripping, and printing `MapReport::text()` plus, when the run
// recorded one, the lane line (`LaneStats::line`). `MapOptions::from_env()`
// decides the fragment-reuse mode (mapcmd.rs's own module header): content-hash
// reuse is keyed on content, always.
// `--no-semantic` is a flag, not an environment switch (mapcmd/options.rs's
// own doc comment), so it is read here and folded onto the env-derived
// options rather than added to `from_env` itself.
pub(crate) fn cmd_map(cwd: &Path, args: &[String]) -> (i32, String) {
    let root = match require_repo(cwd) {
        Ok(r) => r,
        Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
    };
    let no_semantic = args.iter().any(|a| a.as_str() == "--no-semantic");
    let dirs: Vec<String> = args
        .iter()
        .filter(|a| a.as_str() != "--refresh" && a.as_str() != "--no-semantic")
        .cloned()
        .collect();
    let opts = mapcmd::MapOptions {
        no_semantic,
        ..mapcmd::MapOptions::from_env()
    };
    let mapped = mapcmd::map_repo(&root, &dirs, opts);
    let unused = crate::git_command::unused_settings();
    if mapped.is_ok() && !unused.is_empty() {
        eprintln!(
            "devscout map: Git ran without these settings of the repository: {}",
            unused.join(", ")
        );
    }
    match mapped {
        Ok(report) => match &report.lane {
            Some(lane) => (EXIT_OK, format!("{}\n{}", report.text(), lane.line())),
            None => (EXIT_OK, report.text()),
        },
        Err(e) => (EXIT_FAILURE, format!("error: {e}")),
    }
}

pub(crate) fn cmd_stats(cwd: &Path) -> (i32, String) {
    let root = match require_repo(cwd) {
        Ok(r) => r,
        Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
    };
    let db = match store::open_store(&root) {
        Ok(c) => c,
        Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
    };
    let s = match store::stats_for(&db) {
        Ok(s) => s,
        Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
    };

    let mut lines = vec![
        format!("devscout stats ({}):", crate::printable::path(&root)),
        format!("  files tracked: {}", s.distinct_files),
        format!("  reads deduped (stubs): {}", s.total_stubs),
        format!("  lines saved: {}", s.lines_saved),
        format!("  bytes saved: {}", s.bytes_saved),
        format!(
            "  est tokens saved: {}",
            js_math_round(s.bytes_saved as f64 / 4.0)
        ),
    ];

    let b = match store::bash_stats_for(&db) {
        Ok(b) => b,
        Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
    };
    if b.commands_tracked > 0 {
        lines.push(format!("  bash commands tracked: {}", b.commands_tracked));
        lines.push(format!("  bash dedups (stubs): {}", b.total_stubs));
        lines.push(format!(
            "  bash est tokens saved: {}",
            js_math_round(b.bytes_saved as f64 / 4.0)
        ));
    }

    let content = match store::open_content_store() {
        Err(error) if error.is_admission_refusal() => {
            return (EXIT_FAILURE, format!("error: {error}"));
        }
        result => result.ok(),
    };
    if let Some(cs_conn) = content {
        if let Ok(cs) = store::content_stats_for(&cs_conn) {
            if cs.total_stubs > 0 {
                lines.push(format!(
                    "  cross-repo dedups (all roots, this machine): {}",
                    cs.total_stubs
                ));
                lines.push(format!(
                    "  cross-repo est tokens saved: {}",
                    js_math_round(cs.bytes_saved as f64 / 4.0)
                ));
            }
        }
    }

    let per_session = match store::session_stats(&db) {
        Ok(v) => v,
        Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
    };
    if !per_session.is_empty() {
        lines.push(String::new());
        lines.push("  per session:".to_string());
        for r in &per_session {
            // Session ids are ASCII (uuid/hash) in every real writer, so a
            // char-based slice of the first 8 is unambiguous.
            let sid: String = inline(&r.session_id).chars().take(8).collect();
            lines.push(format!(
                "    {sid:<8}  files {:>4}  stubs {:>4}  lines saved {:>6}  est tokens {}",
                r.files,
                r.stubs,
                r.lines_saved,
                js_math_round(r.bytes_saved as f64 / 4.0),
            ));
        }
    }

    let top = match store::top_stubbed(&db, 5) {
        Ok(v) => v,
        Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
    };
    if !top.is_empty() {
        lines.push(String::new());
        lines.push("  top stubbed files:".to_string());
        for r in &top {
            let sid: String = inline(&r.session_id).chars().take(8).collect();
            lines.push(format!(
                "    {}x  {} ({} lines, session {sid})",
                r.stub_count,
                crate::repo_path::human_path(&r.rel_path),
                r.lines
            ));
        }
    }

    (EXIT_OK, lines.join("\n"))
}

// `clear`. Exactly one form runs: `--all` removes the whole `cache.db` file,
// `--older-than <days>` prunes rows untouched for that many days, and
// `--session <prefix>` prunes one session by id prefix (refusing an ambiguous
// one). The form is read before the root lookup, so a malformed invocation
// touches no file. A positional argument, zero forms and two different forms
// are all usage errors. The same form flag given twice counts as one form and
// its first value wins. The whole-store form never calls `open_store` -- it
// only builds the path and checks existence, so a repo that never wrote a
// cache.db is never given one just to clear it -- and the WAL/SHM sidecar
// files SQLite leaves beside it are deliberately NOT removed here (a plain
// `remove_file` on the db path).
enum ClearForm<'a> {
    All,
    OlderThan(i64),
    Session(&'a str),
}

fn clear_usage() -> String {
    format!("{CLEAR_ALL_USAGE}\n{CLEAR_OLDER_THAN_USAGE}\n{CLEAR_SESSION_USAGE}")
}

fn parse_clear_form(args: &[String]) -> Result<ClearForm<'_>, String> {
    let mut all = false;
    let mut older: Option<&str> = None;
    let mut session: Option<&str> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--all" => {
                all = true;
                index += 1;
            }
            "--older-than" => {
                let raw = args.get(index + 1).map(String::as_str).unwrap_or("");
                older.get_or_insert(raw);
                index += 2;
            }
            "--session" => {
                let raw = args.get(index + 1).map(String::as_str).unwrap_or("");
                session.get_or_insert(raw);
                index += 2;
            }
            _ => return Err(clear_usage()),
        }
    }
    let forms = usize::from(all) + usize::from(older.is_some()) + usize::from(session.is_some());
    if forms != 1 {
        return Err(clear_usage());
    }
    if all {
        return Ok(ClearForm::All);
    }
    if let Some(raw) = older {
        return match parse_int_js(raw) {
            Some(days) if days >= 0 => Ok(ClearForm::OlderThan(days)),
            _ => Err(CLEAR_OLDER_THAN_USAGE.to_string()),
        };
    }
    let prefix = session.unwrap_or("");
    if prefix.is_empty() {
        return Err(CLEAR_SESSION_USAGE.to_string());
    }
    Ok(ClearForm::Session(prefix))
}

pub(crate) fn cmd_clear(cwd: &Path, args: &[String]) -> (i32, String) {
    let form = match parse_clear_form(args) {
        Ok(form) => form,
        Err(out) => return (EXIT_USAGE, out),
    };
    let root = match require_repo(cwd) {
        Ok(r) => r,
        Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
    };

    if let ClearForm::OlderThan(days) = form {
        let db = match store::open_store(&root) {
            Ok(c) => c,
            Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
        };
        let deleted = match store::prune(&db, Some(days as f64), None) {
            Ok(n) => n,
            Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
        };
        let suffix = if deleted == 1 { "" } else { "s" };
        return (
            EXIT_OK,
            format!("deleted {deleted} row{suffix} older than {days}d"),
        );
    }

    if let ClearForm::Session(prefix) = form {
        let db = match store::open_store(&root) {
            Ok(c) => c,
            Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
        };
        let matches = match store::session_ids_by_prefix(&db, prefix) {
            Ok(v) => v,
            Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
        };
        let prefix = inline(prefix);
        if matches.is_empty() {
            return (EXIT_OK, format!("no sessions match \"{prefix}\""));
        }
        if matches.len() > 1 {
            return (
                EXIT_USAGE,
                format!(
                    "ambiguous session prefix \"{prefix}\": {}",
                    inline(&matches.join(", "))
                ),
            );
        }
        let deleted = match store::prune(&db, None, Some(matches[0].as_str())) {
            Ok(n) => n,
            Err(e) => return (EXIT_FAILURE, format!("error: {e}")),
        };
        let suffix = if deleted == 1 { "" } else { "s" };
        let session = inline(&matches[0]);
        return (
            EXIT_OK,
            format!("deleted {deleted} row{suffix} for session {session}"),
        );
    }

    let db_path = crate::repo::scout_dir(&root).join(layout::CACHE_DB_FILE);
    if db_path.exists() {
        if let Err(e) = std::fs::remove_file(&db_path) {
            return (EXIT_FAILURE, format!("error: {e}"));
        }
    }
    (EXIT_OK, "cache cleared".to_string())
}

// `Math.round`-style rounding: `floor(x + 0.5)`, NOT Rust's `f64::round` (which
// rounds ties away from zero -- the two agree for every non-negative input,
// which is all `cmd_stats` ever feeds this, but this spells out the exact rule
// rather than relying on that coincidence).
pub(crate) fn js_math_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    // A bare `.scout` marker directory is all `require_repo` needs to resolve a
    // root, and it keeps the run a plain root: a `.git` entry would mean a Git
    // root, where `cmd_map` runs the ignore query against a repository that
    // does not exist here.
    fn fake_repo(label: &str) -> crate::test_process::TestPath {
        let dir = crate::test_process::fresh_dir(&format!("scout-admin-test-{label}"));
        std::fs::create_dir_all(dir.join(".scout")).expect("create fake repo root");
        dir
    }

    // `--no-semantic` (like `--refresh`) must never survive into `dirs` and be
    // mistaken for a scope directory -- both flags are stripped before
    // `map_repo` sees the argument list.
    #[test]
    fn no_semantic_flag_is_stripped_and_never_becomes_a_scope_dir() {
        crate::test_process::run_test(None, || {
            let root = fake_repo("no-semantic");
            let (code, out) = cmd_map(
                &root,
                &["--no-semantic".to_string(), "--refresh".to_string()],
            );
            assert_eq!(code, 0, "unexpected failure: {out}");
            assert!(
                out.contains("mapped 0 files under ."),
                "with no positional scope dirs left, the run covers the whole repo: {out}"
            );
        })
    }

    #[test]
    fn no_semantic_flag_coexists_with_a_real_scope_dir() {
        crate::test_process::run_test(None, || {
            let root = fake_repo("no-semantic-scope");
            let (code, out) = cmd_map(&root, &["--no-semantic".to_string(), "src".to_string()]);
            assert_eq!(code, 0, "unexpected failure: {out}");
            assert!(
                out.contains("under src"),
                "the real scope dir must survive flag stripping: {out}"
            );
        })
    }
}
