use serde_json::{json, Value};

fn assert_changed(before: &str, after: String, context: &str) -> String {
    assert!(
        before != after,
        "mutation precondition failed ({context}): unchanged text"
    );
    after
}

fn checked_replace(seed: &str, anchor: &str, replacement: &str) -> String {
    assert!(
        !anchor.is_empty() && seed.contains(anchor),
        "mutation precondition failed: missing text anchor {anchor:?}"
    );
    assert_changed(seed, seed.replacen(anchor, replacement, 1), anchor)
}

fn seed_value(seed: &str) -> Value {
    let value: Value =
        serde_json::from_str(seed).expect("mutation precondition failed: seed must be valid JSON");
    assert!(
        value.is_object(),
        "mutation precondition failed: seed must be an object"
    );
    value
}

fn mutate_json(seed: &str, mutate: impl FnOnce(&mut Value)) -> String {
    let mut value = seed_value(seed);
    let before = value.clone();
    mutate(&mut value);
    assert!(
        before != value,
        "mutation precondition failed: unchanged JSON value"
    );
    assert_changed(
        &serde_json::to_string(&before).unwrap(),
        serde_json::to_string(&value).unwrap(),
        "JSON edit",
    )
}

fn replace_value(value: &mut Value, replacement: Value) {
    assert_eq!(
        std::mem::discriminant(value),
        std::mem::discriminant(&replacement),
        "mutation precondition failed: wrong target type"
    );
    assert_ne!(
        *value, replacement,
        "mutation precondition failed: unchanged target"
    );
    *value = replacement;
}

fn named<'a>(value: &'a mut Value, collection: &str, id: &str) -> &'a mut Value {
    value
        .get_mut(collection)
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        })
        .unwrap_or_else(|| panic!("mutation precondition failed: missing {collection}/{id}"))
}

fn field<'a>(value: &'a mut Value, name: &str) -> &'a mut Value {
    value
        .get_mut(name)
        .unwrap_or_else(|| panic!("mutation precondition failed: missing field {name}"))
}

fn cell<'a>(value: &'a mut Value, group: &str, row: &str) -> &'a mut Value {
    let group = named(value, "groups", group);
    let row = named(group, "rows", row);
    field(field(row, "cells"), "csharp")
}

#[derive(Clone, Copy, Debug)]
pub enum Defect {
    UnknownKey(&'static str),
    MissingVersion,
    DuplicateVersion,
    UnknownStatus,
    UnknownLevel,
    UnknownModifier,
    DuplicateInputId,
}

impl Defect {
    pub fn apply(self, seed: &str) -> String {
        match self {
            Self::DuplicateVersion => {
                let value = seed_value(seed);
                assert!(
                    value.get("version").is_some_and(Value::is_string),
                    "mutation precondition failed: missing string version"
                );
                let normalized = serde_json::to_string(&value).unwrap();
                checked_replace(
                    &normalized,
                    "\"version\":",
                    "\"version\":\"0.0.0\",\"version\":",
                )
            }
            Self::DuplicateInputId => {
                let mut value = seed_value(seed);
                let descriptor =
                    serde_json::to_string(named(&mut value, "supporting_inputs", "xaml-markup"))
                        .unwrap();
                let duplicate =
                    checked_replace(&descriptor, "\"id\":", "\"id\":\"xaml-markup\",\"id\":");
                let normalized = serde_json::to_string(&value).unwrap();
                checked_replace(&normalized, &descriptor, &duplicate)
            }
            _ => mutate_json(seed, |value| match self {
                Self::UnknownKey(key) => {
                    let previous = value
                        .as_object_mut()
                        .unwrap()
                        .insert(key.to_string(), json!(1));
                    assert!(
                        previous.is_none(),
                        "mutation precondition failed: key {key} already exists"
                    );
                }
                Self::MissingVersion => {
                    assert!(
                        value.as_object_mut().unwrap().remove("version").is_some(),
                        "mutation precondition failed: missing version target"
                    );
                }
                Self::UnknownStatus => replace_value(
                    field(cell(value, "query", "find"), "status"),
                    json!("maybe"),
                ),
                Self::UnknownLevel => replace_value(
                    field(named(value, "languages", "csharp"), "level"),
                    json!("beta"),
                ),
                Self::UnknownModifier => replace_value(
                    field(cell(value, "relationships", "bus-hop"), "modifiers"),
                    json!(["beta"]),
                ),
                Self::DuplicateVersion | Self::DuplicateInputId => unreachable!(),
            }),
        }
    }

