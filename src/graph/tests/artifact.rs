use super::*;
use std::fs;

// --- test-coverage stage: stats gains test_def_count, LAST -------------

#[test]
fn stats_appends_test_def_count_last_and_always_writes_it() {
    crate::test_process::run_test(None, || {
        let stats = Stats {
            def_count: 2,
            file_count: 1,
            edges_by_kind: EdgesByKind::default(),
            ambiguous_count: 0,
            ambiguous_pct: Percent1::zero(),
            unresolved_external_count: 0,
            heuristic_edge_count: 0,
            test_def_count: 0,
            heuristic_by_tier: HeuristicByTier::default(),
            bus_vocabulary_derived: None,
            ts: None,
            semantic: None,
            lane: None,
        };
        let json = serde_json::to_string(&stats).unwrap();
        assert!(
        json.ends_with(
            r#""heuristic_edge_count":0,"test_def_count":0,"heuristic_by_tier":{"ext":0,"guess":0}}"#
        ),
        "heuristic_by_tier is LAST, after test_def_count, and both its keys are always written: {json}"
    );
    })
}

/// The same append-last rule for a TS repo, which is the only tree where
/// the two optional tail keys can both appear: `ts` was added first and
/// `heuristic_by_tier` after it, so `heuristic_by_tier` still ends the
/// block and `ts` sits between it and `test_def_count`. A reader diffing a
/// TS graph against an older one sees each new fact appended, never
/// inserted ahead of an older key.
#[test]
fn stats_keeps_heuristic_by_tier_last_even_when_a_ts_block_is_present() {
    crate::test_process::run_test(None, || {
        let stats = Stats {
            def_count: 0,
            file_count: 0,
            edges_by_kind: EdgesByKind::default(),
            ambiguous_count: 0,
            ambiguous_pct: Percent1::zero(),
            unresolved_external_count: 0,
            heuristic_edge_count: 0,
            test_def_count: 0,
            heuristic_by_tier: HeuristicByTier::default(),
            bus_vocabulary_derived: None,
            ts: Some(crate::tsgraph::TsStats {
                ts_file_count: 1,
                ts_def_count: 2,
                external_import_count: 3,
                unresolved_ref_count: 4,
                ..crate::tsgraph::TsStats::default()
            }),
            semantic: None,
            lane: None,
        };
        let json = serde_json::to_string(&stats).unwrap();
        assert!(
        json.ends_with(concat!(
            r#""test_def_count":0,"#,
            r#""ts":{"ts_file_count":1,"ts_def_count":2,"external_import_count":3,"unresolved_ref_count":4},"#,
            r#""heuristic_by_tier":{"ext":0,"guess":0}}"#
        )),
        "key order must be test_def_count, ts, heuristic_by_tier: {json}"
    );
    })
}

// --- graph.json: `units` is appended after `names` --------------------

fn empty_stats() -> Stats {
    Stats {
        def_count: 0,
        file_count: 0,
        edges_by_kind: EdgesByKind::default(),
        ambiguous_count: 0,
        ambiguous_pct: Percent1::zero(),
        unresolved_external_count: 0,
        heuristic_edge_count: 0,
        test_def_count: 0,
        heuristic_by_tier: HeuristicByTier::default(),
        bus_vocabulary_derived: None,
        ts: None,
        semantic: None,
        lane: None,
    }
}

