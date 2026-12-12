//! The page and README block, rendered from the one data file.

use devscout_rs::support_matrix::{Cell, SupportMatrix};

/// The line that opens the README block.
pub const BEGIN: &str = "<!-- support-matrix:begin -->";
/// The line that closes the README block.
pub const END: &str = "<!-- support-matrix:end -->";
/// The command the drift message names.
pub const REGENERATE: &str = "BLESS=1 cargo test --test support_matrix";

/// The committed reference page.
pub fn page(matrix: &SupportMatrix) -> String {
    let mut out = String::new();
    out.push_str("# Language support matrix\n\n");
    out.push_str(&format!(
        "Generated for devscout {} from `support-matrix.json` by `tests/support_matrix.rs`. Regenerate with `{}`.\n\n",
        matrix.version, REGENERATE
    ));
    out.push_str(
        "What devscout does for each language, as of this release. Every cell with a status other than Not supported names the test or fixture that proves it, and `cargo test` fails when a claim outruns its evidence. The machine-readable copy of this page is `support-matrix.json`, attached to each GitHub release.\n\n",
    );
    out.push_str(&data_file_section());
    out.push_str("## Levels\n\nA level is a promise with a measurable entry bar.\n\n");
    out.push_str("| Level | Entry bar | Promise |\n| --- | --- | --- |\n");
    for level in matrix.levels() {
        out.push_str(&format!(
            "| **{}** | {} | {} |\n",
            table_cell(&level.name),
            table_cell(&level.bar),
            table_cell(&level.promise)
        ));
    }
    out.push_str("\n## Legend\n\n| Mark | Status | Meaning |\n| --- | --- | --- |\n");
    for status in &matrix.legend.statuses {
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            table_cell(&status.mark),
            table_cell(&status.name),
            table_cell(&status.meaning)
        ));
    }
    out.push_str("\nModifiers: ");
    out.push_str(&one_line(
        &matrix
            .legend
            .modifiers
            .iter()
            .map(|modifier| format!("`{}`: {}", modifier.id, modifier.meaning))
            .collect::<Vec<_>>()
            .join("; "),
    ));
    out.push_str(".\n\n## Languages\n\n| Language | Suffixes | Level |\n| --- | --- | --- |\n");
    for language in matrix.languages() {
        let level = matrix
            .level(&language.level)
            .map(|level| level.name.as_str())
            .unwrap_or(language.level.as_str());
        let suffixes = language
            .suffixes
            .iter()
            .map(|suffix| format!("`{suffix}`"))
            .collect::<Vec<_>>()
            .join(" ");
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            table_cell(&language.name),
            table_cell(&suffixes),
            table_cell(level)
        ));
    }
    out.push_str(&supporting_section(matrix));
    for group in &matrix.groups {
        out.push_str(&format!("\n## {}\n\n", one_line(&group.title)));
        out.push_str("| Capability |");
        for language in matrix.languages() {
            out.push_str(&format!(" {} |", table_cell(&language.name)));
        }
        out.push_str("\n| --- |");
        for _ in matrix.languages() {
            out.push_str(" --- |");
        }
        out.push('\n');
        for row in &group.rows {
            out.push_str(&format!(
                "| {} |",
                table_cell(&format!(
                    "<a id=\"{}\"></a>{}",
                    row_anchor(&row.id),
                    row.capability
                ))
            ));
            for language in matrix.languages() {
                let text = row
                    .cells
                    .get(&language.id)
                    .map(|cell| cell_text(matrix, cell))
                    .unwrap_or_default();
                out.push_str(&format!(" {} |", table_cell(&text)));
            }
            out.push('\n');
        }
    }
    out
}

/// The anchor a supporting input links to for one capability row.
pub fn row_anchor(row: &str) -> String {
    format!("row-{row}")
}

/// The data-file contract: what the schema version means, what it is
/// independent of, and which version this reader accepts.
fn data_file_section() -> String {
    let mut out = String::from("## The data file\n\n");
    out.push_str(
        "`schema_version` names the shape of `support-matrix.json`. It is independent of the release `version` beside it. This release writes schema version 2, which adds the required `supporting_inputs` collection.\n\n",
    );
    out.push_str(
        "The reader accepts schema version 2 only. It refuses any other version and never infers a missing field. A consumer that read version 1 must accept version 2 and the new collection before it selects this release. A file published with an earlier release keeps its own version and shape.\n\n",
    );
    out
}

/// The indexed inputs that carry no language level of their own, each linked
/// to the capability rows that hold its claim and its limit.
fn supporting_section(matrix: &SupportMatrix) -> String {
    if matrix.supporting_inputs().is_empty() {
        return String::new();
    }
    let mut out = String::from("\n## Supporting inputs\n\n");
    out.push_str(
        "devscout reads these formats beside the language columns. A counted file states that devscout processes the format. It does not state that the file reaches a component or contributes an edge.\n\n",
    );
    out.push_str("| Input | Suffixes | Language context | Capability and limit |\n");
    out.push_str("| --- | --- | --- | --- |\n");
    for input in matrix.supporting_inputs() {
        let suffixes = input
            .suffixes
            .iter()
            .map(|suffix| format!("`{suffix}`"))
            .collect::<Vec<_>>()
            .join(" ");
        let language = matrix
            .language(&input.language)
            .map(|language| language.name.as_str())
            .unwrap_or(input.language.as_str());
        let claims = input
            .capabilities
            .iter()
            .map(|id| capability_link(matrix, id, &input.language))
            .collect::<Vec<_>>()
            .join("; ");
        out.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            table_cell(&input.name),
            table_cell(&suffixes),
            table_cell(language),
            table_cell(&claims)
        ));
    }
    out
}

