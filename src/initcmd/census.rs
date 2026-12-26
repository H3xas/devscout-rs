// The input census `init` prints: every file `walk::list_source_files`
// enumerates, counted by extension and grouped by the level the committed
// support matrix gives its language, with the indexed inputs that carry no
// level of their own on their own line. Kept in its own sibling file (not
// inline in `initcmd.rs`) because that file sits at its
// `tools/size-ratchet.toml` ceiling.

use std::path::Path;

use crate::support_matrix::{Refusal, SupportMatrix};
use crate::walk;

// ---------------------------------------------------------------------------
// Input census. Rather than a second, independent recursive walker, this
// counts extensions over exactly the file set `walk::list_source_files` already
// enumerates (its `SKIP_DIRS`/`SOURCE_EXT` contract, in a Git root minus the
// paths Git reports as ignored). A counted supporting input states that
// devscout processes that format; it says nothing about whether any file of
// the format reaches a component or contributes an edge, so no graph, cache or
// component state is read here. Bounded consequence, noted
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

    let counts = count_suffixes(&files);
    let mut lines = Vec::new();
    // A supporting-input count is a capability statement of its own, so a root
    // that holds only those files prints no language line at all rather than
    // an empty one.
    let languages = language_groups(&matrix, &counts);
    if !languages.is_empty() {
        lines.push(format!("languages: {}", languages.join("; ")));
    }
    let supporting = supporting_groups(&matrix, &counts);
    if !supporting.is_empty() {
        lines.push(format!("supporting inputs: {}", supporting.join("; ")));
    }
    lines.join("\n")
}

fn count_suffixes(files: &[String]) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for f in files {
        let ext = format!(".{}", crate::repo_path::extension(f));
        match counts.iter_mut().find(|(e, _)| *e == ext) {
            Some(entry) => entry.1 += 1,
            None => counts.push((ext, 1)),
        }
    }
    counts.sort();
    counts
}

fn language_groups(matrix: &SupportMatrix, counts: &[(String, usize)]) -> Vec<String> {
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
            groups.push(format!("{} ({})", fmt_group(&group), one_line(&level.name)));
        }
    }
    let not_indexed: Vec<&(String, usize)> = counts
        .iter()
        .filter(|(ext, _)| {
            matrix.language_for_suffix(ext).is_none()
                && matrix.supporting_input_for_suffix(ext).is_none()
        })
        .collect();
    if !not_indexed.is_empty() {
        groups.push(format!(
            "{} (present, not indexed)",
            fmt_group(&not_indexed)
        ));
    }
    groups
}

fn supporting_groups(matrix: &SupportMatrix, counts: &[(String, usize)]) -> Vec<String> {
    let mut groups = Vec::new();
    for input in matrix.supporting_inputs() {
        let group: Vec<&(String, usize)> = counts
            .iter()
            .filter(|(ext, _)| input.suffixes.iter().any(|known| known == ext))
            .collect();
        if !group.is_empty() {
            groups.push(format!("{} ({})", fmt_group(&group), one_line(&input.name)));
        }
    }
    groups
}

/// A label read from the matrix as it appears in the census: a line break
/// inside it would end the census line and start one that `init` did not
/// print.
fn one_line(label: &str) -> String {
    label.replace(['\n', '\r'], " ")
}

