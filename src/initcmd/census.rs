// The language census `init` prints: every file `walk::list_source_files`
// enumerates, counted by extension and grouped by the level the committed
// support matrix gives its language. Kept in its own sibling file (not inline
// in `initcmd.rs`) because that file sits at its `tools/size-ratchet.toml`
// ceiling.

use std::path::Path;

use crate::support_matrix::{Refusal, SupportMatrix};
use crate::walk;

// ---------------------------------------------------------------------------
// Language census. Rather than a second, independent recursive walker, this
// counts extensions over exactly the file set `walk::list_source_files` already
// enumerates (its `SKIP_DIRS`/`SOURCE_EXT` contract, in a Git root minus the
// paths Git reports as ignored). Bounded consequence, noted
// rather than solved: a real-but-unsupported language outside `walk::SOURCE_EXT`
// entirely (Python, Go, ...) is invisible to this census, same as it is
// invisible to `devscout map` itself.
// ---------------------------------------------------------------------------

// The census's own walk: it needs the same ignore set `map` uses, and the
// query's failure is reported in the census line rather than failing `init`.
fn walked_files(root: &Path) -> std::io::Result<Vec<String>> {
    let scope = [".".to_string()];
    let ignored = walk::Ignored::for_scope(root, &scope)?;
    walk::list_source_files(root, &scope, &ignored)
}

pub(super) fn census_line(root: &Path) -> String {
    census_line_with(root, crate::support_matrix::embedded())
}

pub(super) fn census_line_with(root: &Path, matrix: Result<SupportMatrix, Refusal>) -> String {
    let matrix = match matrix {
        Ok(matrix) => matrix,
        Err(refusal) => return format!("languages: error reading support matrix ({refusal})"),
    };
    let files = match walked_files(root) {
        Ok(f) => f,
        Err(e) => return format!("languages: error walking sources ({e})"),
    };
    if files.is_empty() {
        return "languages: no source files found".to_string();
    }

    let mut counts: Vec<(String, usize)> = Vec::new();
    for f in &files {
        let ext = match f.rfind('.') {
            Some(i) => f[i..].to_string(),
            None => String::new(),
        };
        match counts.iter_mut().find(|(e, _)| *e == ext) {
            Some(entry) => entry.1 += 1,
            None => counts.push((ext, 1)),
        }
    }
    counts.sort();

    let mut groups = Vec::new();
    for level in matrix.levels() {
        let group: Vec<&(String, usize)> = counts
            .iter()
            .filter(|(ext, _)| {
                matrix
                    .language_for_suffix(ext)
                    .is_some_and(|language| language.level == level.id)
            })
            .collect();
        if !group.is_empty() {
            groups.push(format!("{} ({})", fmt_group(&group), level.name));
        }
    }
    let not_indexed: Vec<&(String, usize)> = counts
        .iter()
        .filter(|(ext, _)| matrix.language_for_suffix(ext).is_none())
        .collect();
    if !not_indexed.is_empty() {
        groups.push(format!(
            "{} (present, not indexed)",
            fmt_group(&not_indexed)
        ));
    }
    format!("languages: {}", groups.join("; "))
}

fn fmt_group(group: &[&(String, usize)]) -> String {
    group
        .iter()
        .map(|(ext, count)| format!("{count} {ext}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(prefix: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "scout-initcmd-census-{prefix}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn matrix() -> SupportMatrix {
        crate::support_matrix::embedded().expect("the committed data file parses")
    }

    // -- census_line ---------------------------------------------------

    #[test]
    fn census_line_reports_each_level_and_the_unindexed_files() {
        let dir = temp_dir("census-mixed");
        fs::write(dir.join("A.cs"), "namespace X { class A {} }").unwrap();
        fs::write(dir.join("B.cs"), "namespace X { class B {} }").unwrap();
        fs::write(dir.join("c.ts"), "export const x = 1;").unwrap();
        fs::write(dir.join("d.md"), "# doc").unwrap();
        let line = census_line_with(&dir, Ok(matrix()));
        assert_eq!(
            line,
            "languages: 2 .cs (Stable); 1 .ts (Preview); 1 .md (present, not indexed)"
        );
    }

    #[test]
    fn census_line_all_stable_omits_the_unsupported_clause() {
        let dir = temp_dir("census-cs-only");
        fs::write(dir.join("A.cs"), "namespace X { class A {} }").unwrap();
        let line = census_line_with(&dir, Ok(matrix()));
        assert_eq!(line, "languages: 1 .cs (Stable)");
    }

    #[test]
    fn census_line_no_supported_still_reports_unsupported() {
        let dir = temp_dir("census-unsupported-only");
        fs::write(dir.join("a.md"), "# doc").unwrap();
        let line = census_line_with(&dir, Ok(matrix()));
        assert_eq!(line, "languages: 1 .md (present, not indexed)");
    }

    #[test]
    fn census_line_empty_repo_reports_no_source_files() {
        let dir = temp_dir("census-empty");
        assert_eq!(census_line(&dir), "languages: no source files found");
    }

    #[test]
    fn census_line_counts_every_module_suffix_in_one_preview_group() {
        let dir = temp_dir("census-module-suffixes");
        fs::write(dir.join("a.mjs"), "export const a = 1;").unwrap();
        fs::write(dir.join("b.cjs"), "module.exports = {};").unwrap();
        fs::write(dir.join("c.mts"), "export const c = 1;").unwrap();
        fs::write(dir.join("d.cts"), "export const d = 1;").unwrap();
        fs::write(dir.join("e.MJS"), "export const e = 1;").unwrap();
        assert_eq!(
            census_line_with(&dir, Ok(matrix())),
            "languages: 1 .cjs, 1 .cts, 1 .mjs, 1 .mts (Preview)"
        );
    }

    #[test]
    fn census_line_groups_languages_at_the_same_level_together() {
        let dir = temp_dir("census-rust");
        fs::write(dir.join("A.cs"), "namespace X { class A {} }").unwrap();
        fs::write(dir.join("b.ts"), "export const x = 1;").unwrap();
        fs::write(dir.join("c.rs"), "fn c() {}").unwrap();
        fs::write(dir.join("d.rs"), "fn d() {}").unwrap();
        fs::write(dir.join("e.md"), "# doc").unwrap();
        assert_eq!(
            census_line_with(&dir, Ok(matrix())),
            "languages: 1 .cs (Stable); 2 .rs, 1 .ts (Preview); 1 .md (present, not indexed)"
        );
    }

    #[test]
    fn census_line_rust_only_prints_only_the_preview_level() {
        let dir = temp_dir("census-rust-only");
        fs::write(dir.join("lib.rs"), "fn f() {}").unwrap();
        assert_eq!(
            census_line_with(&dir, Ok(matrix())),
            "languages: 1 .rs (Preview)"
        );
    }

    #[test]
    fn census_line_names_a_matrix_refusal_and_keeps_init_running() {
        let dir = temp_dir("census-refusal");
        let refusal =
            crate::support_matrix::parse("support-matrix.json", "{").expect_err("refused");
        let line = census_line_with(&dir, Err(refusal));
        assert!(
            line.starts_with("languages: error reading support matrix"),
            "{line}"
        );
        assert!(line.contains("support-matrix.json"), "{line}");
    }
}
