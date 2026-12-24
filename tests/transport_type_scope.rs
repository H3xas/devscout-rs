//! Acceptance tests for the type scope a written transport type name
//! qualifies in: the declaring type, the nested types a repository class base
//! declares, and the base-list exception.

#[path = "fact_export_support/mod.rs"]
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use support::Fixture;

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/transport-type-scope")
}

fn new_fixture() -> Fixture {
    Fixture::build_from(&source(), "transport-type-scope")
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
fn type_scope_ac_1_a_nested_lookalike_in_the_declaring_type_gives_no_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let found = facts_in(&facts, "src/Nested/DepotCall.cs");
        assert!(
            found.is_empty(),
            "src/Nested/DepotCall.cs records {found:#?}"
        );
        fact(
            &facts,
            "src/Nested/PlainCall.cs",
            "send-address",
            "type-scope-plain-lookalike",
        );
    })
}

#[test]
fn type_scope_ac_2_an_inherited_nested_type_gives_no_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        for file in [
            "src/Inherited/Walked.cs",
            "src/Inherited/HostCall.cs",
            "src/Inherited/Outer.cs",
        ] {
            let found = facts_in(&facts, file);
            assert!(found.is_empty(), "{file} records {found:#?}");
        }
        for (file, value) in [
            ("src/Inherited/WalkedTwin.cs", "type-scope-walked"),
            ("src/Inherited/HostCallTwin.cs", "type-scope-inherited"),
            ("src/Inherited/OuterTwin.cs", "type-scope-enclosing"),
        ] {
            fact(&facts, file, "send-address", value);
        }
    })
}

#[test]
fn type_scope_ac_3_a_base_list_keeps_the_enclosing_scope() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        assert_same_as_twin(
            &facts,
            (
                "src/BaseList/LedgerDerived.cs",
                "send-address",
                "type-scope-base-list",
            ),
            (
                "src/BaseList/LedgerTwin.cs",
                "send-address",
                "type-scope-base-list",
            ),
        );
        assert_same_as_twin(
            &facts,
            (
                "src/BaseList/HolderHost.cs",
                "send-address",
                "type-scope-holder",
            ),
            (
                "src/BaseList/HolderTwin.cs",
                "send-address",
                "type-scope-holder",
            ),
        );
    })
}

#[test]
fn type_scope_ac_4_a_nested_chain_start_receiver_gives_no_fact() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let found = facts_in(&facts, "src/Chain/ChainScope.cs");
        assert!(
            found.is_empty(),
            "src/Chain/ChainScope.cs records {found:#?}"
        );
        let twin = facts_in(&facts, "src/Chain/ChainTwin.cs");
        assert_eq!(twin.len(), 1, "the twin records one fact: {twin:#?}");
        assert_eq!(twin[0]["kind"], "bus");
    })
}

#[test]
fn type_scope_ac_5_fact_types_and_constant_owners_read_the_inherited_nested_type() {
    crate::test_process::run_test(None, || {
        let fixture = new_fixture();
        let facts = facts(&fixture);
        let entity = fact(
            &facts,
            "src/Facts/MessageHost.cs",
            "entity-name",
            "type-scope-message",
        );
        let types = entity["types"].as_array().expect("the fact states a type");
        assert_eq!(types.len(), 1, "one message type is stated: {types:#?}");
        assert_eq!(types[0]["resolved"], "Facts.MessageBase+OrderDue");

        let receive = fact(
            &facts,
            "src/Facts/NamesHost.cs",
            "receive-endpoint",
            "queue:type-scope-constant",
        );
        assert_eq!(receive["address"]["class"], "constant");
    })
}

#[test]
fn type_scope_ac_9_a_prior_generation_does_not_keep_a_stale_fact() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::build_from(&source(), "transport-type-scope-cold");
        let graph = fixture.state_dir().join("graph");
        let current = graph.join("fragments-v66.json");
        let current_index = graph.join("fragments-index-v66.json");
        let prior = graph.join("fragments-v62.json");
        let prior_index = graph.join("fragments-index-v62.json");

        let mut planted = fact(
            &facts(&fixture),
            "src/Nested/PlainCall.cs",
            "send-address",
            "type-scope-plain-lookalike",
        )
        .clone();
        planted["file"] = Value::String("src/Nested/DepotCall.cs".to_string());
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
            facts_in(&facts(&fixture), "src/Nested/DepotCall.cs").len(),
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
        let found = facts_in(&mapped, "src/Nested/DepotCall.cs");
        assert!(
            found.is_empty(),
            "a map over a prior generation does not keep the lookalike fact {found:#?}"
        );
    })
}

mod test_process;
