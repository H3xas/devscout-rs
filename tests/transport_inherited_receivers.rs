//! Acceptance tests for the transport facts a receiver declared in another
//! file gives: in another part of the same partial type, in a repository base
//! class, or in the base of the enclosing type of a nested type.

#[path = "fact_export_support/mod.rs"]
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use support::Fixture;

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/transport-inherited-receivers")
}

/// One fixture source file, read from the tree the map copies.
fn fixture_source(relative: &str) -> String {
    fs::read_to_string(source().join(relative)).expect("read the fixture source")
}

fn new_fixture() -> Fixture {
    Fixture::build_from(&source(), "transport-inherited")
}

fn facts(fixture: &Fixture) -> Vec<Value> {
    fixture.graph()["transport"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// The one fact of `kind` at `value` in `file`.
fn fact<'f>(facts: &'f [Value], file: &str, kind: &str, value: &str) -> &'f Value {
    let found: Vec<&Value> = facts
        .iter()
        .filter(|f| f["file"] == file && f["kind"] == kind && f["address"]["value"] == value)
        .collect();
    assert_eq!(
        found.len(),
        1,
        "expected one {kind} fact for {value} in {file}, found {found:#?}"
    );
    found[0]
}

fn facts_in<'f>(facts: &'f [Value], file: &str) -> Vec<&'f Value> {
    facts.iter().filter(|f| f["file"] == file).collect()
}

/// The fact without the two keys a twin is allowed to differ in.
fn without_place(fact: &Value) -> Value {
    let mut copy = fact.clone();
    if let Some(map) = copy.as_object_mut() {
        map.remove("file");
        map.remove("line");
    }
    copy
}

fn assert_same_as_twin(facts: &[Value], case: (&str, &str, &str), twin: (&str, &str, &str)) {
    let (case_file, kind, value) = case;
    let found = fact(facts, case_file, kind, value);
    let twin_fact = fact(facts, twin.0, twin.1, twin.2);
    assert_eq!(
        without_place(found),
        without_place(twin_fact),
        "{case_file} and its twin disagree"
    );
}

#[test]
fn inherited_receivers_ac_1_another_part_gives_the_same_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let twins = "src/Twins/RelayTwins.cs";
        let cases = [
            ("src/Alpha/Relay.Bare.cs", "send-address", "relay-bare"),
            (
                "src/Alpha/Relay.Property.cs",
                "send-address",
                "relay-property",
            ),
            ("src/Alpha/Relay.Nested.cs", "send-address", "relay-nested"),
            ("src/Alpha/Relay.Lambda.cs", "entity-name", "orders-lambda"),
        ];
        for (file, kind, value) in cases {
            assert_same_as_twin(&facts, (file, kind, value), (twins, kind, value));
        }
    })
}

#[test]
fn inherited_receivers_ac_2_a_repository_base_gives_the_same_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let twins = "src/Beta/VesselTwins.cs";
        let cases = [
            ("src/Beta/Vessel.cs", "send-address", "vessel-bare"),
            ("src/Beta/Vessel.cs", "send-address", "vessel-base"),
            ("src/Beta/Vessel.cs", "send-address", "vessel-engine"),
            ("src/Beta/Carrier.cs", "send-address", "vessel-bay"),
            ("src/Beta/Docked.cs", "send-address", "vessel-docked"),
        ];
        for (file, kind, value) in cases {
            assert_same_as_twin(&facts, (file, kind, value), (twins, kind, value));
        }
    })
}