// The two halves of the `units` contract in one place: a graph whose
// repo declares no project must serialize with NO `units` key at all
// (that is what keeps every csproj-less tree byte-identical to what it
// was), and one that does must carry `units` LAST -- after `names` --
// with each row keyed `id`, `name`, `refs`, `test` in that order and the
// last two omitted at their empty/false value. Byte literals on purpose:
// a golden recomputed by the code under test proves nothing.
#[test]
fn graph_omits_units_when_empty_and_appends_them_after_names_otherwise() {
    crate::test_process::run_test(None, || {
        let mut g = Graph {
            schema_version: GRAPH_SCHEMA_VERSION,
            built_at_head: None,
            defs: Vec::new(),
            edges: Vec::new(),
            stats: empty_stats(),
            names: vec![GraphName {
                name: "A".to_string(),
                kind: "class".to_string(),
                file: "A/A.cs".to_string(),
                line: 1,
                owner: String::new(),
            }],
            units: Vec::new(),
            unresolved_imports: Vec::new(),
            transport: Vec::new(),
            template_unsupported: Vec::new(),
            external_type_uses: Vec::new(),
        };

        const WITHOUT_UNITS: &str = concat!(
            r#"{"schema_version":6,"built_at_head":null,"defs":[],"edges":[],"stats":{"def_count":0,"#,
            r#""file_count":0,"edges_by_kind":{"inherits":0,"uses-type":0,"imports":0,"uses-member":0,"#,
            r#""ctor-di":0,"implements":0,"overrides":0},"ambiguous_count":0,"ambiguous_pct":0,"#,
            r#""unresolved_external_count":0,"#,
            r#""heuristic_edge_count":0,"test_def_count":0,"heuristic_by_tier":{"ext":0,"guess":0}},"#,
            r#""names":[{"name":"A","kind":"class","file":"A/A.cs","line":1}]}"#,
        );
        assert_eq!(
            serde_json::to_string(&g).unwrap(),
            WITHOUT_UNITS,
            "an empty unit list must not emit a `units` key at all"
        );

        g.units = vec![
            GraphUnit {
                id: "A/A.csproj".to_string(),
                name: "A".to_string(),
                refs: vec!["B/B.csproj".to_string()],
                test: false,
            },
            GraphUnit {
                id: "B/B.csproj".to_string(),
                name: "B".to_string(),
                refs: Vec::new(),
                test: false,
            },
            GraphUnit {
                id: "T/T.Tests.csproj".to_string(),
                name: "T.Tests".to_string(),
                refs: vec!["A/A.csproj".to_string()],
                test: true,
            },
        ];

        const WITH_UNITS: &str = concat!(
            r#""names":[{"name":"A","kind":"class","file":"A/A.cs","line":1}],"#,
            r#""units":[{"id":"A/A.csproj","name":"A","refs":["B/B.csproj"]},"#,
            r#"{"id":"B/B.csproj","name":"B"},"#,
            r#"{"id":"T/T.Tests.csproj","name":"T.Tests","refs":["A/A.csproj"],"test":true}]}"#,
        );
        let json = serde_json::to_string(&g).unwrap();
        assert_eq!(
            json,
            format!(
                "{}{}",
                WITHOUT_UNITS
                    .strip_suffix(
                        r#""names":[{"name":"A","kind":"class","file":"A/A.cs","line":1}]}"#
                    )
                    .unwrap(),
                WITH_UNITS
            ),
            "`units` is appended after `names` and changes nothing before it"
        );

        // And a graph.json written before `units` existed still reads back --
        // the field defaults rather than failing the parse.
        let reparsed: Graph = serde_json::from_str(WITHOUT_UNITS).unwrap();
        assert!(reparsed.units.is_empty());
        let round_tripped: Graph = serde_json::from_str(&json).unwrap();
        assert_eq!(round_tripped.units, g.units);
    })
}

