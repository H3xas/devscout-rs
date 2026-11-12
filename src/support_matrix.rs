//! The one fail-closed reader of the support-matrix data file.
//!
//! The data file is a contract that other tools read: the `init` census
//! labels, the generated reference page, the README block and the release
//! asset all derive from it. Every object refuses an unknown key, every
//! closed id set refuses a value it does not name, and a broken field is one
//! `Refusal` that names the file and the offending value. No caller fills a
//! default for a required field.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;

mod validate;

/// The data file, relative to the crate root, that every output reads.
pub const DATA_FILE: &str = "docs/reference/support-matrix.json";

/// The one contract version this reader accepts.
pub const SCHEMA_VERSION: u32 = 2;

const DATA: &str = include_str!("../docs/reference/support-matrix.json");

const LEVEL_IDS: [&str; 3] = ["stable", "preview", "experimental"];
const STATUS_IDS: [&str; 4] = ["supported", "partial", "not-supported", "n/a"];
const MODIFIER_IDS: [&str; 3] = ["candidate", "opt-in", "NEW"];
const LANGUAGE_IDS: [&str; 4] = ["csharp", "typescript", "javascript", "rust"];
const GROUP_IDS: [&str; 4] = ["query", "relationships", "inputs", "layers"];

/// Why the data file could not be read. One refusal names the file and the
/// offending value or field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    file: String,
    detail: String,
}

impl Refusal {
    fn new(file: &str, detail: impl Into<String>) -> Self {
        Self {
            file: file.to_string(),
            detail: detail.into(),
        }
    }

    /// The file the refusal names.
    pub fn file(&self) -> &str {
        &self.file
    }

    /// The offending value or field.
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.file, self.detail)
    }
}

impl std::error::Error for Refusal {}

/// One support level and the entry bar that decides it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Level {
    /// The closed id, `stable`, `preview` or `experimental`.
    pub id: String,
    /// The label the page, the README and the census print.
    pub name: String,
    /// The measurable entry bar.
    pub bar: String,
    /// The promise the level makes.
    pub promise: String,
}

/// The status and modifier meanings the page and the README print.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Legend {
    /// The four cell statuses.
    pub statuses: Vec<Status>,
    /// The three cell modifiers.
    pub modifiers: Vec<Modifier>,
}

/// One cell status.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    /// The closed id.
    pub id: String,
    /// The character the table prints.
    pub mark: String,
    /// The label the table prints.
    pub name: String,
    /// What the status means.
    pub meaning: String,
}

/// One cell modifier.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modifier {
    /// The closed id.
    pub id: String,
    /// What the modifier means.
    pub meaning: String,
}

/// One language column.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Language {
    /// The closed id.
    pub id: String,
    /// The label the page and the census print.
    pub name: String,
    /// The file suffixes the column covers.
    pub suffixes: Vec<String>,
    /// The declared level id.
    pub level: String,
    /// The construct catalogue page a Stable claim cites.
    #[serde(default)]
    pub catalogue: Option<String>,
    /// The benchmark result a Stable claim cites.
    #[serde(default)]
    pub precision: Option<Precision>,
    /// The flag an Experimental claim needs.
    #[serde(default)]
    pub flag: Option<String>,
}

/// The benchmark result a Stable claim cites.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Precision {
    /// The result file under `docs/benchmarks/results/`.
    pub result: String,
    /// The corpus id in `bench/corpus.lock`.
    pub corpus: String,
    /// The exact line fragment the result file holds.
    pub quote: String,
    /// The precision figure the quote holds.
    pub value: String,
}

/// One indexed input that carries no language level of its own: a template, a
/// markup file or a resource file, whose coverage lives in the capability
/// cells this descriptor links.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupportingInput {
    /// The stable id, unique in the file.
    pub id: String,
    /// The label the page, the README and the census print.
    pub name: String,
    /// The exact file suffixes the input covers.
    pub suffixes: Vec<String>,
    /// The language the input is read in context of, not a level claim.
    pub language: String,
    /// The capability rows that carry the claim and the evidence.
    pub capabilities: Vec<String>,
}

/// One group of capability rows.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    /// The closed id.
    pub id: String,
    /// The heading the page prints.
    pub title: String,
    /// The capability rows.
    pub rows: Vec<Row>,
}

/// One capability row, with one cell per language.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// The row id, unique in the file.
    pub id: String,
    /// The capability the row names.
    pub capability: String,
    /// One cell per language id.
    pub cells: BTreeMap<String, Cell>,
}

/// One language's answer for one capability.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cell {
    /// The status id.
    pub status: String,
    /// The modifier ids, in print order.
    #[serde(default)]
    pub modifiers: Option<Vec<String>>,
    /// The minor version that introduced the status.
    #[serde(default)]
    pub since: Option<String>,
    /// What the cell covers or leaves out.
    #[serde(default)]
    pub note: Option<String>,
    /// The tests or fixtures that back the claim.
    #[serde(default)]
    pub evidence: Option<Vec<Evidence>>,
}

