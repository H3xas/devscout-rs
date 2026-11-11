// The semantic half of the support-matrix reader: closed id sets, suffix
// uniqueness, cell and evidence shape, and the supporting-input descriptors
// that name an indexed input without a language level of its own. Its own
// sibling file because the parent sits under the flat size limit and every
// new rule would spend that headroom.

use std::collections::BTreeSet;

use super::{
    Cell, Evidence, Refusal, Row, SupportMatrix, SupportingInput, GROUP_IDS, LANGUAGE_IDS,
    LEVEL_IDS, MODIFIER_IDS, SCHEMA_VERSION, STATUS_IDS,
};

/// The characters a row id may hold, so the page anchor and every link to it
/// need no escape.
const ROW_ID_PATTERN: &str = "[a-z0-9-]+";

pub(super) fn validate(matrix: &SupportMatrix, name: &str) -> Result<(), Refusal> {
    check_header(matrix, name)?;
    check_set(
        matrix.levels.iter().map(|level| level.id.as_str()),
        &LEVEL_IDS,
        "level",
        name,
    )?;
    check_set(
        matrix
            .legend
            .statuses
            .iter()
            .map(|status| status.id.as_str()),
        &STATUS_IDS,
        "status",
        name,
    )?;
    check_set(
        matrix
            .legend
            .modifiers
            .iter()
            .map(|modifier| modifier.id.as_str()),
        &MODIFIER_IDS,
        "modifier",
        name,
    )?;
    check_set(
        matrix.languages.iter().map(|language| language.id.as_str()),
        &LANGUAGE_IDS,
        "language",
        name,
    )?;
    check_set(
        matrix.groups.iter().map(|group| group.id.as_str()),
        &GROUP_IDS,
        "group",
        name,
    )?;
    let language_suffixes = check_languages(matrix, name)?;
    check_groups(matrix, name)?;
    check_supporting_inputs(matrix, &language_suffixes, name)
}

fn check_header(matrix: &SupportMatrix, name: &str) -> Result<(), Refusal> {
    if matrix.schema_version != SCHEMA_VERSION {
        return Err(Refusal::new(
            name,
            format!("schema_version {} is not supported", matrix.schema_version),
        ));
    }
    if !number_parts(&matrix.version, 3) {
        return Err(Refusal::new(
            name,
            format!("version {:?} is not three numbers", matrix.version),
        ));
    }
    Ok(())
}

/// A closed id set: every id known, no id twice, and none missing.
fn check_set<'a>(
    ids: impl Iterator<Item = &'a str>,
    expected: &[&str],
    kind: &str,
    name: &str,
) -> Result<(), Refusal> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(Refusal::new(name, format!("duplicate {kind} {id:?}")));
        }
        if !expected.contains(&id) {
            return Err(Refusal::new(name, format!("unknown {kind} {id:?}")));
        }
    }
    for wanted in expected {
        if !seen.contains(wanted) {
            return Err(Refusal::new(name, format!("missing {kind} {wanted:?}")));
        }
    }
    Ok(())
}

/// The suffixes the language columns declare, so a supporting input cannot
/// claim one of them.
fn check_languages<'a>(
    matrix: &'a SupportMatrix,
    name: &str,
) -> Result<BTreeSet<&'a str>, Refusal> {
    let mut suffixes = BTreeSet::new();
    for language in &matrix.languages {
        if matrix.level(&language.level).is_none() {
            return Err(Refusal::new(
                name,
                format!(
                    "language {:?} names level {:?}, which is unknown",
                    language.id, language.level
                ),
            ));
        }
        if language.suffixes.is_empty() {
            return Err(Refusal::new(
                name,
                format!("language {:?} lists no suffix", language.id),
            ));
        }
        for suffix in &language.suffixes {
            if !suffix.starts_with('.') {
                return Err(Refusal::new(
                    name,
                    format!("language {:?} lists suffix {suffix:?}", language.id),
                ));
            }
            if !suffixes.insert(suffix.as_str()) {
                return Err(Refusal::new(
                    name,
                    format!("suffix {suffix:?} is listed twice"),
                ));
            }
        }
        check_optional_text(&language.catalogue, "catalogue", &language.id, name)?;
        check_optional_text(&language.flag, "flag", &language.id, name)?;
    }
    Ok(suffixes)
}

