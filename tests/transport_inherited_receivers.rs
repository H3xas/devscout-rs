//! Acceptance tests for the transport facts a receiver declared in another
//! file gives: in another part of the same partial type, in a repository base
//! class, or in the base of the enclosing type of a nested type.

#[path = "fact_export_support/mod.rs"]
mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::Value;
use support::Fixture;

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/transport-inherited-receivers")
}

fn shared() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| Fixture::build_from(&source(), "transport-inherited"))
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
    let facts = facts(shared());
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
}

#[test]
fn inherited_receivers_ac_2_a_repository_base_gives_the_same_fact() {
    let facts = facts(shared());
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
}

#[test]
fn inherited_receivers_ac_3_refusals_give_no_fact() {
    let facts = facts(shared());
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
}

#[test]
fn inherited_receivers_ac_4_the_prefilter_admits_a_lone_sender_member() {
    let facts = facts(shared());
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
}

#[test]
fn inherited_receivers_ac_6_a_prior_generation_fragment_is_not_reused() {
    let fixture = Fixture::build_from(&source(), "transport-inherited-cold");
    let before = facts(&fixture);
    let graph = fixture.state_dir().join("graph");
    let current = graph.join("fragments-v52.json");
    let current_index = graph.join("fragments-index-v52.json");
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
}