/// One rendered value inside a table row: a pipe or a line break in the data
/// cannot split the row.
fn table_cell(text: &str) -> String {
    one_line(&text.replace('|', "\\|"))
}

/// A line break in the data cannot start a new line outside a table.
fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

/// One capability row linked by its anchor, with the linked cell's own status,
/// version and limit. A row the file does not hold renders as its bare id: the
/// reader refuses such a reference before this runs.
fn capability_link(matrix: &SupportMatrix, id: &str, language: &str) -> String {
    match matrix.row(id) {
        Some(row) => {
            let claim = row
                .cells
                .get(language)
                .map(|cell| cell_text(matrix, cell))
                .unwrap_or_default();
            format!("[{}](#{}): {claim}", row.capability, row_anchor(id))
        }
        None => format!("`{id}`"),
    }
}

fn cell_text(matrix: &SupportMatrix, cell: &Cell) -> String {
    let mut parts = Vec::new();
    match matrix.status(&cell.status) {
        Some(status) => parts.push(format!("{} {}", status.mark, status.name)),
        None => parts.push(cell.status.clone()),
    }
    for modifier in cell.modifiers.as_deref().unwrap_or(&[]) {
        parts.push(format!("`{modifier}`"));
    }
    if let Some(since) = &cell.since {
        parts.push(format!("since {since}"));
    }
    if let Some(note) = &cell.note {
        parts.push(format!("({note})"));
    }
    parts.join(" ")
}

/// The compact README block that replaces the language-support paragraphs.
pub fn readme_block(matrix: &SupportMatrix) -> String {
    let names: Vec<&str> = matrix
        .languages()
        .iter()
        .map(|language| language.name.as_str())
        .collect();
    let mut out = format!(
        "devscout indexes {}. Each language is at one level, and a measurable entry bar decides that level:\n\n",
        name_list(&names)
    );
    out.push_str("| Language | Suffixes | Level |\n| --- | --- | --- |\n");
    for language in matrix.languages() {
        let level = matrix
            .level(&language.level)
            .map(|level| level.name.as_str())
            .unwrap_or(language.level.as_str());
        let suffixes = language
            .suffixes
            .iter()
            .map(|suffix| format!("`{suffix}`"))
            .collect::<Vec<_>>()
            .join(" ");
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            table_cell(&language.name),
            table_cell(&suffixes),
            table_cell(level)
        ));
    }
    out.push_str("\nJavaScript query quality is not measured.\n\n");
    if !matrix.supporting_inputs().is_empty() {
        out.push_str(&supporting_summary(matrix));
    }
    out.push_str(
        "TypeScript and JavaScript file-scope declarations, including a top-level IIFE body and nested function/component declarations, are indexed. [How names resolve](docs/explanation/resolution.md#typescript-imports) states the binding rules.\n\n",
    );
    out.push_str(
        "[Compiler facts](docs/guides/compiler-facts.md) and [.NET targets](docs/reference/dotnet-targets.md) describe the optional C# enrichment and its coverage.\n",
    );
    out.push_str(
        "\n[Language support matrix](docs/reference/support-matrix.md) lists every capability, cell by cell, and names the test behind each claim.\n",
    );
    out
}

/// The README sentence that names each supporting input with its suffixes and
/// links to the full table.
fn supporting_summary(matrix: &SupportMatrix) -> String {
    let names: Vec<String> = matrix
        .supporting_inputs()
        .iter()
        .map(|input| {
            let suffixes = input
                .suffixes
                .iter()
                .map(|suffix| format!("`{suffix}`"))
                .collect::<Vec<_>>()
                .join(" ");
            format!("{} ({suffixes})", input.name)
        })
        .collect();
    let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
    format!(
        "devscout also reads {} beside these columns. [Supporting inputs](docs/reference/support-matrix.md#supporting-inputs) names the capability and the limit behind each.\n\n",
        name_list(&borrowed)
    )
}

fn name_list(names: &[&str]) -> String {
    let joined = match names {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {}", rest.join(", "), last),
    };
    one_line(&joined)
}

/// Replace the lines between the two markers with `block`. A missing marker is
/// an error that names the marker.
pub fn splice_readme(original: &str, block: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut seen_begin = false;
    let mut seen_end = false;
    let mut inside = false;
    for line in original.lines() {
        if line == BEGIN {
            out.push_str(line);
            out.push('\n');
            out.push_str(block);
            if !block.ends_with('\n') {
                out.push('\n');
            }
            seen_begin = true;
            inside = true;
            continue;
        }
        if line == END {
            out.push_str(line);
            out.push('\n');
            seen_end = true;
            inside = false;
            continue;
        }
        if inside {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !seen_begin {
        return Err(format!("README.md does not carry the `{BEGIN}` marker"));
    }
    if !seen_end {
        return Err(format!("README.md does not carry the `{END}` marker"));
    }
    Ok(out)
}