fn check_optional_text(
    value: &Option<String>,
    field: &str,
    owner: &str,
    name: &str,
) -> Result<(), Refusal> {
    if let Some(text) = value {
        if text.trim().is_empty() {
            return Err(Refusal::new(name, format!("{owner} has an empty {field}")));
        }
    }
    Ok(())
}

fn check_groups(matrix: &SupportMatrix, name: &str) -> Result<(), Refusal> {
    let mut rows = BTreeSet::new();
    for group in &matrix.groups {
        if group.rows.is_empty() {
            return Err(Refusal::new(
                name,
                format!("group {:?} lists no row", group.id),
            ));
        }
        for row in &group.rows {
            if !is_row_id(&row.id) {
                return Err(Refusal::new(
                    name,
                    format!("row id {:?} does not match {}", row.id, ROW_ID_PATTERN),
                ));
            }
            if !rows.insert(row.id.as_str()) {
                return Err(Refusal::new(name, format!("duplicate row {:?}", row.id)));
            }
            check_cells(matrix, row, name)?;
        }
    }
    Ok(())
}

/// A row id the page can use as an anchor and a link target as it stands.
fn is_row_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// One supporting-input descriptor: a stable id and label, exact suffixes no
/// language claims, the language the input is read in context of, and the
/// capability rows that carry its claim and evidence.
fn check_supporting_inputs(
    matrix: &SupportMatrix,
    language_suffixes: &BTreeSet<&str>,
    name: &str,
) -> Result<(), Refusal> {
    let mut ids = BTreeSet::new();
    let mut suffixes = BTreeSet::new();
    for input in matrix.supporting_inputs() {
        if input.id.trim().is_empty() {
            return Err(Refusal::new(name, "supporting input has a blank id"));
        }
        if !ids.insert(input.id.as_str()) {
            return Err(Refusal::new(
                name,
                format!("duplicate supporting input {:?}", input.id),
            ));
        }
        if input.name.trim().is_empty() {
            return Err(Refusal::new(
                name,
                format!("supporting input {:?} has a blank name", input.id),
            ));
        }
        check_input_suffixes(input, language_suffixes, &mut suffixes, name)?;
        check_input_language(matrix, input, name)?;
        check_input_capabilities(matrix, input, name)?;
    }
    Ok(())
}

fn check_input_suffixes<'a>(
    input: &'a SupportingInput,
    language_suffixes: &BTreeSet<&str>,
    suffixes: &mut BTreeSet<&'a str>,
    name: &str,
) -> Result<(), Refusal> {
    if input.suffixes.is_empty() {
        return Err(Refusal::new(
            name,
            format!("supporting input {:?} lists no suffix", input.id),
        ));
    }
    for suffix in &input.suffixes {
        if !is_input_suffix(suffix) {
            return Err(Refusal::new(
                name,
                format!(
                    "supporting input {:?} lists suffix {suffix:?}, which is not a dot and lowercase letters or digits",
                    input.id
                ),
            ));
        }
        if language_suffixes.contains(suffix.as_str()) {
            return Err(Refusal::new(
                name,
                format!(
                    "supporting input {:?} lists suffix {suffix:?}, which a language already lists",
                    input.id
                ),
            ));
        }
        if !suffixes.insert(suffix.as_str()) {
            return Err(Refusal::new(
                name,
                format!("suffix {suffix:?} is listed twice"),
            ));
        }
    }
    Ok(())
}

fn is_input_suffix(suffix: &str) -> bool {
    match suffix.strip_prefix('.') {
        Some(rest) => {
            !rest.is_empty()
                && rest
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        }
        None => false,
    }
}

fn check_input_language(
    matrix: &SupportMatrix,
    input: &SupportingInput,
    name: &str,
) -> Result<(), Refusal> {
    if matrix.language(&input.language).is_none() {
        return Err(Refusal::new(
            name,
            format!(
                "supporting input {:?} names language {:?}, which is unknown",
                input.id, input.language
            ),
        ));
    }
    Ok(())
}