/// One test or fixture that backs a cell.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// A `<path>::<function>` test, under `src/` or `tests/`.
    #[serde(default)]
    pub test: Option<String>,
    /// A directory under `fixtures/`.
    #[serde(default)]
    pub fixture: Option<String>,
}

/// The whole support matrix.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupportMatrix {
    /// The contract version, which is 2.
    pub schema_version: u32,
    /// The release version, which equals the crate version.
    pub version: String,
    /// The support levels.
    pub levels: Vec<Level>,
    /// The status and modifier meanings.
    pub legend: Legend,
    /// The language columns.
    pub languages: Vec<Language>,
    /// The indexed inputs that are not a language column.
    pub supporting_inputs: Vec<SupportingInput>,
    /// The capability groups.
    pub groups: Vec<Group>,
}

impl SupportMatrix {
    /// The language columns, in data order.
    pub fn languages(&self) -> &[Language] {
        &self.languages
    }

    /// The support levels, in data order.
    pub fn levels(&self) -> &[Level] {
        &self.levels
    }

    /// The level with this id.
    pub fn level(&self, id: &str) -> Option<&Level> {
        self.levels.iter().find(|level| level.id == id)
    }

    /// The language with this id.
    pub fn language(&self, id: &str) -> Option<&Language> {
        self.languages.iter().find(|language| language.id == id)
    }

    /// The language that indexes this file suffix.
    pub fn language_for_suffix(&self, suffix: &str) -> Option<&Language> {
        self.languages
            .iter()
            .find(|language| language.suffixes.iter().any(|known| known == suffix))
    }

    /// The supporting inputs, in data order.
    pub fn supporting_inputs(&self) -> &[SupportingInput] {
        &self.supporting_inputs
    }

    /// The supporting input that indexes this file suffix.
    pub fn supporting_input_for_suffix(&self, suffix: &str) -> Option<&SupportingInput> {
        self.supporting_inputs
            .iter()
            .find(|input| input.suffixes.iter().any(|known| known == suffix))
    }

    /// The status with this id.
    pub fn status(&self, id: &str) -> Option<&Status> {
        self.legend.statuses.iter().find(|status| status.id == id)
    }

    /// The modifier with this id.
    pub fn modifier(&self, id: &str) -> Option<&Modifier> {
        self.legend
            .modifiers
            .iter()
            .find(|modifier| modifier.id == id)
    }

    /// The group with this id.
    pub fn group(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|group| group.id == id)
    }

    /// The row with this id, in any group.
    pub fn row(&self, id: &str) -> Option<&Row> {
        self.groups
            .iter()
            .flat_map(|group| &group.rows)
            .find(|row| row.id == id)
    }
}

/// Parse and validate the data file. `name` is the file name the refusal
/// names.
pub fn parse(name: &str, text: &str) -> Result<SupportMatrix, Refusal> {
    let raw: Raw =
        serde_json::from_str(text).map_err(|error| Refusal::new(name, error.to_string()))?;
    let value = raw.into_json();
    // The version is checked before the typed read: data written for an older
    // contract lacks fields this one requires, and a missing-field message
    // would name the wrong cause.
    check_schema_version(&value, name)?;
    let matrix: SupportMatrix =
        serde_json::from_value(value).map_err(|error| Refusal::new(name, error.to_string()))?;
    validate::validate(&matrix, name)?;
    Ok(matrix)
}

/// Refuse a declared version other than the one this reader accepts. A
/// missing or non-numeric value is left to the typed read, which names the
/// field and its expected type.
fn check_schema_version(value: &serde_json::Value, name: &str) -> Result<(), Refusal> {
    if let Some(declared) = value.get("schema_version").and_then(|value| value.as_u64()) {
        if declared != u64::from(SCHEMA_VERSION) {
            return Err(Refusal::new(
                name,
                format!("schema_version {declared} is not supported"),
            ));
        }
    }
    Ok(())
}

/// Read and validate the data file at `path`.
pub fn load(path: &Path) -> Result<SupportMatrix, Refusal> {
    let name = path.display().to_string();
    let text =
        std::fs::read_to_string(path).map_err(|error| Refusal::new(&name, error.to_string()))?;
    parse(&name, &text)
}

/// Parse the data file embedded in the binary.
pub fn embedded() -> Result<SupportMatrix, Refusal> {
    parse(DATA_FILE, DATA)
}

/// A JSON value read with duplicate keys refused, before serde sees it.
enum Raw {
    Null,
    Bool(bool),
    Integer(i64),
    Unsigned(u64),
    Float(f64),
    Text(String),
    Array(Vec<Raw>),
    Object(Vec<(String, Raw)>),
}

impl Raw {
    fn into_json(self) -> serde_json::Value {
        match self {
            Raw::Null => serde_json::Value::Null,
            Raw::Bool(value) => serde_json::Value::Bool(value),
            Raw::Integer(value) => serde_json::Value::from(value),
            Raw::Unsigned(value) => serde_json::Value::from(value),
            Raw::Float(value) => serde_json::Value::from(value),
            Raw::Text(value) => serde_json::Value::String(value),
            Raw::Array(items) => {
                serde_json::Value::Array(items.into_iter().map(Raw::into_json).collect())
            }
            Raw::Object(entries) => {
                let mut map = serde_json::Map::new();
                for (key, value) in entries {
                    map.insert(key, value.into_json());
                }
                serde_json::Value::Object(map)
            }
        }
    }
}

