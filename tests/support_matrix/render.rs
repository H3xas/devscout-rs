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
    out.push_str("## Levels\n\nA level is a promise with a measurable entry bar.\n\n");
    out.push_str("| Level | Entry bar | Promise |\n| --- | --- | --- |\n");
    for level in matrix.levels() {
        out.push_str(&format!(
            "| **{}** | {} | {} |\n",
            level.name, level.bar, level.promise
        ));
    }
    out.push_str("\n## Legend\n\n| Mark | Status | Meaning |\n| --- | --- | --- |\n");
    for status in &matrix.legend.statuses {
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            status.mark, status.name, status.meaning
        ));
    }
    out.push_str("\nModifiers: ");
    out.push_str(
        &matrix
            .legend
            .modifiers
            .iter()
            .map(|modifier| format!("`{}`: {}", modifier.id, modifier.meaning))
            .collect::<Vec<_>>()
            .join("; "),
    );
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
            language.name, suffixes, level
        ));
    }
    for group in &matrix.groups {
        out.push_str(&format!("\n## {}\n\n", group.title));
        out.push_str("| Capability |");
        for language in matrix.languages() {
            out.push_str(&format!(" {} |", language.name));
        }
        out.push_str("\n| --- |");
        for _ in matrix.languages() {
            out.push_str(" --- |");
        }
        out.push('\n');
        for row in &group.rows {
            out.push_str(&format!("| {} |", row.capability));
            for language in matrix.languages() {
                let text = row
                    .cells
                    .get(&language.id)
                    .map(|cell| cell_text(matrix, cell))
                    .unwrap_or_default();
                out.push_str(&format!(" {text} |"));
            }
            out.push('\n');
        }
    }
    out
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
            language.name, suffixes, level
        ));
    }
    out.push_str("\nJavaScript query quality is not measured.\n\n");
    out.push_str(
        "TypeScript and JavaScript file-scope declarations, including a top-level IIFE body, are indexed. [How names resolve](docs/explanation/resolution.md#typescript-imports) states the binding rules.\n\n",
    );
    out.push_str(
        "[Compiler facts](docs/guides/compiler-facts.md) and [.NET targets](docs/reference/dotnet-targets.md) describe the optional C# enrichment and its coverage.\n",
    );
    out.push_str(
        "\n[Language support matrix](docs/reference/support-matrix.md) lists every capability, cell by cell, and names the test behind each claim.\n",
    );
    out
}

fn name_list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {}", rest.join(", "), last),
    }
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
