//! The language support matrix: one data file, one generated page, one README
//! block, the `init` census labels and the release asset.
//!
//! The checks run in this order: parse the data, prove every claim has
//! evidence, prove each level follows its bar, and only then compare or
//! rewrite the generated page. A failure in the first three never reaches a
//! `BLESS=1` write.

mod test_process;

#[path = "support_matrix/escaping.rs"]
mod escaping;
#[path = "support_matrix/evidence.rs"]
mod evidence;
#[path = "support_matrix/levels.rs"]
mod levels;
#[path = "support_matrix/mutations.rs"]
mod mutations;
#[path = "support_matrix/render.rs"]
mod render;
#[path = "support_matrix/supporting_inputs.rs"]
mod supporting_inputs;
#[path = "docs_sync/sync.rs"]
mod sync;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use devscout_rs::support_matrix::{self, Cell, Language, SupportMatrix};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn data_path() -> PathBuf {
    root().join(support_matrix::DATA_FILE)
}

fn data_text() -> String {
    fs::read_to_string(data_path()).expect("the committed data file is readable")
}

fn matrix() -> SupportMatrix {
    support_matrix::load(&data_path()).expect("the committed data file parses")
}

fn bless() -> bool {
    env::var("BLESS").as_deref() == Ok("1")
}

/// Validate the data, then compare or rewrite the page and the README block.
fn regenerate(matrix: &SupportMatrix, source: &Path, out: &Path) -> Result<(), String> {
    let mut failures = evidence::failures(matrix, source);
    failures.extend(levels::failures(matrix, source));
    if !failures.is_empty() {
        return Err(format!(
            "the support matrix is not ready to publish:\n  {}",
            failures.join("\n  ")
        ));
    }
    let page = render::page(matrix);
    sync::sync_page(
        &out.join("docs/reference/support-matrix.md"),
        &page,
        bless(),
        render::REGENERATE,
    )?;
    let readme = out.join("README.md");
    let basis = if readme.exists() {
        &readme
    } else {
        &source.join("README.md")
    };
    let original = fs::read_to_string(basis)
        .map_err(|error| format!("cannot read {}: {error}", basis.display()))?;
    let spliced = render::splice_readme(&original, &render::readme_block(matrix))?;
    sync::sync_page(&readme, &spliced, bless(), render::REGENERATE)?;
    Ok(())
}

fn cell_mut<'a>(matrix: &'a mut SupportMatrix, row: &str, language: &str) -> &'a mut Cell {
    for group in &mut matrix.groups {
        for candidate in &mut group.rows {
            if candidate.id == row {
                return candidate
                    .cells
                    .get_mut(language)
                    .unwrap_or_else(|| panic!("row {row} has no {language} cell"));
            }
        }
    }
    panic!("no row {row}");
}

fn language_mut<'a>(matrix: &'a mut SupportMatrix, id: &str) -> &'a mut Language {
    matrix
        .languages
        .iter_mut()
        .find(|language| language.id == id)
        .unwrap_or_else(|| panic!("no language {id}"))
}

// ---------------------------------------------------------------- AC 1

#[test]
fn support_matrix_ac_1_languages_and_groups_are_in_order() {
    crate::test_process::run_test(None, || {
        let matrix = matrix();
        let languages: Vec<&str> = matrix
            .languages
            .iter()
            .map(|language| language.id.as_str())
            .collect();
        assert_eq!(languages, ["csharp", "typescript", "javascript", "rust"]);
        let groups: Vec<&str> = matrix
            .groups
            .iter()
            .map(|group| group.id.as_str())
            .collect();
        assert_eq!(groups, ["query", "relationships", "inputs", "layers"]);
    })
}

#[test]
fn support_matrix_ac_1_query_rows_are_the_five_verbs() {
    crate::test_process::run_test(None, || {
        let matrix = matrix();
        let group = matrix.group("query").expect("a query group");
        let rows: Vec<&str> = group.rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(rows, ["find", "refs", "read", "impact", "tests"]);
    })
}