    fn reason(self) -> &'static str {
        match self {
            Self::UnknownKey(key) => key,
            Self::MissingVersion => "version",
            Self::DuplicateVersion | Self::DuplicateInputId => "duplicate key",
            Self::UnknownStatus => "maybe",
            Self::UnknownLevel | Self::UnknownModifier => "beta",
        }
    }
}

pub const LIBRARY_DEFECTS: &[Defect] = &[
    Defect::UnknownKey("version_extra"),
    Defect::MissingVersion,
    Defect::DuplicateVersion,
    Defect::UnknownStatus,
    Defect::UnknownLevel,
];

pub fn disk_defects() -> Vec<Defect> {
    let mut cases = LIBRARY_DEFECTS.to_vec();
    cases[0] = Defect::UnknownKey("extra");
    cases.extend([Defect::UnknownModifier, Defect::DuplicateInputId]);
    cases
}

pub fn verify_versions(
    seed: &str,
    source: &str,
    defects: &[Defect],
    parse: impl Fn(&str) -> Result<String, String>,
) {
    for version in ["0.11.0", "0.10.1", "0.9.0"] {
        let mut value: Value = serde_json::from_str(seed).unwrap();
        value["version"] = json!(version);
        let baseline = serde_json::to_string_pretty(&value).unwrap();
        assert_eq!(
            parse(&baseline),
            Ok(version.to_string()),
            "{source}/{version}"
        );
        verify_defects(&baseline, &format!("{source}/{version}"), defects, &parse);
    }
}

pub fn verify_layouts(
    seed: &str,
    source: &str,
    defects: &[Defect],
    parse: impl Fn(&str) -> Result<String, String>,
) {
    let mut value: Value = serde_json::from_str(seed).unwrap();
    let version = value.as_object_mut().unwrap().remove("version").unwrap();
    for pretty in [false, true] {
        let body = if pretty {
            serde_json::to_string_pretty(&value).unwrap()
        } else {
            serde_json::to_string(&value).unwrap()
        };
        let version = serde_json::to_string(&version).unwrap();
        for last in [false, true] {
            let baseline = if last {
                format!("{}, \"version\": {version}}}", body.trim_end_matches('}'))
            } else {
                format!("{{\"version\": {version}, {}", body.trim_start_matches('{'))
            };
            let label = format!("{source}/pretty={pretty}/version-last={last}");
            assert!(parse(&baseline).is_ok(), "{label}: invalid baseline");
            verify_defects(&baseline, &label, defects, &parse);
        }
    }
}

fn verify_defects(
    baseline: &str,
    context: &str,
    defects: &[Defect],
    parse: &impl Fn(&str) -> Result<String, String>,
) {
    for defect in defects {
        let changed = std::panic::catch_unwind(|| defect.apply(baseline))
            .unwrap_or_else(|_| panic!("{context}/{defect:?}: fixture construction failed"));
        assert!(
            changed != baseline,
            "{context}/{defect:?}: unchanged fixture"
        );
        let refusal = match parse(&changed) {
            Err(refusal) => refusal,
            Ok(version) => panic!("{context}/{defect:?}: expected refusal, got version {version}"),
        };
        assert!(
            refusal.contains(defect.reason()),
            "{context}/{defect:?}: {refusal}"
        );
        if matches!(defect, Defect::DuplicateVersion) {
            assert!(
                refusal.contains("version"),
                "{context}/{defect:?}: {refusal}"
            );
        }
        if matches!(defect, Defect::DuplicateInputId) {
            assert!(refusal.contains("id"), "{context}/{defect:?}: {refusal}");
        }
    }
}

