use super::*;

#[test]
fn refs_json_leads_with_schema_version_ahead_of_every_existing_key() {
    let model = json_refs_model(Vec::new(), false);
    let json = refs_model_to_json(&model);
    assert!(
        json.starts_with(
            r#"{"schema_version":2,"status":"resolved","query":"Widget","id":"App.Widget","kind":"class""#
        ),
        "schema_version is the first key and every existing key keeps its slot after it: {json}"
    );
}

#[test]
fn refs_json_appends_heuristic_then_source_last_and_omits_each_when_it_has_no_value() {
    let model = json_refs_model(
        vec![
            query::InboundRow {
                file: "src/Fact.cs".into(),
                line: 4,
                heuristic: false,
                tier: None,
                source: String::new(),
                occurrence_index: None,
                stale: false,
            },
            query::InboundRow {
                file: "src/Guess.cs".into(),
                line: 9,
                heuristic: true,
                tier: None,
                source: "var w = new Widget();".into(),
                occurrence_index: None,
                stale: false,
            },
        ],
        true,
    );
    let json = refs_model_to_json(&model);
    assert!(
        json.contains(
            r#""rows":[{"file":"src/Fact.cs","line":4,"why":"uses-member-precise"},{"file":"src/Guess.cs","line":9,"heuristic":true,"source":"var w = new Widget();","why":"uses-member-guess"}]"#
        ),
        "{json}"
    );
}

