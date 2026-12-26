use super::*;
use std::collections::HashMap;
use std::fs;

// --- rebuild_graph: unchanged path never writes the graph -----------

#[test]
fn rebuild_graph_skips_when_unchanged_and_graph_already_exists() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("rebuild-unchanged");
        fs::create_dir_all(graph_dir(&dir).unwrap()).unwrap();
        fs::write(graph_json_path(&dir).unwrap(), b"{\"schema_version\":6,\"built_at_head\":null,\"defs\":[],\"edges\":[],\"stats\":{\"def_count\":0,\"file_count\":0,\"edges_by_kind\":{\"inherits\":0,\"uses-type\":0,\"imports\":0,\"uses-member\":0},\"ambiguous_count\":0,\"ambiguous_pct\":0,\"unresolved_external_count\":0}}").unwrap();
        super::super::cache::write_fragments_cache(&dir, &OrderedMap::new()).unwrap();
        let graph = fs::read(graph_json_path(&dir).unwrap()).unwrap();
        let digest = crate::freshness::record::sha256_hex(&graph);
        super::super::cache::write_fragments_index(&dir, &OrderedMap::new(), digest).unwrap();
        let outcome = rebuild_graph(&dir, &[], &HashMap::new(), false, None, None).unwrap();
        assert!(matches!(outcome, RebuildOutcome::NotRebuilt));
    })
}

#[test]
fn rebuild_graph_rebuilds_a_graph_that_the_pair_was_not_written_with() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("rebuild-other-graph");
        rebuild_graph(&dir, &[], &HashMap::new(), true, None, None).unwrap();
        let path = graph_json_path(&dir).unwrap();
        let first = fs::read(&path).unwrap();
        let unchanged = rebuild_graph(&dir, &[], &HashMap::new(), false, None, None).unwrap();
        assert!(matches!(unchanged, RebuildOutcome::NotRebuilt));

        fs::write(&path, [first.as_slice(), b"\n"].concat()).unwrap();
        let outcome = rebuild_graph(&dir, &[], &HashMap::new(), false, None, None).unwrap();
        assert!(matches!(outcome, RebuildOutcome::Rebuilt(_)));
        assert_eq!(fs::read(&path).unwrap(), first);
    })
}

// The other half of that fast path: "nothing changed" is not enough on
// its own. A graph.json written by a build that predates the current
// schema is missing facts every reader now expects, so it is rebuilt
// even though not one fragment moved -- the ONLY thing separating this
// case from the one above is the version in its first bytes.
#[test]
fn rebuild_graph_rebuilds_when_the_existing_graph_carries_an_older_schema_version() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("rebuild-old-schema");
        fs::create_dir_all(graph_dir(&dir).unwrap()).unwrap();
        fs::write(graph_json_path(&dir).unwrap(), b"{\"schema_version\":1,\"built_at_head\":null,\"defs\":[],\"edges\":[],\"stats\":{\"def_count\":0,\"file_count\":0,\"edges_by_kind\":{\"inherits\":0,\"uses-type\":0,\"imports\":0,\"uses-member\":0},\"ambiguous_count\":0,\"ambiguous_pct\":0,\"unresolved_external_count\":0}}").unwrap();
        let outcome = rebuild_graph(&dir, &[], &HashMap::new(), false, None, None).unwrap();
        let RebuildOutcome::Rebuilt(graph) = outcome else {
            panic!("an older-schema graph must be rebuilt on the unchanged path");
        };
        assert_eq!(graph.schema_version, GRAPH_SCHEMA_VERSION);
        assert!(
            fs::read_to_string(graph_json_path(&dir).unwrap())
                .unwrap()
                .starts_with(r#"{"schema_version":6,"#),
            "and the rebuilt artifact carries the current version on disk"
        );
    })
}

// A truncated or unreadable artifact answers the same way an older one
// does -- rebuild -- rather than being trusted or panicking.
#[test]
fn rebuild_graph_rebuilds_when_the_existing_graph_is_too_short_to_carry_a_version() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("rebuild-truncated");
        fs::create_dir_all(graph_dir(&dir).unwrap()).unwrap();
        fs::write(graph_json_path(&dir).unwrap(), b"{").unwrap();
        assert!(!graph_schema_is_current(&dir));
        assert!(matches!(
            rebuild_graph(&dir, &[], &HashMap::new(), false, None, None).unwrap(),
            RebuildOutcome::Rebuilt(_)
        ));
    })
}