#[test]
fn support_matrix_mutation_ac_3_missing_text_anchor_fails_construction() {
    crate::test_process::run_test(None, || {
        precondition_failure(|| {
            checked_replace("{}", "version", "extra");
        });
    })
}

#[test]
fn support_matrix_mutation_ac_3_identical_replacement_fails_construction() {
    crate::test_process::run_test(None, || {
        precondition_failure(|| {
            checked_replace("version", "version", "version");
        });
    })
}

#[test]
fn support_matrix_mutation_ac_3_empty_anchor_fails_construction() {
    crate::test_process::run_test(None, || {
        precondition_failure(|| {
            checked_replace("{}", "", "extra");
        });
    })
}

#[test]
fn support_matrix_mutation_ac_3_unchanged_json_fails_despite_whitespace() {
    crate::test_process::run_test(None, || {
        precondition_failure(|| {
            mutate_json("{ \"version\" : \"0.11.0\" }", |_| {});
        });
    })
}

#[test]
fn support_matrix_mutation_ac_3_unchanged_field_fails_construction() {
    crate::test_process::run_test(None, || {
        precondition_failure(|| {
            replace_value(&mut json!("beta"), json!("beta"));
        });
    })
}

#[test]
fn support_matrix_mutation_ac_3_malformed_and_wrongly_shaped_seeds_fail_construction() {
    crate::test_process::run_test(None, || {
        for seed in ["{", "[]", "null", "1", "\"matrix\""] {
            for defect in disk_defects() {
                precondition_failure(|| {
                    defect.apply(seed);
                });
            }
        }
    })
}

#[test]
fn support_matrix_mutation_ac_3_absent_structural_targets_fail_construction() {
    crate::test_process::run_test(None, || {
        for defect in disk_defects() {
            let seed = if matches!(defect, Defect::UnknownKey(_)) {
                "{\"extra\":1}"
            } else {
                "{}"
            };
            precondition_failure(|| {
                defect.apply(seed);
            });
        }
    })
}

#[test]
fn support_matrix_mutation_ac_3_wrong_target_shapes_fail_construction() {
    crate::test_process::run_test(None, || {
        for (defect, seed) in [
            (
                Defect::UnknownLevel,
                json!({"languages": [{"id": "csharp", "level": false}]}),
            ),
            (
                Defect::UnknownStatus,
                json!({"groups": [{"id": "query", "rows": [{"id": "find", "cells": {"csharp": {"status": 1}}}]}]}),
            ),
            (
                Defect::UnknownModifier,
                json!({"groups": [{"id": "relationships", "rows": [{"id": "bus-hop", "cells": {"csharp": {"modifiers": "candidate"}}}]}]}),
            ),
            (
                Defect::DuplicateInputId,
                json!({"supporting_inputs": [[], null, 1]}),
            ),
            (Defect::DuplicateVersion, json!({"version": 11})),
        ] {
            precondition_failure(|| {
                defect.apply(&seed.to_string());
            });
        }
    })
}

#[test]
fn support_matrix_mutation_ac_3_duplicate_id_targets_the_descriptor() {
    crate::test_process::run_test(None, || {
        let seed = json!({
            "groups": [{ "id": "xaml-markup" }],
            "supporting_inputs": [{ "id": "xaml-markup", "name": "Markup" }],
        })
        .to_string();
        let changed = Defect::DuplicateInputId.apply(&seed);
        assert!(
            changed.contains("\"groups\":[{\"id\":\"xaml-markup\"}]"),
            "{changed}"
        );
        assert!(
            changed
                .contains("\"supporting_inputs\":[{\"id\":\"xaml-markup\",\"id\":\"xaml-markup\""),
            "{changed}"
        );
    })
}

fn precondition_failure(mutate: impl FnOnce() + std::panic::UnwindSafe) {
    let failure = std::panic::catch_unwind(mutate).expect_err("fixture construction must fail");
    let message = failure
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| failure.downcast_ref::<&str>().copied())
        .expect("the panic has a diagnostic");
    assert!(
        message.contains("mutation precondition failed"),
        "{message}"
    );
}