#[test]
fn support_matrix_ac_1_required_relationship_rows() {
    crate::test_process::run_test(None, || {
        let matrix = matrix();
        let angular = matrix
            .row("angular-template-reads")
            .expect("an angular row");
        let typescript = angular.cells.get("typescript").expect("a TypeScript cell");
        assert!(
            typescript.status == "supported" || typescript.status == "partial",
            "{}",
            typescript.status
        );
        for id in ["bus-hop", "transport"] {
            let row = matrix.row(id).unwrap_or_else(|| panic!("a {id} row"));
            let csharp = row
                .cells
                .get("csharp")
                .unwrap_or_else(|| panic!("a C# cell on {id}"));
            assert!(
                csharp.status == "supported" || csharp.status == "partial",
                "{id}: {}",
                csharp.status
            );
        }
    })
}

#[test]
fn support_matrix_ac_1_levels_and_legend() {
    crate::test_process::run_test(None, || {
        let matrix = matrix();
        let levels: Vec<&str> = matrix
            .levels
            .iter()
            .map(|level| level.id.as_str())
            .collect();
        assert_eq!(levels, ["stable", "preview", "experimental"]);
        assert!(matrix
            .levels
            .iter()
            .all(|level| !level.bar.trim().is_empty() && !level.promise.trim().is_empty()));
        let statuses: Vec<&str> = matrix
            .legend
            .statuses
            .iter()
            .map(|status| status.id.as_str())
            .collect();
        assert_eq!(statuses, ["supported", "partial", "not-supported", "n/a"]);
        let modifiers: Vec<&str> = matrix
            .legend
            .modifiers
            .iter()
            .map(|modifier| modifier.id.as_str())
            .collect();
        assert_eq!(modifiers, ["candidate", "opt-in", "NEW"]);
    })
}

#[test]
fn support_matrix_ac_1_version_matches_the_crate() {
    crate::test_process::run_test(None, || {
        assert_eq!(matrix().version, env!("CARGO_PKG_VERSION"));
    })
}

#[test]
fn support_matrix_ac_1_every_row_has_every_language() {
    crate::test_process::run_test(None, || {
        let matrix = matrix();
        for group in &matrix.groups {
            for row in &group.rows {
                for language in matrix.languages() {
                    assert!(
                        row.cells.contains_key(&language.id),
                        "{} has no {} cell",
                        row.id,
                        language.id
                    );
                }
            }
        }
    })
}

// ---------------------------------------------------------------- AC 2

#[test]
fn support_matrix_ac_2_every_claim_has_evidence() {
    crate::test_process::run_test(None, || {
        let failures = evidence::failures(&matrix(), &root());
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    })
}