fn check_input_capabilities(
    matrix: &SupportMatrix,
    input: &SupportingInput,
    name: &str,
) -> Result<(), Refusal> {
    if input.capabilities.is_empty() {
        return Err(Refusal::new(
            name,
            format!("supporting input {:?} names no capability", input.id),
        ));
    }
    let mut seen = BTreeSet::new();
    for capability in &input.capabilities {
        if capability.trim().is_empty() {
            return Err(Refusal::new(
                name,
                format!("supporting input {:?} names a blank capability", input.id),
            ));
        }
        if !seen.insert(capability.as_str()) {
            return Err(Refusal::new(
                name,
                format!(
                    "supporting input {:?} names capability {capability:?} twice",
                    input.id
                ),
            ));
        }
        let row = matrix.row(capability).ok_or_else(|| {
            Refusal::new(
                name,
                format!(
                    "supporting input {:?} names capability {capability:?}, which is unknown",
                    input.id
                ),
            )
        })?;
        check_capability_claims(row, capability, &input.language, input, name)?;
    }
    Ok(())
}

/// A descriptor's language is context for the claim, so the linked cell must
/// carry it: a cell that declares no support would let a descriptor advertise
/// an input nothing indexes.
fn check_capability_claims(
    row: &Row,
    capability: &str,
    language: &str,
    input: &SupportingInput,
    name: &str,
) -> Result<(), Refusal> {
    let status = row
        .cells
        .get(language)
        .map(|cell| cell.status.as_str())
        .unwrap_or("missing");
    if status != "supported" && status != "partial" {
        return Err(Refusal::new(
            name,
            format!(
                "supporting input {:?} names capability {capability:?}, whose {language:?} cell is {status:?}",
                input.id
            ),
        ));
    }
    Ok(())
}

fn check_cells(matrix: &SupportMatrix, row: &Row, name: &str) -> Result<(), Refusal> {
    let keys: BTreeSet<&str> = row.cells.keys().map(String::as_str).collect();
    for language in LANGUAGE_IDS {
        if !keys.contains(language) {
            return Err(Refusal::new(
                name,
                format!("row {:?} has no cell for {language:?}", row.id),
            ));
        }
    }
    for key in &keys {
        if !LANGUAGE_IDS.contains(key) {
            return Err(Refusal::new(
                name,
                format!(
                    "row {:?} has a cell for {key:?}, which is not a language",
                    row.id
                ),
            ));
        }
    }
    for (language, cell) in &row.cells {
        check_cell(matrix, row, language, cell, name)?;
    }
    Ok(())
}

fn check_cell(
    matrix: &SupportMatrix,
    row: &Row,
    language: &str,
    cell: &Cell,
    name: &str,
) -> Result<(), Refusal> {
    let owner = format!("{}/{}", row.id, language);
    if matrix.status(&cell.status).is_none() {
        return Err(Refusal::new(
            name,
            format!(
                "cell {owner} has status {:?}, which is unknown",
                cell.status
            ),
        ));
    }
    if let Some(modifiers) = &cell.modifiers {
        let mut seen = BTreeSet::new();
        for modifier in modifiers {
            if matrix.modifier(modifier).is_none() {
                return Err(Refusal::new(
                    name,
                    format!("cell {owner} has modifier {modifier:?}, which is unknown"),
                ));
            }
            if !seen.insert(modifier) {
                return Err(Refusal::new(
                    name,
                    format!("cell {owner} lists modifier {modifier:?} twice"),
                ));
            }
        }
    }
    if let Some(since) = &cell.since {
        if !number_parts(since, 2) {
            return Err(Refusal::new(
                name,
                format!("cell {owner} has since {since:?}, which is not two numbers"),
            ));
        }
    }
    if let Some(evidence) = &cell.evidence {
        for item in evidence {
            check_evidence(item, &owner, name)?;
        }
    }
    Ok(())
}

fn check_evidence(item: &Evidence, owner: &str, name: &str) -> Result<(), Refusal> {
    match (&item.test, &item.fixture) {
        (Some(test), None) if !test.trim().is_empty() => Ok(()),
        (None, Some(fixture)) if !fixture.trim().is_empty() => Ok(()),
        (Some(_), Some(_)) => Err(Refusal::new(
            name,
            format!("cell {owner} names both a test and a fixture in one evidence item"),
        )),
        _ => Err(Refusal::new(
            name,
            format!("cell {owner} has an evidence item with no test or fixture"),
        )),
    }
}

fn number_parts(text: &str, count: usize) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == count
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}