#[test]
fn inherited_receiver_fixtures_ac_1_consumer_files_hold_no_catalogue_text() {
    crate::test_process::run_test(None, || {
        let carrier = fixture_source("src/Beta/Carrier.cs");
        let docked = fixture_source("src/Beta/Docked.cs");
        let carrier_base = fixture_source("src/Beta/CarrierBase.cs");
        let docked_base = fixture_source("src/Beta/DockedBase.cs");
        assert!(
            !carrier.contains("MassTransit"),
            "the Carrier consumer must not import or name the catalogue namespace"
        );
        assert!(
            !docked.contains("MassTransit"),
            "the Docked consumer must not import or name the catalogue namespace"
        );
        assert!(
            !carrier.contains("class Carrier<") && !docked.contains("class DockedBase"),
            "each base declaration must live outside the file the map walks"
        );
        assert!(
            carrier.contains("class ParcelRelay") && carrier.contains("queue:vessel-bay"),
            "the Carrier consumer keeps its call in the file the map walks"
        );
        assert!(
            docked.contains("class Docked") && docked.contains("queue:vessel-docked"),
            "the Docked consumer keeps its call in the file the map walks"
        );
        assert!(
            carrier_base.contains("using MassTransit;")
                && carrier_base.contains("ISendEndpointProvider")
                && !carrier_base.contains("MassTransit.ISendEndpointProvider")
                && carrier_base.contains("class Carrier<"),
            "the generic base declares an unqualified member in its own file"
        );
        assert!(
            docked_base.contains("using MassTransit;")
                && docked_base.contains("ISendEndpointProvider")
                && !docked_base.contains("MassTransit.ISendEndpointProvider")
                && docked_base.contains("class DockedBase"),
            "the import-context base declares an unqualified member in its own file"
        );
    })
}

#[test]
fn inherited_receiver_fixtures_ac_2_carrier_importing_base_gives_the_same_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let twins = "src/Beta/VesselTwins.cs";
        assert_same_as_twin(
            &facts,
            ("src/Beta/Carrier.cs", "send-address", "vessel-bay"),
            (twins, "send-address", "vessel-bay"),
        );
    })
}

#[test]
fn inherited_receiver_fixtures_ac_2_docked_importing_base_gives_the_same_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let twins = "src/Beta/VesselTwins.cs";
        assert_same_as_twin(
            &facts,
            ("src/Beta/Docked.cs", "send-address", "vessel-docked"),
            (twins, "send-address", "vessel-docked"),
        );
    })
}

#[test]
fn inherited_receiver_fixtures_ac_3_qualified_base_gives_one_fact_and_its_twin() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let twins = "src/Beta/VesselTwins.cs";
        assert_same_as_twin(
            &facts,
            (
                "src/Beta/QualifiedDocked.cs",
                "send-address",
                "vessel-qualified-docked",
            ),
            (twins, "send-address", "vessel-qualified-docked"),
        );
    })
}

#[test]
fn inherited_receivers_ac_3_refusals_give_no_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        for file in [
            "src/Refusals/Outside.cs",
            "src/Refusals/Lookalike.cs",
            "src/Refusals/Lockers.cs",
            "src/Refusals/Shadows.cs",
            "src/Refusals/Stopped.cs",
            "src/Refusals/WrongKind.cs",
            "src/Refusals/Split.cs",
            "src/Refusals/InterfaceOnly.cs",
            "src/Refusals/Cycle.cs",
        ] {
            let found = facts_in(&facts, file);
            assert!(found.is_empty(), "{file} records {found:#?}");
        }
    })
}

#[test]
fn inherited_receivers_ac_4_the_prefilter_admits_a_lone_sender_member() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let walked = facts_in(&facts, "src/Alpha/Relay.Bare.cs");
        assert_eq!(
            walked.len(),
            1,
            "the first case's file holds no catalogue type name, only the member name"
        );
        assert_eq!(walked[0]["kind"], "send-address");
        let outside = facts_in(&facts, "src/Refusals/ConfiguratorOnly.cs");
        assert!(
            outside.is_empty(),
            "a configurator member alone is outside the envelope"
        );
    })
}

#[test]
fn split_class_bases_ac_1_one_declaring_base_gives_no_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let found = facts_in(&facts, "src/Refusals/SplitCall.cs");
        assert!(
            found.is_empty(),
            "src/Refusals/SplitCall.cs records {found:#?}"
        );
    })
}

#[test]
fn split_class_bases_ac_2_the_lookup_stops_at_the_type() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        for file in [
            "src/Refusals/SplitPartCall.cs",
            "src/Refusals/SplitNested.cs",
            "src/Refusals/SplitChain.cs",
        ] {
            let found = facts_in(&facts, file);
            assert!(found.is_empty(), "{file} records {found:#?}");
        }
    })
}

#[test]
fn split_class_bases_ac_3_a_base_qualified_by_an_enclosing_type_gives_no_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let found = facts_in(&facts, "src/Refusals/SplitScope.cs");
        assert!(
            found.is_empty(),
            "src/Refusals/SplitScope.cs records {found:#?}"
        );
    })
}