#[test]
fn support_matrix_ac_2_a_missing_test_function_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        cell_mut(&mut matrix, "find", "csharp").evidence =
            Some(vec![devscout_rs::support_matrix::Evidence {
                test: Some("tests/conformance.rs::no_such_test".to_string()),
                fixture: None,
            }]);
        let failures = evidence::failures(&matrix, &root());
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("find/csharp") && failure.contains("no_such_test")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_2_a_function_without_test_attribute_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        cell_mut(&mut matrix, "find", "csharp").evidence =
            Some(vec![devscout_rs::support_matrix::Evidence {
                test: Some("tests/init_full.rs::temp_dir".to_string()),
                fixture: None,
            }]);
        let failures = evidence::failures(&matrix, &root());
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("find/csharp")
                    && failure.contains("no test function")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_2_an_ignored_test_fails() {
    crate::test_process::run_test(None, || {
        let temp = temp_dir("ignored");
        fs::create_dir_all(temp.join("tests")).unwrap();
        fs::write(
            temp.join("tests/ignored.rs"),
            "#[test]\n#[ignore]\nfn skipped() {}\n",
        )
        .unwrap();
        let mut matrix = matrix();
        cell_mut(&mut matrix, "find", "csharp").evidence =
            Some(vec![devscout_rs::support_matrix::Evidence {
                test: Some("tests/ignored.rs::skipped".to_string()),
                fixture: None,
            }]);
        let failures = evidence::failures(&matrix, &temp);
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("find/csharp") && failure.contains("is ignored")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_2_a_missing_fixture_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        cell_mut(&mut matrix, "find", "csharp").evidence =
            Some(vec![devscout_rs::support_matrix::Evidence {
                test: None,
                fixture: Some("fixtures/no-such-fixture".to_string()),
            }]);
        let failures = evidence::failures(&matrix, &root());
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("find/csharp")
                    && failure.contains("not a directory")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_2_a_supported_cell_without_evidence_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        cell_mut(&mut matrix, "find", "csharp").evidence = None;
        let failures = evidence::failures(&matrix, &root());
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("find/csharp")
                    && failure.contains("names no evidence")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_2_a_missing_quote_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        let language = language_mut(&mut matrix, "csharp");
        language
            .precision
            .as_mut()
            .expect("a precision claim")
            .quote = "no such figure".to_string();
        let failures = evidence::failures(&matrix, &root());
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("csharp precision")
                    && failure.contains("quoted figure")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_2_a_verify_placeholder_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        cell_mut(&mut matrix, "find", "csharp").note = Some("verify".to_string());
        let failures = evidence::failures(&matrix, &root());
        assert!(
            failures.iter().any(|failure| failure.contains("verify")),
            "{failures:?}"
        );
    })
}

// ---------------------------------------------------------------- AC 3

#[test]
fn support_matrix_ac_3_levels_follow_the_bars() {
    crate::test_process::run_test(None, || {
        let failures = levels::failures(&matrix(), &root());
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    })
}

