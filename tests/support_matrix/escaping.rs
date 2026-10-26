//! Table-cell escaping and the row id rule, proven on each rendered table.

use devscout_rs::support_matrix::{self, Row, SupportMatrix};

use super::{data_text, matrix};

const HOSTILE: &str = "x|y\nz\rw";
const ESCAPED: &str = "x\\|y z w";

fn hostile() -> String {
    HOSTILE.to_string()
}

fn row_mut<'a>(matrix: &'a mut SupportMatrix, id: &str) -> &'a mut Row {
    for group in &mut matrix.groups {
        for row in &mut group.rows {
            if row.id == id {
                return row;
            }
        }
    }
    panic!("no row {id}");
}

/// The lines of one table: its header row and each row under it.
fn table_rows<'a>(text: &'a str, header: &str) -> Vec<&'a str> {
    text.lines()
        .skip_while(|line| !line.starts_with(header))
        .take_while(|line| line.starts_with('|'))
        .collect()
}

/// The pipe count of a row, with each escaped pipe removed first.
fn separators(row: &str) -> usize {
    row.replace("\\|", "").matches('|').count()
}

fn keeps_columns(rows: &[&str]) {
    assert!(rows.len() >= 3, "a header, a separator and a row: {rows:?}");
    let width = separators(rows[0]);
    for row in rows {
        assert_eq!(separators(row), width, "{row}");
    }
}

#[test]
fn matrix_escaping_ac_1_levels_table_keeps_its_columns() {
    let mut matrix = matrix();
    for level in &mut matrix.levels {
        level.name = hostile();
        level.bar = hostile();
        level.promise = hostile();
    }
    let page = super::render::page(&matrix);
    let rows = table_rows(&page, "| Level |");
    keeps_columns(&rows);
    for row in &rows[2..] {
        assert!(row.contains(ESCAPED), "{row}");
    }
}

#[test]
fn matrix_escaping_ac_1_legend_table_keeps_its_columns() {
    let mut matrix = matrix();
    for status in &mut matrix.legend.statuses {
        status.mark = hostile();
        status.name = hostile();
        status.meaning = hostile();
    }
    let page = super::render::page(&matrix);
    let rows = table_rows(&page, "| Mark |");
    keeps_columns(&rows);
    for row in &rows[2..] {
        assert!(row.contains(ESCAPED), "{row}");
    }
}

#[test]
fn matrix_escaping_ac_1_page_languages_table_keeps_its_columns() {
    let mut matrix = matrix();
    for level in &mut matrix.levels {
        level.name = hostile();
    }
    for language in &mut matrix.languages {
        language.name = hostile();
        language.suffixes = vec![hostile()];
    }
    let page = super::render::page(&matrix);
    let rows = table_rows(&page, "| Language |");
    keeps_columns(&rows);
    for row in &rows[2..] {
        assert!(row.contains(ESCAPED), "{row}");
    }
}

#[test]
fn matrix_escaping_ac_1_readme_languages_table_keeps_its_columns() {
    let mut matrix = matrix();
    for level in &mut matrix.levels {
        level.name = hostile();
    }
    for language in &mut matrix.languages {
        language.name = hostile();
        language.suffixes = vec![hostile()];
    }
    let readme = super::render::readme_block(&matrix);
    let rows = table_rows(&readme, "| Language |");
    keeps_columns(&rows);
    for row in &rows[2..] {
        assert!(row.contains(ESCAPED), "{row}");
    }
}

#[test]
fn matrix_escaping_ac_1_group_table_keeps_its_columns() {
    let mut matrix = matrix();
    for language in &mut matrix.languages {
        language.name = hostile();
    }
    for status in &mut matrix.legend.statuses {
        status.name = hostile();
    }
    matrix.groups[0].rows[0].id = "x|y".to_string();
    for row in &mut matrix.groups[0].rows {
        row.capability = hostile();
        for cell in row.cells.values_mut() {
            cell.note = Some(hostile());
        }
    }
    let page = super::render::page(&matrix);
    let rows = table_rows(&page, "| Capability |");
    keeps_columns(&rows);
    for row in &rows[2..] {
        assert!(row.contains(ESCAPED), "{row}");
    }
}

#[test]
fn matrix_escaping_ac_2_a_linked_label_is_escaped_once() {
    let mut matrix = matrix();
    let row_id = matrix.supporting_inputs[0].capabilities[0].clone();
    row_mut(&mut matrix, &row_id).capability = "a|b".to_string();

    let page = super::render::page(&matrix);
    let linked = page
        .lines()
        .find(|line| line.contains(&format!("](#row-{row_id})")))
        .expect("the supporting input row that links the capability");
    assert!(linked.contains("a\\|b"), "{linked}");
    assert!(!linked.contains("a\\\\|b"), "{linked}");

    let supporting = table_rows(&page, "| Input |");
    keeps_columns(&supporting);

    let group_header = page
        .lines()
        .find(|line| line.starts_with("| Capability |"))
        .expect("the group table header");
    let group_row = page
        .lines()
        .find(|line| line.contains(&format!("id=\"row-{row_id}\"")))
        .expect("the capability's group row");
    assert!(group_row.contains("a\\|b"), "{group_row}");
    assert_eq!(
        separators(group_row),
        separators(group_header),
        "{group_row}"
    );
}

#[test]
fn matrix_escaping_ac_3_a_line_break_stays_on_one_line() {
    let mut matrix = matrix();
    matrix.groups[0].title = "a\nb".to_string();
    matrix.legend.modifiers[0].id = "c\nd".to_string();
    matrix.legend.modifiers[0].meaning = "e\rf".to_string();
    matrix.languages[0].name = "g\nh".to_string();
    matrix.supporting_inputs[0].name = "i\rj".to_string();

    let page = super::render::page(&matrix);
    assert!(
        page.lines().any(|line| line == "## a b"),
        "the group heading kept its line break"
    );
    let modifiers = page
        .lines()
        .find(|line| line.starts_with("Modifiers: "))
        .expect("the Modifiers sentence");
    assert!(modifiers.contains("`c d`: e f"), "{modifiers}");
    assert!(modifiers.ends_with('.'), "{modifiers}");

    let readme = super::render::readme_block(&matrix);
    let indexes = readme
        .lines()
        .find(|line| line.starts_with("devscout indexes "))
        .expect("the language name list");
    assert!(indexes.contains("g h"), "{indexes}");
    let reads = readme
        .lines()
        .find(|line| line.starts_with("devscout also reads "))
        .expect("the supporting input name list");
    assert!(reads.contains("i j"), "{reads}");
}

#[test]
fn matrix_escaping_ac_4_a_row_id_outside_the_pattern_is_refused() {
    for id in ["", "Row", "a b", "a_b", "a|b", "a\"b", "caf\u{e9}"] {
        let mut value: serde_json::Value =
            serde_json::from_str(&data_text()).expect("the data file is JSON");
        value["groups"][0]["rows"][0]["id"] = serde_json::json!(id);
        let refusal = support_matrix::parse(
            "support-matrix.json",
            &serde_json::to_string(&value).expect("the mutated document serializes"),
        )
        .expect_err("a row id outside the pattern is refused");
        assert_eq!(refusal.file(), "support-matrix.json");
        assert_eq!(
            refusal.detail(),
            format!("row id {id:?} does not match [a-z0-9-]+"),
            "{id:?}"
        );
    }
}