#[test]
fn refs_json_appends_tier_after_heuristic_and_omits_it_on_a_precise_row() {
    let row = |file: &str, line: usize, tier: Option<graph::HeuristicTier>| query::InboundRow {
        file: file.into(),
        line,
        heuristic: tier.is_some(),
        tier,
        source: String::new(),
        occurrence_index: None,
        stale: false,
    };
    let model = json_refs_model(
        vec![
            row("src/Fact.cs", 4, None),
            row("src/Ext.cs", 7, Some(graph::HeuristicTier::Ext)),
            row("src/Guess.cs", 9, Some(graph::HeuristicTier::Guess)),
        ],
        true,
    );
    let json = refs_model_to_json(&model);
    // A precise row is byte-identical to what it was before the tier
    // existed; a guessed one gains exactly one key, in the slot right after
    // the flag it refines and still before `source`.
    assert!(
        json.contains(
            r#""rows":[{"file":"src/Fact.cs","line":4,"why":"uses-member-precise"},{"file":"src/Ext.cs","line":7,"heuristic":true,"tier":"ext","why":"uses-member-ext"},{"file":"src/Guess.cs","line":9,"heuristic":true,"tier":"guess","why":"uses-member-guess"}]"#
        ),
        "{json}"
    );
    assert_eq!(
        json.matches(r#""tier""#).count(),
        2,
        "a precise row carries no trace of the key: {json}"
    );
}

#[test]
fn refs_json_omits_the_outbound_key_entirely_without_out_and_keeps_its_slot_with_it() {
    let row = || {
        vec![query::InboundRow {
            file: "src/Fact.cs".into(),
            line: 4,
            heuristic: false,
            tier: None,
            source: String::new(),
            occurrence_index: None,
            stale: false,
        }]
    };
    let without = refs_model_to_json(&json_refs_model(row(), false));
    assert!(
        !without.contains(r#""outbound":{"inherits""#),
        "the default model must carry no outbound tables: {without}"
    );
    assert!(without.contains(r#""ambiguous":{"inbound""#), "{without}");

    let with = refs_model_to_json(&json_refs_model(row(), true));
    let outbound_at = with
        .find(r#""outbound":{"inherits""#)
        .expect("--out must emit the outbound tables");
    let inbound_at = with
        .find(r#""inbound":{"inherits""#)
        .expect("inbound is always emitted");
    let ambiguous_at = with
        .find(r#""ambiguous":{"inbound""#)
        .expect("ambiguous is always emitted");
    assert!(
        inbound_at < outbound_at && outbound_at < ambiguous_at,
        "outbound keeps JS's key slot: {with}"
    );
}

#[test]
fn member_refs_json_wraps_unchanged_resolved_models_under_status_query_members() {
    let row = || {
        vec![query::InboundRow {
            file: "src/Fact.cs".into(),
            line: 4,
            heuristic: false,
            tier: None,
            source: String::new(),
            occurrence_index: None,
            stale: false,
        }]
    };
    let one = json_refs_model(row(), false);
    let json = member_refs_to_json("Widget", std::slice::from_ref(&one), query::Outcome::Hit);
    assert!(
        json.starts_with(
            r#"{"schema_version":2,"status":"members","query":"Widget","members":[{"schema_version":2,"status":"resolved""#
        ),
        "schema_version is the first key, ahead of status, on both the wrapper and each member: {json}"
    );
    assert!(
        json.ends_with(r#"}],"outcome":"hit"}"#),
        "the wrapper's own outcome is appended last, after the members array: {json}"
    );
    assert!(
        json.contains(&refs_model_to_json(&one)),
        "a member entry is the resolved object unchanged: {json}"
    );
}

#[test]
fn interface_callers_ac_4_positive_total_is_hit_when_every_possible_row_is_dropped() {
    crate::test_process::run_test(None, || {
        let root = crate::test_process::fresh_dir("devscout-interface-outcome");
        let graph: graph::Graph = serde_json::from_value(serde_json::json!({
            "schema_version": graph::GRAPH_SCHEMA_VERSION,
            "defs": [], "edges": [],
            "stats": {"def_count":0,"file_count":0,"edges_by_kind":graph::EdgesByKind::default(),"ambiguous_count":0,"ambiguous_pct":0,"unresolved_external_count":0}
        })).unwrap();
        let index = query::load_graph_index(&graph, &root);
        let mut model = json_refs_model(Vec::new(), false);
        model.kind = "member".into();
        model.interface_callers.push(query::InterfaceCallerGroup {
            interface_member: "Lantern.IChime.Ring".into(),
            sites: Vec::new(),
            callers: query::Table {
                total: 1,
                dropped: 1,
                rows: Vec::new(),
            },
        });
        for (json, compact) in [(false, false), (false, true), (true, false)] {
            let answer = crate::cli::refs::member_models_out(
                &index,
                "Bell.Ring",
                json,
                compact,
                &[model.clone()],
            );
            assert_eq!(answer.code, 0);
            assert_eq!(answer.outcome, query::Outcome::Hit);
            assert_eq!(answer.count, 0);
        }
        model.interface_callers[0].callers.total = 0;
        model.interface_callers[0].callers.dropped = 0;
        let answer =
            crate::cli::refs::member_models_out(&index, "Bell.Ring", true, false, &[model]);
        assert_eq!(answer.code, 3);
        assert_eq!(answer.outcome, query::Outcome::ZeroHit);
    })
}

#[test]
fn interface_callers_ac_5_read_span_next_tail_and_possible_row_key_order() {
    let mut model = json_refs_model(Vec::new(), false);
    let without = refs_model_to_json(&model);
    assert!(!without.contains("interfaceCallers"));
    model.interface_callers.push(query::InterfaceCallerGroup {
        interface_member: "Lantern.IChime.Ring".into(),
        sites: vec![query::DefSite {
            file: "Chime.cs".into(),
            line: 4,
            stale: false,
        }],
        callers: query::Table {
            total: 1,
            dropped: 0,
            rows: vec![query::InboundRow {
                file: "Listener.cs".into(),
                line: 8,
                heuristic: false,
                tier: None,
                source: "chime.Ring();".into(),
                occurrence_index: Some(1),
                stale: false,
            }],
        },
    });
    let read = query::ReadModel {
        refs: model.clone(),
        span: Some(query::ReadSpan {
            file: "Bell.cs".into(),
            start_line: 2,
            end_line: 3,
            source: "void Ring() {}".into(),
            stale: false,
        }),
    };
    let text = read_model_to_json_with_next(&read, &[]);
    assert!(
        text.contains("\"why\":\"uses-member-precise\",\"occurrenceIndex\":1,\"possible\":true}"),
        "{text}"
    );
    assert!(text.contains("\"source\":\"void Ring() {}\""));
    assert!(text.find("\"span\"") < text.find("\"sites\""));
    assert!(text.find("\"interfaceCallers\"") < text.find("\"next\""));
    assert!(text.ends_with("\"next\":[],\"outcome\":\"hit\"}"));
    assert_eq!(crate::cli::refs::refs_model_row_count(&model), 1);
}