#[test]
fn support_matrix_ac_3_a_partial_query_cell_demotes() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        cell_mut(&mut matrix, "tests", "csharp").status = "partial".to_string();
        let failures = levels::failures(&matrix, &root());
        assert!(
            failures.iter().any(|failure| failure.contains("csharp")
                && failure.contains("stable")
                && failure.contains("preview")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_3_a_declared_stable_without_a_catalogue_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        language_mut(&mut matrix, "typescript").level = "stable".to_string();
        let failures = levels::failures(&matrix, &root());
        assert!(
            failures.iter().any(|failure| failure.contains("typescript")
                && failure.contains("no construct catalogue page")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_3_an_unregistered_corpus_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        let language = language_mut(&mut matrix, "csharp");
        language
            .precision
            .as_mut()
            .expect("a precision claim")
            .corpus = "no-such-corpus".to_string();
        let failures = levels::failures(&matrix, &root());
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("not registered")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_3_a_value_below_the_bar_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        let language = language_mut(&mut matrix, "csharp");
        language
            .precision
            .as_mut()
            .expect("a precision claim")
            .value = "0.97".to_string();
        let failures = levels::failures(&matrix, &root());
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("below 0.98")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_3_a_page_that_is_not_a_catalogue_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        let language = language_mut(&mut matrix, "typescript");
        language.level = "stable".to_string();
        language.catalogue = Some("docs/reference/typescript-modules.md".to_string());
        let failures = levels::failures(&matrix, &root());
        assert!(
            failures
                .iter()
                .any(|failure| failure.contains("not a construct catalogue page")),
            "{failures:?}"
        );
    })
}

#[test]
fn support_matrix_ac_3_a_language_that_meets_no_bar_fails() {
    crate::test_process::run_test(None, || {
        let mut matrix = matrix();
        for id in ["find", "refs", "read", "impact", "tests"] {
            cell_mut(&mut matrix, id, "csharp").status = "not-supported".to_string();
            cell_mut(&mut matrix, id, "csharp").evidence = None;
        }
        {
            let language = language_mut(&mut matrix, "csharp");
            language.catalogue = None;
            language.precision = None;
        }
        if let Some(group) = matrix.group("relationships") {
            let rows: Vec<String> = group.rows.iter().map(|row| row.id.clone()).collect();
            for row in rows {
                let cell = cell_mut(&mut matrix, &row, "csharp");
                cell.status = "n/a".to_string();
                cell.evidence = None;
            }
        }
        let failures = levels::failures(&matrix, &root());
        assert!(
        failures
            .iter()
            .any(|failure| failure.contains("csharp") && failure.contains("meets no level bar")),
        "{failures:?}"
    );
    })
}

// ---------------------------------------------------------------- AC 4

#[test]
fn support_matrix_ac_4_the_page_and_readme_are_in_sync() {
    crate::test_process::run_test(None, || {
        if let Err(message) = regenerate(&matrix(), &root(), &root()) {
            panic!("{message}");
        }
    })
}

#[test]
fn support_matrix_ac_4_the_four_paragraphs_are_gone() {
    crate::test_process::run_test(None, || {
        let readme = fs::read_to_string(root().join("README.md")).expect("a README");
        assert!(readme.contains(render::BEGIN));
        assert!(readme.contains(render::END));
        assert!(!readme.contains("is the complete story"));
        assert!(!readme.contains("indexed for `find` and file purposes"));
        assert!(readme.contains("docs/limitations.md"));
    })
}

#[test]
fn support_matrix_ac_4_the_docs_index_links_the_page() {
    crate::test_process::run_test(None, || {
        let index = fs::read_to_string(root().join("docs/README.md")).expect("the docs index");
        assert!(index.contains("reference/support-matrix.md"), "{index}");
    })
}

#[test]
fn support_matrix_ac_4_the_stable_promise_links_the_stability_policy() {
    crate::test_process::run_test(None, || {
        let page =
            fs::read_to_string(root().join("docs/reference/support-matrix.md")).expect("the page");
        assert!(page.contains("[stability policy](stability.md)"), "{page}");
        assert!(
            root().join("docs/reference/stability.md").exists(),
            "the stability policy page is absent"
        );
    })
}

#[test]
fn support_matrix_ac_4_drift_names_the_page_and_the_command() {
    crate::test_process::run_test(None, || {
        let temp = temp_dir("drift");
        let path = temp.join("support-matrix.md");
        fs::write(&path, "stale\n").expect("a stale page");
        let message = sync::sync_page(&path, "fresh\n", false, render::REGENERATE)
            .expect_err("a stale page is a failure");
        assert!(message.contains("support-matrix.md"), "{message}");
        assert!(message.contains(render::REGENERATE), "{message}");
    })
}

#[test]
fn support_matrix_ac_4_bad_data_under_bless_writes_nothing() {
    crate::test_process::run_test(None, || {
        let temp = temp_dir("bad-bless");
        let mut bad = matrix();
        cell_mut(&mut bad, "find", "csharp").evidence = None;
        let result = regenerate(&bad, &root(), &temp);
        assert!(result.is_err(), "bad data was written");
        assert!(!temp.join("docs/reference/support-matrix.md").exists());
        assert!(!temp.join("README.md").exists());
    })
}

#[test]
fn support_matrix_ac_4_a_missing_marker_fails() {
    crate::test_process::run_test(None, || {
        let message = render::splice_readme("no markers\n", "block\n")
            .expect_err("a README without markers is refused");
        assert!(message.contains(render::BEGIN), "{message}");
    })
}

// ---------------------------------------------------------------- AC 5

#[test]
fn support_matrix_ac_5_init_prints_levels() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("init");
        run_git(&dir, &["init", "-q"]);
        fs::write(dir.join("A.cs"), "namespace X { class A {} }").unwrap();
        fs::write(dir.join("B.cs"), "namespace X { class B {} }").unwrap();
        fs::write(dir.join("c.ts"), "export const x = 1;").unwrap();
        fs::write(dir.join("d.mjs"), "export const d = 1;").unwrap();
        fs::write(dir.join("e.rs"), "fn e() {}").unwrap();
        fs::write(dir.join("f.md"), "# doc").unwrap();
        let env = fresh_env("init");
        let output = test_process::devscout_command()
            .args(["init", "--no-hooks", "--no-map"])
            .current_dir(&dir)
            .env("HOME", &env.home)
            .env("SCOUT_REGISTRY", &env.registry)
            .env("SCOUT_CONTENT_DB", &env.content_db)
            .output()
            .expect("the test-built binary runs");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).expect("stdout is UTF-8");
        assert!(
        stdout.contains(
            "languages: 2 .cs (Stable); 1 .mjs, 1 .rs, 1 .ts (Preview); 1 .md (present, not indexed)"
        ),
        "{stdout}"
    );
        assert!(!stdout.contains("fully supported"), "{stdout}");
        assert!(!stdout.contains("narrower edge coverage"), "{stdout}");
        assert!(!stdout.contains("path-resolved edges"), "{stdout}");
    })
}

