//! The supporting-input contract: the schema-2 collection, its refusals, the
//! census and page text it drives, and the generated documentation that
//! carries it.

use std::fs;

use devscout_rs::support_matrix::{self, Refusal, SupportMatrix, SupportingInput};

use super::{data_text, matrix, regenerate, root, temp_dir};

fn data_value() -> serde_json::Value {
    serde_json::from_str(&data_text()).expect("the committed data file is JSON")
}

/// Parse a document mutated in place, so a refusal test states the one field
/// it changes.
fn parse_mutated(mutate: impl FnOnce(&mut serde_json::Value)) -> Result<SupportMatrix, Refusal> {
    let mut value = data_value();
    mutate(&mut value);
    support_matrix::parse(
        "support-matrix.json",
        &serde_json::to_string(&value).expect("the mutated document serializes"),
    )
}

fn refused(result: Result<SupportMatrix, Refusal>, needle: &str) {
    let refusal = result.expect_err("the document is refused");
    assert_eq!(refusal.file(), "support-matrix.json", "{refusal}");
    assert!(refusal.detail().contains(needle), "{refusal}");
}

fn first_input(value: &mut serde_json::Value) -> &mut serde_json::Value {
    &mut value["supporting_inputs"][0]
}

/// One matrix descriptor, so an expected row names its fields.
#[derive(Debug, PartialEq)]
struct InputDescriptor<'a> {
    id: &'a str,
    name: &'a str,
    suffixes: Vec<&'a str>,
    language: &'a str,
    capabilities: Vec<&'a str>,
}

impl<'a> InputDescriptor<'a> {
    fn of(input: &'a SupportingInput) -> Self {
        Self {
            id: input.id.as_str(),
            name: input.name.as_str(),
            suffixes: input.suffixes.iter().map(String::as_str).collect(),
            language: input.language.as_str(),
            capabilities: input.capabilities.iter().map(String::as_str).collect(),
        }
    }
}

// ---------------------------------------------------------------- AC 1

#[test]
fn supporting_inputs_ac_1_the_committed_file_declares_three_inputs_in_matrix_order() {
    crate::test_process::run_test(None, || {
        let matrix = matrix();
        assert_eq!(matrix.schema_version, 2);
        let inputs: Vec<InputDescriptor> = matrix
            .supporting_inputs()
            .iter()
            .map(InputDescriptor::of)
            .collect();
        assert_eq!(
            inputs,
            vec![
                InputDescriptor {
                    id: "angular-templates",
                    name: "Angular templates",
                    suffixes: vec![".html"],
                    language: "typescript",
                    capabilities: vec!["angular-template-reads"],
                },
                InputDescriptor {
                    id: "xaml-markup",
                    name: "XAML markup",
                    suffixes: vec![".xaml"],
                    language: "csharp",
                    capabilities: vec!["xaml-markup"],
                },
                InputDescriptor {
                    id: "resources",
                    name: "Resources",
                    suffixes: vec![".resw", ".resx"],
                    language: "csharp",
                    capabilities: vec!["resource-names"],
                },
            ]
        );
    })
}

#[test]
fn supporting_inputs_ac_1_the_suffix_lookup_answers_and_no_language_claims_them() {
    crate::test_process::run_test(None, || {
        let matrix = matrix();
        for (suffix, id) in [
            (".html", "angular-templates"),
            (".xaml", "xaml-markup"),
            (".resw", "resources"),
            (".resx", "resources"),
        ] {
            assert_eq!(
                matrix
                    .supporting_input_for_suffix(suffix)
                    .map(|input| input.id.as_str()),
                Some(id),
                "{suffix}"
            );
            assert!(
                matrix.language_for_suffix(suffix).is_none(),
                "{suffix} is a language suffix too"
            );
        }
        assert!(matrix.supporting_input_for_suffix(".md").is_none());
        assert!(matrix.supporting_input_for_suffix(".cs").is_none());
    })
}

#[test]
fn supporting_inputs_ac_1_a_schema_one_document_without_the_collection_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| {
                value["schema_version"] = serde_json::json!(1);
                value
                    .as_object_mut()
                    .expect("a top-level object")
                    .remove("supporting_inputs");
            }),
            "schema_version 1 is not supported",
        );
    })
}

#[test]
fn supporting_inputs_ac_1_a_schema_one_document_with_the_collection_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| value["schema_version"] = serde_json::json!(1)),
            "schema_version 1 is not supported",
        );
    })
}

#[test]
fn supporting_inputs_ac_1_another_schema_version_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| value["schema_version"] = serde_json::json!(3)),
            "schema_version 3 is not supported",
        );
    })
}