#[test]
fn split_class_bases_ac_4_one_class_base_keeps_the_twin_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let twins = "src/Twins/SplitTwins.cs";
        let cases = [
            ("src/Beta/SplitSpellings.cs", "send-address", "split-simple"),
            (
                "src/Beta/SplitSpellings.cs",
                "send-address",
                "split-qualified",
            ),
            (
                "src/Beta/SplitInterface.cs",
                "send-address",
                "split-mooring",
            ),
        ];
        for (file, kind, value) in cases {
            assert_same_as_twin(&facts, (file, kind, value), (twins, kind, value));
        }
    })
}

#[test]
fn split_class_bases_ac_6_a_prior_generation_does_not_keep_a_split_base_fact() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::build_from(&source(), "transport-split-bases-cold");
        let graph = fixture.state_dir().join("graph");
        let current = graph.join("fragments-v66.json");
        let current_index = graph.join("fragments-index-v66.json");
        let prior = graph.join("fragments-v60.json");
        let prior_index = graph.join("fragments-index-v60.json");

        let mut planted = fact(
            &facts(&fixture),
            "src/Twins/SplitTwins.cs",
            "send-address",
            "split-simple",
        )
        .clone();
        planted["file"] = Value::String("src/Refusals/SplitCall.cs".to_string());
        let graph_path = graph.join("graph.json");
        let text = fs::read_to_string(&graph_path).expect("read the graph");
        let mut document: Value = serde_json::from_str(&text).expect("the graph parses");
        document["transport"]
            .as_array_mut()
            .expect("the transport facts")
            .push(planted);
        fs::write(
            &graph_path,
            serde_json::to_vec(&document).expect("serialize the graph"),
        )
        .expect("plant the fact");
        assert_eq!(
            facts_in(&facts(&fixture), "src/Refusals/SplitCall.cs").len(),
            1,
            "the graph holds the planted fact before the map"
        );

        fs::copy(&current, &prior).expect("seed the cache");
        fs::copy(&current_index, &prior_index).expect("seed the index");
        fs::remove_file(&current).expect("remove the current cache");
        fs::remove_file(&current_index).expect("remove the current index");

        fixture.map();

        assert!(current.exists(), "the map writes the current generation");
        assert!(!prior.exists(), "the superseded pair is swept");
        assert!(
            !prior_index.exists(),
            "the superseded index is swept with it"
        );
        let mapped = facts(&fixture);
        let found = facts_in(&mapped, "src/Refusals/SplitCall.cs");
        assert!(
            found.is_empty(),
            "a map over a prior generation does not keep the split-base fact {found:#?}"
        );
    })
}

#[test]
fn inherited_receivers_ac_6_a_prior_generation_fragment_is_not_reused() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::build_from(&source(), "transport-inherited-cold");
        let before = facts(&fixture);
        let graph = fixture.state_dir().join("graph");
        let current = graph.join("fragments-v66.json");
        let current_index = graph.join("fragments-index-v66.json");
        let prior = graph.join("fragments-v46.json");
        let prior_index = graph.join("fragments-index-v46.json");

        let text = fs::read_to_string(&current).expect("read the current cache");
        let mut cache: Value = serde_json::from_str(&text).expect("the cache parses");
        let entry = cache
            .get_mut("entries")
            .and_then(|entries| entries.get_mut("src/Alpha/Relay.Bare.cs"))
            .expect("the first case's entry is cached");
        entry["fragment"]["transport"] = Value::Array(Vec::new());
        fs::write(
            &prior,
            serde_json::to_vec(&cache).expect("serialize the seed"),
        )
        .expect("seed");
        fs::copy(&current_index, &prior_index).expect("seed the index");
        fs::remove_file(&current).expect("remove the current cache");
        fs::remove_file(&current_index).expect("remove the current index");

        fixture.map();

        assert!(current.exists(), "the map writes the current generation");
        assert!(!prior.exists(), "the superseded pair is swept");
        assert!(
            !prior_index.exists(),
            "the superseded index is swept with it"
        );
        assert_eq!(
            before,
            facts(&fixture),
            "a map over a prior generation records what a cold run records"
        );
    })
}

mod test_process;