#[test]
fn rebuild_graph_reuses_a_cached_fragment_at_matching_mtime() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("rebuild-cache-hit");
        let fragment = Fragment {
            defs: vec![FragDef {
                id: "A".into(),
                name: "A".into(),
                namespace: "".into(),
                kind: "class".into(),
                line: 1,
                methods: vec![],
                properties: vec![],
                fields: vec![],
                private_members: Vec::new(),
                method_returns: OrderedMap::new(),
                extension_methods: vec![],
                bases: vec![],
                type_params: vec![],
                base_generic_args: OrderedMap::new(),
                test_methods: vec![],
                property_types: OrderedMap::new(),
                field_types: OrderedMap::new(),
                method_return_args: OrderedMap::new(),
                non_public_methods: vec![],
                method_arities: OrderedMap::new(),
                method_type_arities: OrderedMap::new(),
                method_type_param_sites: OrderedMap::new(),
                method_params: OrderedMap::new(),
                override_methods: vec![],
                base_type_args: OrderedMap::new(),
                property_message_args: Vec::new(),
                array_message_bases: Vec::new(),
                delegate_signature: None,
                end_line: 1,
                start_at: None,
                end_at: None,
                explicit_overloads: crate::graph::OrderedMap::new(),
                lookup: Default::default(),
            }],
            usings: vec![],
            refs: vec![],
            names: vec![],
            registrations: vec![],
            publishes: vec![],
            handler_registrations: vec![],
            transport: vec![],
        };
        // First build: nothing cached, comes from fresh_fragments.
        let mut fresh = HashMap::new();
        fresh.insert("A.cs".to_string(), AnyFragment::Cs(fragment.clone()));
        let graph_files = vec![GraphFile {
            rel: "A.cs".to_string(),
            mtime: 111,
        }];
        let first = rebuild_graph(&dir, &graph_files, &fresh, true, None, None).unwrap();
        assert!(matches!(first, RebuildOutcome::Rebuilt(_)));

        // Second build: same mtime, EMPTY fresh_fragments -- must reuse the
        // cache, not silently drop the file from the graph.
        let empty: HashMap<String, AnyFragment> = HashMap::new();
        let second = rebuild_graph(&dir, &graph_files, &empty, true, None, None).unwrap();
        match second {
            RebuildOutcome::Rebuilt(g) => {
                assert_eq!(g.defs.len(), 1, "cached fragment must still be used")
            }
            RebuildOutcome::NotRebuilt => panic!("changed=true must always rebuild"),
        }
    })
}

// --- stats.lane: written only when the lane decision owes a record -----

#[test]
fn rebuild_graph_without_a_lane_record_writes_the_same_bytes_as_no_decision() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("rebuild-lane-absent");
        rebuild_graph(&dir, &[], &HashMap::new(), true, None, None).unwrap();
        let no_decision = fs::read(graph_json_path(&dir).unwrap()).unwrap();

        let absent = crate::semantic::decide_lane(&dir, false, &Default::default());
        assert!(absent.record().is_none());
        let outcome = rebuild_graph(&dir, &[], &HashMap::new(), true, None, Some(&absent)).unwrap();
        assert_eq!(outcome.lane(), None);
        let with_absent = fs::read(graph_json_path(&dir).unwrap()).unwrap();
        assert_eq!(with_absent, no_decision);
        assert!(!String::from_utf8(with_absent).unwrap().contains("\"lane\""));
    })
}

#[test]
fn rebuild_graph_writes_a_due_lane_record_as_the_last_stats_key() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("rebuild-lane-no-semantic");
        let decision = crate::semantic::decide_lane(&dir, true, &Default::default());
        let outcome =
            rebuild_graph(&dir, &[], &HashMap::new(), true, None, Some(&decision)).unwrap();
        let expected = LaneStats::not_applied(LaneReason::NoSemantic, None);
        assert_eq!(outcome.lane(), Some(&expected));
        let text = fs::read_to_string(graph_json_path(&dir).unwrap()).unwrap();
        assert!(
        text.contains(r#""heuristic_by_tier":{"ext":0,"guess":0},"lane":{"state":"not-applied","reason":"no-semantic"}}"#),
        "{text}"
    );
    })
}