#[test]
fn supporting_inputs_ac_1_a_missing_or_wrongly_typed_version_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| {
                value
                    .as_object_mut()
                    .expect("a top-level object")
                    .remove("schema_version");
            }),
            "schema_version",
        );
        refused(
            parse_mutated(|value| value["schema_version"] = serde_json::json!("2")),
            "invalid type",
        );
    })
}

// ---------------------------------------------------------------- AC 2

#[test]
fn supporting_inputs_ac_2_a_missing_collection_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| {
                value
                    .as_object_mut()
                    .expect("a top-level object")
                    .remove("supporting_inputs");
            }),
            "supporting_inputs",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_a_missing_descriptor_field_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| {
                first_input(value)
                    .as_object_mut()
                    .expect("a descriptor")
                    .remove("name");
            }),
            "name",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_a_wrongly_typed_field_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| first_input(value)["suffixes"] = serde_json::json!(".html")),
            "expected a sequence",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_an_unknown_descriptor_field_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| first_input(value)["extra"] = serde_json::json!(1)),
            "extra",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_a_literal_duplicate_descriptor_key_is_refused() {
    crate::test_process::run_test(None, || {
        let text = super::mutations::Defect::DuplicateInputId.apply(&data_text());
        refused(
            support_matrix::parse("support-matrix.json", &text),
            "duplicate key",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_a_blank_id_and_a_repeated_id_are_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| first_input(value)["id"] = serde_json::json!(" ")),
            "blank id",
        );
        refused(
            parse_mutated(|value| {
                value["supporting_inputs"][1]["id"] = serde_json::json!("angular-templates")
            }),
            "duplicate supporting input",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_a_blank_name_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| first_input(value)["name"] = serde_json::json!("")),
            "blank name",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_an_empty_or_repeated_suffix_list_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| first_input(value)["suffixes"] = serde_json::json!([])),
            "lists no suffix",
        );
        refused(
            parse_mutated(|value| {
                first_input(value)["suffixes"] = serde_json::json!([".html", ".html"]);
            }),
            "listed twice",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_a_malformed_suffix_is_refused() {
    crate::test_process::run_test(None, || {
        for bad in ["html", ".", ".HTML", ".ht-ml", ".html."] {
            let expected = bad;
            refused(
                parse_mutated(|value| {
                    first_input(value)["suffixes"] = serde_json::json!([expected])
                }),
                "not a dot and lowercase letters or digits",
            );
        }
    })
}

#[test]
fn supporting_inputs_ac_2_a_suffix_a_language_lists_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| first_input(value)["suffixes"] = serde_json::json!([".cs"])),
            "which a language already lists",
        );
        refused(
            parse_mutated(|value| {
                value["supporting_inputs"][2]["suffixes"] = serde_json::json!([".resw", ".html"]);
            }),
            "listed twice",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_an_unknown_language_or_capability_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| first_input(value)["language"] = serde_json::json!("go")),
            "which is unknown",
        );
        refused(
            parse_mutated(|value| {
                first_input(value)["capabilities"] = serde_json::json!(["no-such-row"]);
            }),
            "no-such-row",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_an_empty_blank_or_repeated_capability_list_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| first_input(value)["capabilities"] = serde_json::json!([])),
            "names no capability",
        );
        refused(
            parse_mutated(|value| {
                first_input(value)["capabilities"] = serde_json::json!([""]);
            }),
            "blank capability",
        );
        refused(
            parse_mutated(|value| {
                first_input(value)["capabilities"] =
                    serde_json::json!(["angular-template-reads", "angular-template-reads"]);
            }),
            "twice",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_a_linked_cell_that_claims_no_support_is_refused() {
    crate::test_process::run_test(None, || {
        refused(
            parse_mutated(|value| {
                first_input(value)["capabilities"] = serde_json::json!(["inherits"]);
            }),
            "\"not-supported\"",
        );
    })
}

#[test]
fn supporting_inputs_ac_2_missing_evidence_stops_generation_before_any_write() {
    crate::test_process::run_test(None, || {
        let temp = temp_dir("supporting-evidence");
        fs::create_dir_all(temp.join("docs/reference")).unwrap();
        let page = temp.join("docs/reference/support-matrix.md");
        let readme = temp.join("README.md");
        fs::write(&page, "sentinel page\n").unwrap();
        fs::write(
            &readme,
            format!(
                "{0}\nsentinel\n{1}\n",
                super::render::BEGIN,
                super::render::END
            ),
        )
        .unwrap();

        let mut bad = matrix();
        set_evidence(&mut bad, "xaml-markup", None);

        let result = regenerate(&bad, &root(), &temp);
        assert!(result.is_err(), "a claim without evidence generated output");
        assert_eq!(fs::read_to_string(&page).unwrap(), "sentinel page\n");
        assert!(fs::read_to_string(&readme).unwrap().contains("sentinel\n"));
    })
}

#[test]
fn supporting_inputs_ac_2_an_evidence_test_that_does_not_exist_stops_generation() {
    crate::test_process::run_test(None, || {
        let mut bad = matrix();
        set_evidence(
            &mut bad,
            "resource-names",
            Some(vec![devscout_rs::support_matrix::Evidence {
                test: Some("src/markup.rs::no_such_resource_test".to_string()),
                fixture: None,
            }]),
        );
        let temp = temp_dir("supporting-evidence-test");
        assert!(regenerate(&bad, &root(), &temp).is_err());
    })
}

/// Replace the evidence of one row's C# cell: the language column every
/// supporting descriptor links.
fn set_evidence(
    matrix: &mut SupportMatrix,
    row_id: &str,
    evidence: Option<Vec<devscout_rs::support_matrix::Evidence>>,
) {
    let row = matrix
        .groups
        .iter_mut()
        .flat_map(|group| &mut group.rows)
        .find(|row| row.id == row_id)
        .expect("a capability row with this id");
    row.cells.get_mut("csharp").expect("a C# cell").evidence = evidence;
}

// ---------------------------------------------------------------- AC 3

#[test]
fn supporting_inputs_ac_3_the_page_renders_a_linked_input_table() {
    crate::test_process::run_test(None, || {
        let page = super::render::page(&matrix());
        assert!(page.contains("## Supporting inputs"), "{page}");
        for (name, suffix, anchor) in [
            ("Angular templates", "`.html`", "row-angular-template-reads"),
            ("XAML markup", "`.xaml`", "row-xaml-markup"),
            ("Resources", "`.resw` `.resx`", "row-resource-names"),
        ] {
            assert!(page.contains(name), "{name}");
            assert!(page.contains(suffix), "{suffix}");
            assert!(page.contains(&format!("](#{anchor})")), "{anchor}");
            assert!(page.contains(&format!("id=\"{anchor}\"")), "{anchor}");
        }
    })
}

#[test]
fn supporting_inputs_ac_3_a_label_cannot_split_its_table_row() {
    crate::test_process::run_test(None, || {
        let mut hostile = matrix();
        hostile.supporting_inputs[1].name = "Markup | files\nhere".to_string();
        let page = super::render::page(&hostile);
        let row = page
            .lines()
            .find(|line| line.starts_with("| Markup"))
            .expect("the hostile label's row");
        assert!(row.contains("Markup \\| files here"), "{row}");
        let separators = row.replace("\\|", "").matches('|').count();
        assert_eq!(separators, 5, "{row}");
    })
}

#[test]
fn supporting_inputs_ac_3_an_empty_collection_leaves_the_output_unchanged() {
    crate::test_process::run_test(None, || {
        let mut empty = matrix();
        empty.supporting_inputs.clear();
        let page = super::render::page(&empty);
        let readme = super::render::readme_block(&empty);
        assert!(!page.contains("## Supporting inputs"), "{page}");
        assert!(!readme.contains("Supporting inputs"), "{readme}");
    })
}

#[test]
fn supporting_inputs_ac_3_a_relabelled_descriptor_changes_the_page_and_the_readme() {
    crate::test_process::run_test(None, || {
        let mut relabelled = matrix();
        relabelled.supporting_inputs[1].name = "Markup files".to_string();
        let page = super::render::page(&relabelled);
        let readme = super::render::readme_block(&relabelled);
        assert!(page.contains("Markup files"), "{page}");
        assert!(!page.contains("XAML markup |"), "{page}");
        assert!(readme.contains("Markup files (`.xaml`)"), "{readme}");
        assert!(!readme.contains("XAML markup"), "{readme}");
    })
}

// ---------------------------------------------------------------- AC 6

#[test]
fn supporting_inputs_ac_6_the_page_documents_schema_two_and_the_refusal() {
    crate::test_process::run_test(None, || {
        let page = super::render::page(&matrix());
        assert!(page.contains("## The data file"), "{page}");
        assert!(page.contains("`supporting_inputs`"), "{page}");
        assert!(page.contains("schema version 2 only"), "{page}");
        assert!(
            page.contains("independent of the release `version`"),
            "{page}"
        );
    })
}

#[test]
fn supporting_inputs_ac_6_the_readme_names_each_input_and_links_the_table() {
    crate::test_process::run_test(None, || {
        let readme = super::render::readme_block(&matrix());
        assert!(
            readme.contains(
                "[Supporting inputs](docs/reference/support-matrix.md#supporting-inputs)"
            ),
            "{readme}"
        );
        assert!(readme.contains("Angular templates (`.html`)"), "{readme}");
        assert!(readme.contains("XAML markup (`.xaml`)"), "{readme}");
        assert!(readme.contains("Resources (`.resw` `.resx`)"), "{readme}");
    })
}