#[test]
fn module_resolution_ac_6_unresolved_imports_append_after_units_and_default_empty() {
    crate::test_process::run_test(None, || {
        let mut graph = Graph {
            schema_version: GRAPH_SCHEMA_VERSION,
            built_at_head: None,
            defs: Vec::new(),
            edges: Vec::new(),
            stats: empty_stats(),
            names: Vec::new(),
            units: Vec::new(),
            unresolved_imports: Vec::new(),
            transport: Vec::new(),
            template_unsupported: Vec::new(),
            external_type_uses: Vec::new(),
        };
        let without = serde_json::to_string(&graph).unwrap();
        assert!(!without.contains("unresolved_imports"));
        graph
            .unresolved_imports
            .push(crate::tsgraph::UnresolvedImport {
                from_file: "src/main.ts".into(),
                from_line: 2,
                target: "./missing".into(),
                reason: "target-not-indexed".into(),
            });
        let with = serde_json::to_string(&graph).unwrap();
        assert!(with.ends_with(concat!(
        r#""unresolved_imports":[{"from_file":"src/main.ts","from_line":2,"target":"./missing","reason":"target-not-indexed"}]}"#
    )));
        let reparsed: Graph = serde_json::from_str(&without).unwrap();
        assert!(reparsed.unresolved_imports.is_empty());
    })
}

// --- stats.lane: appended last, omitted when no lane record is due -----

#[test]
fn stats_omits_lane_when_absent_and_appends_it_last_otherwise() {
    crate::test_process::run_test(None, || {
        let mut stats = empty_stats();
        let without = serde_json::to_string(&stats).unwrap();
        assert!(
            without.ends_with(r#""heuristic_by_tier":{"ext":0,"guess":0}}"#),
            "no lane record keeps today's bytes: {without}"
        );
        assert!(!without.contains("lane"), "{without}");

        stats.semantic = Some(SemanticStats::default());
        stats.lane = Some(LaneStats::applied());
        let with = serde_json::to_string(&stats).unwrap();
        assert!(
            with.ends_with(concat!(
                r#""semantic":{"confirmed":0,"disagreements":0,"discovered":0},"#,
                r#""lane":{"state":"applied"}}"#
            )),
            "lane follows semantic as the last key: {with}"
        );
        let reparsed: Stats = serde_json::from_str(&without).unwrap();
        assert_eq!(reparsed.lane, None);
    })
}

#[test]
fn external_type_hint_ac4_query_recovery_preserves_strict_core_and_reuse() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("outside-index-graph-read");
        let mut graph = crate::resolve::resolve_graph(
            &root,
            &[(
                "Use.cs".into(),
                crate::graph::fragment_from_extraction(&crate::extract::extract(
                    "class Holder { Absent field; }",
                )),
            )],
        );
        write_graph(&root, &graph).unwrap();
        assert!(crate::graph::read_graph_for_reuse(&root).unwrap().is_some());
        assert!(!read_graph(&root).unwrap().external_type_uses.is_empty());
        graph.schema_version = 5;
        write_graph(&root, &graph).unwrap();
        assert!(crate::graph::read_graph_for_reuse(&root).unwrap().is_none());
        assert!(read_graph(&root).unwrap().external_type_uses.is_empty());
        graph.schema_version = GRAPH_SCHEMA_VERSION;
        let text = serde_json::to_string(&graph).unwrap();
        let duplicate = text.replacen("\"defs\":", "\"defs\":[],\"defs\":", 1);
        fs::write(graph_json_path(&root).unwrap(), duplicate).unwrap();
        assert!(read_graph(&root).is_none());
        let mut bad: serde_json::Value = serde_json::from_str(&text).unwrap();
        bad["external_type_uses"] = serde_json::json!([{"name":"Absent","file":"Use.cs","line":0}]);
        fs::write(
            graph_json_path(&root).unwrap(),
            serde_json::to_vec(&bad).unwrap(),
        )
        .unwrap();
        assert!(read_graph(&root).unwrap().external_type_uses.is_empty());
        assert!(crate::graph::read_graph_for_reuse(&root).unwrap().is_none());
        bad["defs"][0]["file"] = "../bad.cs".into();
        fs::write(
            graph_json_path(&root).unwrap(),
            serde_json::to_vec(&bad).unwrap(),
        )
        .unwrap();
        assert!(read_graph(&root).is_none());
        assert!(crate::graph::read_graph_for_reuse(&root).is_err());
    })
}