fn fmt_group(group: &[&(String, usize)]) -> String {
    group
        .iter()
        .map(|(ext, count)| format!("{count} {}", crate::printable::inline(ext)))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(prefix: &str) -> crate::test_process::TestPath {
        crate::test_process::fresh_dir(&format!("scout-initcmd-census-{prefix}"))
    }

    fn matrix() -> SupportMatrix {
        crate::support_matrix::embedded().expect("the committed data file parses")
    }

    // -- census_line ---------------------------------------------------

    #[test]
    fn census_line_reports_each_level_and_the_unindexed_files() {
        crate::test_process::run_test(None, || {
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
        })
    }

    #[test]
    fn census_line_all_stable_omits_the_unsupported_clause() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-cs-only");
            fs::write(dir.join("A.cs"), "namespace X { class A {} }").unwrap();
            let line = census_line_with(&dir, Ok(matrix()));
            assert_eq!(line, "languages: 1 .cs (Stable)");
        })
    }

    #[test]
    fn census_line_no_supported_still_reports_unsupported() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-unsupported-only");
            fs::write(dir.join("a.md"), "# doc").unwrap();
            let line = census_line_with(&dir, Ok(matrix()));
            assert_eq!(line, "languages: 1 .md (present, not indexed)");
        })
    }

    #[test]
    fn census_line_empty_repo_reports_no_source_files() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-empty");
            assert_eq!(census_line(&dir), "languages: no source files found");
        })
    }

    #[test]
    fn census_line_counts_every_module_suffix_in_one_preview_group() {
        crate::test_process::run_test(None, || {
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
        })
    }

    #[test]
    fn census_line_groups_languages_at_the_same_level_together() {
        crate::test_process::run_test(None, || {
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
        })
    }

    #[test]
    fn census_line_rust_only_prints_only_the_preview_level() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-rust-only");
            fs::write(dir.join("lib.rs"), "fn f() {}").unwrap();
            assert_eq!(
                census_line_with(&dir, Ok(matrix())),
                "languages: 1 .rs (Preview)"
            );
        })
    }

    // -- supporting inputs ---------------------------------------------

    fn write(dir: &Path, name: &str) {
        fs::write(dir.join(name), "x").unwrap();
    }

    #[test]
    fn supporting_inputs_ac_3_a_mixed_root_prints_the_supporting_line_after_the_language_line() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-mixed");
            write(&dir, "A.cs");
            write(&dir, "b.ts");
            write(&dir, "one.html");
            write(&dir, "two.html");
            write(&dir, "panel.xaml");
            write(&dir, "Strings.resw");
            write(&dir, "Labels.resx");
            assert_eq!(
            census_line_with(&dir, Ok(matrix())),
            "languages: 1 .cs (Stable); 1 .ts (Preview)\n\
             supporting inputs: 2 .html (Angular templates); 1 .xaml (XAML markup); 1 .resw, 1 .resx (Resources)"
        );
        })
    }

    #[test]
    fn supporting_inputs_ac_3_a_supporting_only_root_prints_no_language_line() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-only");
            write(&dir, "card.html");
            write(&dir, "panel.xaml");
            write(&dir, "Strings.resw");
            let line = census_line_with(&dir, Ok(matrix()));
            assert_eq!(
            line,
            "supporting inputs: 1 .html (Angular templates); 1 .xaml (XAML markup); 1 .resw (Resources)"
        );
            assert!(!line.contains("languages:"), "{line}");
            assert!(!line.contains("no source files"), "{line}");
        })
    }

    #[test]
    fn supporting_inputs_ac_3_a_counted_supporting_suffix_is_not_reported_unindexed() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-not-indexed");
            write(&dir, "card.html");
            write(&dir, "notes.md");
            assert_eq!(
                census_line_with(&dir, Ok(matrix())),
                "languages: 1 .md (present, not indexed)\n\
             supporting inputs: 1 .html (Angular templates)"
            );
        })
    }

    #[test]
    fn supporting_inputs_ac_3_a_root_without_supporting_files_keeps_the_old_text() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-absent");
            write(&dir, "A.cs");
            write(&dir, "notes.md");
            let line = census_line_with(&dir, Ok(matrix()));
            assert_eq!(
                line,
                "languages: 1 .cs (Stable); 1 .md (present, not indexed)"
            );
            assert!(!line.contains("supporting inputs"), "{line}");
        })
    }

    #[test]
    fn supporting_inputs_ac_3_the_label_comes_from_the_matrix_not_the_census_code() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-label");
            write(&dir, "card.html");
            let mut relabelled = matrix();
            relabelled.supporting_inputs[0].name = "Templates".to_string();
            assert_eq!(
                census_line_with(&dir, Ok(relabelled)),
                "supporting inputs: 1 .html (Templates)"
            );
        })
    }

    #[test]
    fn supporting_inputs_ac_3_groups_follow_the_matrix_and_suffixes_sort_lexically() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-order");
            write(&dir, "Labels.resx");
            write(&dir, "Strings.resw");
            write(&dir, "card.html");
            assert_eq!(
                census_line_with(&dir, Ok(matrix())),
                "supporting inputs: 1 .html (Angular templates); 1 .resw, 1 .resx (Resources)"
            );
        })
    }

    #[test]
    fn supporting_inputs_ac_3_a_label_with_a_line_break_stays_one_census_line() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-break");
            write(&dir, "card.html");
            write(&dir, "A.cs");
            let mut broken = matrix();
            broken.supporting_inputs[0].name = "Angular\ntemplates".to_string();
            broken.levels[0].name = "Stable\r\nfor now".to_string();
            let line = census_line_with(&dir, Ok(broken));
            assert_eq!(line.lines().count(), 2, "{line}");
            assert!(line.contains("(Angular templates)"), "{line}");
            assert!(line.contains("(Stable  for now)"), "{line}");
        })
    }

    #[test]
    fn supporting_inputs_ac_3_an_empty_collection_keeps_the_language_only_text() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-empty-collection");
            write(&dir, "card.html");
            write(&dir, "notes.md");
            let mut empty = matrix();
            empty.supporting_inputs.clear();
            assert_eq!(
                census_line_with(&dir, Ok(empty)),
                "languages: 1 .html, 1 .md (present, not indexed)"
            );
        })
    }

    #[test]
    fn supporting_inputs_ac_4_each_supporting_group_alone_prints_its_own_group() {
        crate::test_process::run_test(None, || {
            let cases = [
                ("census-supporting-html", "card.html", ".html"),
                ("census-supporting-xaml", "panel.xaml", ".xaml"),
                ("census-supporting-resources", "Strings.resw", ".resw"),
            ];
            for (prefix, file, suffix) in cases {
                let dir = temp_dir(prefix);
                write(&dir, file);
                let line = census_line_with(&dir, Ok(matrix()));
                assert_eq!(
                    line,
                    format!(
                        "supporting inputs: 1 {suffix} ({})",
                        match suffix {
                            ".html" => "Angular templates",
                            ".xaml" => "XAML markup",
                            _ => "Resources",
                        }
                    )
                );
            }
        })
    }

    #[test]
    fn supporting_inputs_ac_4_every_supporting_format_together_names_each_group() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-all");
            write(&dir, "card.html");
            write(&dir, "panel.xaml");
            write(&dir, "Strings.resw");
            write(&dir, "Labels.resx");
            assert_eq!(
            census_line_with(&dir, Ok(matrix())),
            "supporting inputs: 1 .html (Angular templates); 1 .xaml (XAML markup); 1 .resw, 1 .resx (Resources)"
        );
        })
    }

    #[test]
    fn supporting_inputs_ac_4_uppercase_and_near_match_suffixes_stay_outside_the_walk() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-case");
            write(&dir, "card.HTML");
            write(&dir, "panel.XAML");
            write(&dir, "page.htm");
            write(&dir, "App.xml");
            assert_eq!(census_line(&dir), "languages: no source files found");
        })
    }

    #[test]
    fn supporting_inputs_ac_4_an_unwalkable_root_keeps_the_walk_diagnostic() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-supporting-unwalkable");
            let file = dir.join("not-a-directory");
            fs::write(&file, "x").unwrap();
            let line = census_line(&file);
            assert!(
                line.starts_with("languages: error walking sources"),
                "{line}"
            );
        })
    }

    #[test]
    fn census_line_names_a_matrix_refusal_and_keeps_init_running() {
        crate::test_process::run_test(None, || {
            let dir = temp_dir("census-refusal");
            let refusal =
                crate::support_matrix::parse("support-matrix.json", "{").expect_err("refused");
            let line = census_line_with(&dir, Err(refusal));
            assert!(
                line.starts_with("languages: error reading support matrix"),
                "{line}"
            );
            assert!(line.contains("support-matrix.json"), "{line}");
        })
    }
}