impl<'de> Deserialize<'de> for Raw {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(RawVisitor)
    }
}

struct RawVisitor;

impl<'de> Visitor<'de> for RawVisitor {
    type Value = Raw;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Raw, E> {
        Ok(Raw::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Raw, E> {
        Ok(Raw::Integer(value))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Raw, E> {
        Ok(Raw::Unsigned(value))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Raw, E> {
        Ok(Raw::Float(value))
    }

    fn visit_str<E>(self, value: &str) -> Result<Raw, E> {
        Ok(Raw::Text(value.to_string()))
    }

    fn visit_string<E>(self, value: String) -> Result<Raw, E> {
        Ok(Raw::Text(value))
    }

    fn visit_unit<E>(self) -> Result<Raw, E> {
        Ok(Raw::Null)
    }

    fn visit_none<E>(self) -> Result<Raw, E> {
        Ok(Raw::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Raw, D::Error> {
        Deserialize::deserialize(deserializer)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Raw, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = sequence.next_element::<Raw>()? {
            items.push(item);
        }
        Ok(Raw::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Raw, A::Error> {
        let mut entries = Vec::new();
        let mut seen = BTreeSet::new();
        while let Some((key, value)) = map.next_entry::<String, Raw>()? {
            if !seen.insert(key.clone()) {
                return Err(de::Error::custom(format!("duplicate key {key:?}")));
            }
            entries.push((key, value));
        }
        Ok(Raw::Object(entries))
    }
}

#[cfg(test)]
#[path = "../tests/support_matrix/mutations.rs"]
mod mutations;

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> String {
        DATA.to_string()
    }

    #[test]
    fn embedded_data_parses() {
        let matrix = embedded().expect("the committed data file parses");
        assert_eq!(matrix.schema_version, SCHEMA_VERSION);
        assert_eq!(matrix.version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn an_unknown_key_is_refused_with_its_name() {
        let text = mutations::Defect::UnknownKey("version_extra").apply(&data());
        let refusal = parse("matrix.json", &text).expect_err("an unknown key is refused");
        assert!(refusal.to_string().contains("matrix.json"), "{refusal}");
        assert!(refusal.detail().contains("version_extra"), "{refusal}");
    }

    #[test]
    fn a_duplicate_key_is_refused_with_its_name() {
        let text = mutations::Defect::DuplicateVersion.apply(&data());
        let refusal = parse("matrix.json", &text).expect_err("a duplicate key is refused");
        assert!(refusal.detail().contains("duplicate key"), "{refusal}");
        assert!(refusal.detail().contains("version"), "{refusal}");
    }

    #[test]
    fn an_unknown_status_is_refused_with_its_value() {
        let text = mutations::Defect::UnknownStatus.apply(&data());
        let refusal = parse("matrix.json", &text).expect_err("an unknown status is refused");
        assert!(refusal.detail().contains("maybe"), "{refusal}");
    }

    #[test]
    fn an_unknown_level_is_refused_with_its_value() {
        let text = mutations::Defect::UnknownLevel.apply(&data());
        let refusal = parse("matrix.json", &text).expect_err("an unknown level is refused");
        assert!(refusal.detail().contains("beta"), "{refusal}");
    }

    #[test]
    fn a_missing_field_is_refused_with_its_name() {
        let text = mutations::Defect::MissingVersion.apply(&data());
        let refusal = parse("matrix.json", &text).expect_err("a missing field is refused");
        assert!(refusal.detail().contains("version"), "{refusal}");
    }

    fn parse_mutation(text: &str) -> Result<String, String> {
        parse("matrix.json", text)
            .map(|matrix| matrix.version)
            .map_err(|refusal| refusal.to_string())
    }

    #[test]
    fn support_matrix_mutation_ac_1_embedded_layouts() {
        mutations::verify_layouts(DATA, "embedded", mutations::LIBRARY_DEFECTS, parse_mutation);
    }

    #[test]
    fn support_matrix_mutation_ac_2_embedded_versions() {
        mutations::verify_versions(DATA, "embedded", mutations::LIBRARY_DEFECTS, parse_mutation);
    }

    #[test]
    fn unreadable_json_is_refused() {
        let refusal = parse("matrix.json", "{").expect_err("text that is not JSON is refused");
        assert!(refusal.file() == "matrix.json");
    }

    #[test]
    fn the_suffix_and_level_lookups_answer() {
        let matrix = embedded().expect("the committed data file parses");
        assert_eq!(
            matrix
                .language_for_suffix(".ts")
                .map(|language| language.id.as_str()),
            Some("typescript")
        );
        assert!(matrix.language_for_suffix(".md").is_none());
        assert_eq!(
            matrix.level("preview").map(|level| level.name.as_str()),
            Some("Preview")
        );
    }
}