// ---------------------------------------------------------------- AC 6

#[test]
fn support_matrix_ac_6_unknown_status_is_refused() {
    crate::test_process::run_test(None, || {
        let text = mutations::Defect::UnknownStatus.apply(&data_text());
        let refusal = support_matrix::parse("support-matrix.json", &text).expect_err("refused");
        assert!(refusal.to_string().contains("support-matrix.json"));
        assert!(refusal.detail().contains("maybe"), "{refusal}");
    })
}

#[test]
fn support_matrix_ac_6_unknown_level_is_refused() {
    crate::test_process::run_test(None, || {
        let text = mutations::Defect::UnknownLevel.apply(&data_text());
        let refusal = support_matrix::parse("support-matrix.json", &text).expect_err("refused");
        assert!(refusal.detail().contains("beta"), "{refusal}");
    })
}

#[test]
fn support_matrix_ac_6_unknown_modifier_is_refused() {
    crate::test_process::run_test(None, || {
        let text = mutations::Defect::UnknownModifier.apply(&data_text());
        let refusal = support_matrix::parse("support-matrix.json", &text).expect_err("refused");
        assert!(refusal.detail().contains("beta"), "{refusal}");
    })
}

#[test]
fn support_matrix_ac_6_unknown_key_is_refused() {
    crate::test_process::run_test(None, || {
        let text = mutations::Defect::UnknownKey("extra").apply(&data_text());
        let refusal = support_matrix::parse("support-matrix.json", &text).expect_err("refused");
        assert!(refusal.detail().contains("extra"), "{refusal}");
    })
}

#[test]
fn support_matrix_ac_6_missing_field_is_refused() {
    crate::test_process::run_test(None, || {
        let text = mutations::Defect::MissingVersion.apply(&data_text());
        let refusal = support_matrix::parse("support-matrix.json", &text).expect_err("refused");
        assert!(refusal.detail().contains("version"), "{refusal}");
    })
}

#[test]
fn support_matrix_ac_6_unreadable_json_is_refused() {
    crate::test_process::run_test(None, || {
        let refusal = support_matrix::parse("support-matrix.json", "{").expect_err("refused");
        assert!(refusal.file() == "support-matrix.json");
    })
}

#[test]
fn support_matrix_ac_6_duplicate_key_is_refused() {
    crate::test_process::run_test(None, || {
        let text = mutations::Defect::DuplicateVersion.apply(&data_text());
        let refusal = support_matrix::parse("support-matrix.json", &text).expect_err("refused");
        assert!(refusal.detail().contains("duplicate key"), "{refusal}");
    })
}

