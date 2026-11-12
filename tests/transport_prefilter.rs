//! Whole-identifier admission and attribute facts across a cache generation change.

#[path = "fact_export_support/mod.rs"]
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use support::Fixture;

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/transport-prefilter")
}

#[test]
fn transport_prefilter_ac_2_attribute_forms_export_the_message_entity_name() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::build_from(&source(), "transport-prefilter");
        let facts = support::family_lines(&fixture.lines(), "transport-address");
        assert_eq!(facts.len(), 3, "each file exports exactly one fact");
        for (file, value, message) in [
            ("Short.cs", "parcel-short", "Parcels.ShortParcel"),
            ("Long.cs", "parcel-long", "Parcels.LongParcel"),
            (
                "Qualified.cs",
                "parcel-qualified",
                "Parcels.QualifiedParcel",
            ),
        ] {
            let found: Vec<&Value> = facts.iter().filter(|fact| fact["file"] == file).collect();
            assert_eq!(found.len(), 1, "{file}: {found:#?}");
            assert_eq!(found[0]["kind"], "entity-name");
            assert_eq!(found[0]["address"]["value"], value);
            let types = found[0]["types"].as_array().unwrap();
            assert_eq!(types.len(), 1);
            assert_eq!(types[0]["role"], "message");
            assert_eq!(types[0]["type"], message.rsplit('.').next().unwrap());
            assert_eq!(types[0]["resolved"], message);
        }
    })
}

#[test]
fn transport_prefilter_ac_5_prior_generation_does_not_reuse_a_missing_short_attribute() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::build_from(&source(), "transport-prefilter-cold");
        let before = fixture.lines();
        let graph = fixture.state_dir().join("graph");
        let current = graph.join("fragments-v65.json");
        let current_index = graph.join("fragments-index-v65.json");
        let prior = graph.join("fragments-v61.json");
        let prior_index = graph.join("fragments-index-v61.json");
        let mut cache: Value = serde_json::from_slice(&fs::read(&current).unwrap()).unwrap();
        let entry = &mut cache["entries"]["Short.cs"]["fragment"]["transport"];
        assert!(!entry.as_array().unwrap().is_empty());
        *entry = serde_json::json!([]);
        fs::write(&prior, serde_json::to_vec(&cache).unwrap()).unwrap();
        fs::copy(&current_index, &prior_index).unwrap();
        fs::remove_file(&current).unwrap();
        fs::remove_file(&current_index).unwrap();

        fixture.map();

        assert!(current.exists());
        assert!(current_index.exists());
        assert!(!prior.exists());
        assert!(!prior_index.exists());
        assert_eq!(before[1..], fixture.lines()[1..]);
        assert!(!fixture.fragments()["Short.cs"]["fragment"]["transport"]
            .as_array()
            .unwrap()
            .is_empty());
    })
}

mod test_process;