#[test]
fn graph_read_parse_ac3_query_and_reuse_do_not_parse_csharp() {
    crate::test_process::run_test(None, || {
        use crate::parse::{parse_csharp, take_csharp_parses, utf16_units};

        let root = temp_dir("graph-reader-parse-count");
        let mut graph = crate::resolve::resolve_graph(
            &root,
            &[(
                "Use.cs".into(),
                crate::graph::fragment_from_extraction(&crate::extract::extract(
                    "class Holder { Absent field; }",
                )),
            )],
        );
        let spellings = [
            ("Absent", None),
            ("Δelta", Some("Outer.Δelta")),
            ("@class", Some("Outer.Inner.@class")),
            ("Widget_2", Some("Outer.Widget_2")),
        ];
        take_csharp_parses();
        assert!(parse_csharp(&utf16_units("class Control {}")).is_some());
        assert_eq!(take_csharp_parses(), 1);
        let counts: Vec<_> = (0..=spellings.len())
            .map(|size| {
                graph.external_type_uses = spellings[..size]
                    .iter()
                    .map(|(name, qualified)| crate::graph::ExternalTypeUse {
                        name: (*name).into(),
                        qualified: qualified.map(str::to_owned),
                        file: "Use.cs".into(),
                        line: 1,
                    })
                    .collect();
                write_graph(&root, &graph).unwrap();
                take_csharp_parses();
                let query = read_graph(&root).unwrap();
                let query_count = take_csharp_parses();
                let (strict, _) = crate::graph::read_graph_for_reuse(&root)
                    .unwrap()
                    .unwrap_or_else(|| {
                        panic!(
                            "strict rejected {} rows: {:?}",
                            size,
                            serde_json::from_slice::<Graph>(
                                &fs::read(graph_json_path(&root).unwrap()).unwrap()
                            )
                            .err()
                        )
                    });
                let strict_count = take_csharp_parses();
                assert_eq!(query.external_type_uses, graph.external_type_uses);
                assert_eq!(strict.external_type_uses, graph.external_type_uses);
                (query_count, strict_count)
            })
            .collect();
        assert_eq!(counts, [(0, 0); 5], "C# parses by row count (query, reuse)");
    })
}

#[test]
fn graph_read_parse_ac3_ordinary_type_rows_skip_json_value_materialization() {
    crate::test_process::run_test(None, || {
        use crate::graph::artifact::take_optional_value_decodes;

        let root = temp_dir("graph-reader-optional-values");
        let graph = crate::resolve::resolve_graph(
            &root,
            &[(
                "Use.cs".into(),
                crate::graph::fragment_from_extraction(&crate::extract::extract(
                    "class Holder { Absent field; }",
                )),
            )],
        );
        assert_eq!(graph.external_type_uses.len(), 1);
        write_graph(&root, &graph).unwrap();

        take_optional_value_decodes();
        assert_eq!(
            read_graph(&root).unwrap().external_type_uses,
            graph.external_type_uses
        );
        assert_eq!(take_optional_value_decodes(), 0);

        let path = graph_json_path(&root).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let (prefix, _) = text.split_once(",\"external_type_uses\":").unwrap();
        fs::write(&path, format!(
            r#"{prefix},"external_type_uses":[{{"name":"Discard","name":"Absent","file":"Use.cs","line":1}}]}}"#
        )).unwrap();
        assert_eq!(
            read_graph(&root).unwrap().external_type_uses,
            graph.external_type_uses
        );
        assert_eq!(take_optional_value_decodes(), 1);
        assert!(crate::graph::read_graph_for_reuse(&root).unwrap().is_none());

        fs::write(&path, format!(
            r#"{prefix},"external_type_uses":[{{"name":"Absent","file":"Use.cs","line":1,"unknown":1e999}}]}}"#
        )).unwrap();
        assert!(read_graph(&root).is_none());
        assert_eq!(take_optional_value_decodes(), 1);
    })
}