#[test]
fn support_matrix_ac_6_the_committed_file_parses() {
    crate::test_process::run_test(None, || {
        support_matrix::load(&data_path()).expect("the committed file parses");
    })
}

fn parse_mutation(text: &str) -> Result<String, String> {
    support_matrix::parse("support-matrix.json", text)
        .map(|matrix| matrix.version)
        .map_err(|refusal| refusal.to_string())
}

#[test]
fn support_matrix_mutation_ac_1_disk_layouts() {
    crate::test_process::run_test(None, || {
        mutations::verify_layouts(
            &data_text(),
            "disk",
            &mutations::disk_defects(),
            parse_mutation,
        );
    })
}

#[test]
fn support_matrix_mutation_ac_2_disk_versions() {
    crate::test_process::run_test(None, || {
        mutations::verify_versions(
            &data_text(),
            "disk",
            &mutations::disk_defects(),
            parse_mutation,
        );
    })
}

fn cells_value() -> serde_json::Value {
    let value: serde_json::Value = serde_json::from_str(&data_text()).expect("the data is JSON");
    value["groups"][0]["rows"][0]["cells"].clone()
}

fn parse_with_cells(cells: serde_json::Value) -> Result<SupportMatrix, support_matrix::Refusal> {
    let mut value: serde_json::Value =
        serde_json::from_str(&data_text()).expect("the data is JSON");
    value["groups"][0]["rows"][0]["cells"] = cells;
    support_matrix::parse(
        "support-matrix.json",
        &serde_json::to_string(&value).unwrap(),
    )
}

#[test]
fn support_matrix_ac_6_a_cell_for_an_unknown_language_is_refused() {
    crate::test_process::run_test(None, || {
        let mut cells = cells_value();
        cells
            .as_object_mut()
            .expect("a cells map")
            .insert("go".to_string(), serde_json::json!({ "status": "n/a" }));
        let refusal = parse_with_cells(cells).expect_err("an unknown language key is refused");
        assert!(refusal.detail().contains("go"), "{refusal}");
    })
}

#[test]
fn support_matrix_ac_6_a_missing_cell_is_refused() {
    crate::test_process::run_test(None, || {
        let mut cells = cells_value();
        cells.as_object_mut().expect("a cells map").remove("rust");
        let refusal = parse_with_cells(cells).expect_err("a missing language cell is refused");
        assert!(refusal.detail().contains("rust"), "{refusal}");
    })
}

// ---------------------------------------------------------------- AC 7

#[test]
fn support_matrix_ac_7_release_workflow_uploads_the_data_file() {
    crate::test_process::run_test(None, || {
        let workflow = fs::read_to_string(root().join(".github/workflows/release.yml"))
            .expect("the release workflow");
        let sbom = workflow
            .split("  sbom:")
            .nth(1)
            .expect("the sbom job comes after its own header");
        let job = sbom.split("  crates-io:").next().expect("the job body");
        assert!(job.contains("if: github.event_name == 'push'"), "{job}");
        assert!(job.contains("docs/reference/support-matrix.json"), "{job}");
        assert!(job.contains("gh release upload"), "{job}");
    })
}

// ---------------------------------------------------------------- support

struct Env {
    registry: test_process::TestPath,
    content_db: test_process::TestPath,
    home: test_process::TestPath,
}

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("devscout-support-matrix-{prefix}")))
        .canonicalize()
        .expect("canonicalize temp dir")
}

fn fresh_env(prefix: &str) -> Env {
    let base = temp_dir(&format!("{prefix}-env"));
    let home = base.join("home");
    fs::create_dir_all(&home).expect("a home directory is writable");
    Env {
        registry: base.join("repos.json"),
        content_db: base.join("content.db"),
        home,
    }
}

fn run_git(dir: &Path, args: &[&str]) {
    let status = test_process::git_command()
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .status()
        .expect("git binary must be on PATH");
    assert!(status.success(), "git {args:?} failed in {}", dir.display());
}