fn rebuild_artifacts(root: &std::path::Path) -> Vec<(std::path::PathBuf, Option<Vec<u8>>)> {
    [
        graph_json_path(root).unwrap(),
        fragments_cache_path(root).unwrap(),
        fragments_index_path(root).unwrap(),
        project_units_path(root).unwrap(),
        rust_crates_path(root).unwrap(),
        transport_inputs_path(root).unwrap(),
        ts_inputs_path(root).unwrap(),
        graph_dir(root).unwrap().join("fragments-v1.json"),
    ]
    .into_iter()
    .map(|path| {
        let bytes = fs::read(&path).ok();
        (path, bytes)
    })
    .collect()
}

#[test]
fn fragment_recovery_ac_6_incomplete_builds_preserve_artifacts() {
    crate::test_process::run_test(None, || {
        for with_crates in [false, true] {
            for seeded in [false, true] {
                for late_missing in [false, true] {
                    let dir = temp_dir("incomplete-fragments");
                    let empty = AnyFragment::Ts(crate::extract::TsFragment::default());
                    if seeded {
                        let seed = HashMap::from([("missing.ts".into(), empty.clone())]);
                        rebuild_graph(
                            &dir,
                            &[GraphFile {
                                rel: "missing.ts".into(),
                                mtime: 1,
                            }],
                            &seed,
                            true,
                            None,
                            None,
                        )
                        .unwrap();
                        for path in [
                            project_units_path(&dir).unwrap(),
                            rust_crates_path(&dir).unwrap(),
                            transport_inputs_path(&dir).unwrap(),
                            ts_inputs_path(&dir).unwrap(),
                            graph_dir(&dir).unwrap().join("fragments-v1.json"),
                        ] {
                            fs::write(path, b"retained sidecar").unwrap();
                        }
                    }
                    let before = rebuild_artifacts(&dir);
                    let mut files = Vec::new();
                    if late_missing {
                        files.push(GraphFile {
                            rel: "complete.ts".into(),
                            mtime: 2,
                        });
                    }
                    files.push(GraphFile {
                        rel: "missing.ts".into(),
                        mtime: 2,
                    });
                    let fresh = HashMap::from([("complete.ts".into(), empty)]);
                    let result = if with_crates {
                        rebuild_graph_with_crates(
                            &dir, &files, &fresh, seeded, None, None, None, None, None,
                        )
                    } else {
                        rebuild_graph(&dir, &files, &fresh, seeded, None, None)
                    };
                    let error = result.unwrap_err();
                    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
                    assert!(error.to_string().contains("missing.ts"));
                    assert_eq!(rebuild_artifacts(&dir), before);
                }
            }
        }
    })
}

#[test]
fn fragment_recovery_ac_6_empty_fragments_and_empty_file_sets_are_valid() {
    crate::test_process::run_test(None, || {
        for with_crates in [false, true] {
            for with_file in [false, true] {
                let dir = temp_dir("empty-fragments");
                let files = if with_file {
                    vec![GraphFile {
                        rel: "empty.ts".into(),
                        mtime: 1,
                    }]
                } else {
                    Vec::new()
                };
                let fresh = HashMap::from([(
                    "empty.ts".into(),
                    AnyFragment::Ts(
                        crate::extract::extract_ts_file(
                            "// empty\n",
                            crate::parse::TsGrammar::Typescript,
                        )
                        .unwrap()
                        .fragment,
                    ),
                )]);
                let result = if with_crates {
                    rebuild_graph_with_crates(
                        &dir, &files, &fresh, true, None, None, None, None, None,
                    )
                } else {
                    rebuild_graph(&dir, &files, &fresh, true, None, None)
                }
                .unwrap();
                let RebuildOutcome::Rebuilt(graph) = result else {
                    panic!("expected a rebuild");
                };
                assert!(graph.defs.is_empty());
                let pair = super::super::cache::read_fragment_pair(&dir);
                assert!(pair.usable);
                assert_eq!(pair.index.len(), usize::from(with_file));
            }
        }
    })
}
