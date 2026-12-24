use super::*;

fn implements_edge(from_file: &str, from_line: usize, to: &str, to_file: &str) -> graph::Edge {
    graph::Edge::Implements {
        from_file: from_file.into(),
        from_line,
        to: to.into(),
        to_file: to_file.into(),
        member: None,
        inside: Default::default(),
    }
}

fn member_implements_edge(
    from_file: &str,
    from_line: usize,
    to: &str,
    to_file: &str,
    member: &str,
) -> graph::Edge {
    graph::Edge::Implements {
        from_file: from_file.into(),
        from_line,
        to: to.into(),
        to_file: to_file.into(),
        member: Some(member.into()),
        inside: Default::default(),
    }
}

// One interface (`IContract`, called by `Consumers/Caller.cs`) and one
// registered implementation (`Widget`), plus the type-level and
// member-level `implements` edges the resolver would have produced for it.
fn dispatch_fixture_graph() -> graph::Graph {
    make_graph(
        vec![
            def(
                "App.Dispatch.IContract",
                "IContract",
                "App.Dispatch",
                "interface",
                "Widgets/IContract.cs",
                3,
            ),
            def(
                "App.Dispatch.Widget",
                "Widget",
                "App.Dispatch",
                "class",
                "Widgets/Widget.cs",
                5,
            ),
            def(
                "App.Dispatch.Caller",
                "Caller",
                "App.Dispatch",
                "class",
                "Consumers/Caller.cs",
                3,
            ),
        ],
        vec![
            implements_edge(
                "Widgets/Widget.cs",
                5,
                "App.Dispatch.IContract",
                "Widgets/IContract.cs",
            ),
            member_implements_edge(
                "Widgets/Widget.cs",
                5,
                "App.Dispatch.IContract",
                "Widgets/IContract.cs",
                "Handle",
            ),
            uses_member(
                "Consumers/Caller.cs",
                8,
                "App.Dispatch.IContract",
                "Widgets/IContract.cs",
            ),
        ],
    )
}

fn dispatch_fixture_root() -> crate::test_process::TestPath {
    let root = temp_repo_root("dispatch");
    write_manifest_fixture(
        &root,
        &[
            "Widgets/IContract.cs",
            "Widgets/Widget.cs",
            "Consumers/Caller.cs",
        ],
    );
    root
}

// --- refs/impact/tests expand through the new edges by default -----------

#[test]
fn refs_on_the_service_interface_lists_its_implementation_by_default() {
    crate::test_process::run_test(None, || {
        let g = dispatch_fixture_graph();
        let root = dispatch_fixture_root();
        let index = load_graph_index(&g, &root);
        let model = match build_refs_model(
            &index,
            "IContract",
            false,
            DEFAULT_CAP,
            INBOUND_CAP,
            OUTBOUND_CAP,
            false,
        ) {
            RefsResult::Resolved(m) => m,
            other => panic!("expected a resolved refs model, got {other:?}"),
        };
        // Both the type-level fact (registration-driven) and the member-level
        // fact (the `Handle` method satisfying the interface) land here -- the
        // same `implements` kind, one row each, both at the implementation's own
        // site.
        assert_eq!(model.inbound.implements.total, 2);
        assert!(model
            .inbound
            .implements
            .rows
            .iter()
            .all(|r| r.file == "Widgets/Widget.cs"));
    })
}

#[test]
fn impact_on_a_registered_implementation_reaches_the_interfaces_callers() {
    crate::test_process::run_test(None, || {
        let g = dispatch_fixture_graph();
        let root = dispatch_fixture_root();
        let index = load_graph_index(&g, &root);
        let model = match build_impact_model(
            &index,
            "Widgets/Widget.cs",
            DEFAULT_HOPS,
            DEFAULT_CAP,
            true,
            DEFAULT_IFACE_MAX_FANIN,
            crate::query::DEFAULT_HUB_MAX_INDEGREE,
        ) {
            ImpactResult::Resolved(m) => m,
            other => panic!("expected a resolved impact model, got {other:?}"),
        };
        assert!(
            model.rows.iter().any(|r| r.file == "Consumers/Caller.cs"),
            "the widened interface hop must reach IContract's own caller: {model:?}"
        );
    })
}

#[test]
fn tests_expands_through_a_member_level_implements_edge() {
    crate::test_process::run_test(None, || {
        let root = temp_repo_root("dispatch-tests");
        write_manifest_fixture(
            &root,
            &[
                "Widgets/IContract.cs",
                "Widgets/Widget.cs",
                "tests/WidgetTests.cs",
            ],
        );
        let mut widget_tests = test_def(
            "App.Dispatch.Tests.WidgetTests",
            "WidgetTests",
            "tests/WidgetTests.cs",
            3,
            &["Handles"],
        );
        widget_tests.namespace = "App.Dispatch.Tests".to_string();
        let g = make_graph(
            vec![
                def(
                    "App.Dispatch.IContract",
                    "IContract",
                    "App.Dispatch",
                    "interface",
                    "Widgets/IContract.cs",
                    3,
                ),
                widget_tests,
            ],
            vec![member_implements_edge(
                "tests/WidgetTests.cs",
                3,
                "App.Dispatch.IContract",
                "Widgets/IContract.cs",
                "Handle",
            )],
        );
        let index = load_graph_index(&g, &root);
        let model = match build_tests_model(&index, "IContract") {
            TestsResult::Resolved(m) => m,
            other => panic!("expected a resolved tests model, got {other:?}"),
        };
        assert_eq!(model.test_file_count, 1);
        assert_eq!(model.rows[0].file, "tests/WidgetTests.cs");
    })
}

// --- `--no-dispatch` restores the pre-change answer ---------------------

#[test]
fn no_dispatch_excludes_implements_edges_from_refs_and_the_impact_interface_hop() {
    crate::test_process::run_test(None, || {
        let g = dispatch_fixture_graph();
        let root = dispatch_fixture_root();
        let narrowed = load_graph_index_with(
            &g,
            &root,
            IndexOptions {
                include_guesses: true,
                include_dispatch: false,
                include_bus: true,
            },
        );

        let model = match build_refs_model(
            &narrowed,
            "IContract",
            false,
            DEFAULT_CAP,
            INBOUND_CAP,
            OUTBOUND_CAP,
            false,
        ) {
            RefsResult::Resolved(m) => m,
            other => panic!("expected a resolved refs model, got {other:?}"),
        };
        assert_eq!(
            model.inbound.implements.total, 0,
            "--no-dispatch must suppress the implements table entirely"
        );

        let impact_model = match build_impact_model(
            &narrowed,
            "Widgets/Widget.cs",
            DEFAULT_HOPS,
            DEFAULT_CAP,
            true,
            DEFAULT_IFACE_MAX_FANIN,
            crate::query::DEFAULT_HUB_MAX_INDEGREE,
        ) {
            ImpactResult::Resolved(m) => m,
            ImpactResult::NotFound { .. } => return,
            other => panic!("expected resolved or not-found, got {other:?}"),
        };
        assert!(
            !impact_model
                .rows
                .iter()
                .any(|r| r.file == "Consumers/Caller.cs"),
            "--no-dispatch must remove the widening the implements edge provided: {impact_model:?}"
        );
    })
}

fn interface_callers_graph() -> graph::Graph {
    let mut g = dispatch_fixture_graph();
    for (owner, file, line) in [
        ("App.Dispatch.Widget", "Widgets/Widget.cs", 7),
        ("App.Dispatch.IContract", "Widgets/IContract.cs", 5),
    ] {
        g.names.push(graph::GraphName {
            name: "Handle".into(),
            kind: "method".into(),
            file: file.into(),
            line,
            owner: owner.into(),
        });
    }
    if let graph::Edge::UsesMember { member, .. } = &mut g.edges[2] {
        *member = Some("Handle".into());
    }
    g
}

fn interface_callers_root() -> crate::test_process::TestPath {
    let root = dispatch_fixture_root();
    fs::create_dir_all(root.join("Consumers")).unwrap();
    fs::write(
        root.join("Consumers/Caller.cs"),
        "\n\n\n\n\n\n\ncontract.Handle();\n",
    )
    .unwrap();
    root
}

fn interface_answer(index: &GraphIndex, cap: usize, all: bool) -> RefsModel {
    match build_refs_model(
        index,
        "Widget.Handle",
        false,
        DEFAULT_CAP,
        cap,
        OUTBOUND_CAP,
        all,
    ) {
        RefsResult::Members(mut m) => m.remove(0),
        other => panic!("{other:?}"),
    }
}

#[test]
fn interface_callers_ac_1_query_preserves_direct_answer_and_declared_sites() {
    crate::test_process::run_test(None, || {
        let root = interface_callers_root();
        let g = interface_callers_graph();
        let index = load_graph_index(&g, &root);
        let m = interface_answer(&index, 30, false);
        assert_eq!(m.inbound.uses_member.total, 0);
        assert_eq!(
            m.sites,
            vec![DefSite {
                file: "Widgets/Widget.cs".into(),
                line: 7,
                stale: false
            }]
        );
        let group = &m.interface_callers[0];
        assert_eq!(group.interface_member, "App.Dispatch.IContract.Handle");
        assert_eq!(
            group.sites,
            vec![DefSite {
                file: "Widgets/IContract.cs".into(),
                line: 5,
                stale: false
            }]
        );
        assert_eq!(group.callers.rows[0].source, "contract.Handle();");
        assert_eq!(group.callers.rows[0].line, 8);
        assert!(matches!(
            build_read_model(&index, "Widget.Handle"),
            ReadResult::Members(_)
        ));
    })
}

#[test]
fn interface_callers_ac_2_unattributable_relations_never_infer_counterparts() {
    crate::test_process::run_test(None, || {
        let root = interface_callers_root();
        for mode in 0..8 {
            let mut g = interface_callers_graph();
            match mode {
                0 => {
                    if let graph::Edge::Implements { from_line, .. } = &mut g.edges[1] {
                        *from_line = 9;
                    }
                }
                1 => {
                    if let graph::Edge::Implements { member, .. } = &mut g.edges[1] {
                        *member = None;
                    }
                }
                2 => {
                    if let graph::Edge::Implements { member, .. } = &mut g.edges[1] {
                        *member = Some("Other".into());
                    }
                }
                3 => {
                    if let graph::Edge::Implements { to_file, .. } = &mut g.edges[1] {
                        *to_file = "Missing.cs".into();
                    }
                }
                4 => {
                    g.names.retain(|n| n.owner != "App.Dispatch.IContract");
                }
                5 => {
                    g.defs[0].kind = "class".into();
                }
                6 => {
                    g.defs.push(def(
                        "Other.Widget",
                        "Widget",
                        "Other",
                        "class",
                        "Widgets/Widget.cs",
                        5,
                    ));
                }
                7 => {
                    g.edges.remove(1);
                }
                _ => unreachable!(),
            }
            let index = load_graph_index(&g, &root);
            assert!(
                interface_answer(&index, 30, false)
                    .interface_callers
                    .is_empty(),
                "mode {mode}"
            );
        }
    })
}

#[test]
fn interface_callers_ac_3_filtered_adjacency_keeps_caller_evidence_tiers() {
    crate::test_process::run_test(None, || {
        let root = interface_callers_root();
        let mut g = interface_callers_graph();
        for tier in [
            Some(graph::HeuristicTier::Ext),
            Some(graph::HeuristicTier::Guess),
            None,
        ] {
            let mut e = heuristic_uses_member(
                "Consumers/Caller.cs",
                8,
                "App.Dispatch.IContract",
                "Widgets/IContract.cs",
            );
            if let graph::Edge::UsesMember {
                member, tier: t, ..
            } = &mut e
            {
                *member = Some("Handle".into());
                *t = tier;
            }
            g.edges.push(e);
        }
        let all = load_graph_index(&g, &root);
        assert_eq!(
            interface_answer(&all, 30, false).possible_caller_counts(),
            (4, 4, 0)
        );
        let narrow = load_graph_index_with(
            &g,
            &root,
            IndexOptions {
                include_guesses: false,
                ..Default::default()
            },
        );
        let m = interface_answer(&narrow, 30, false);
        assert_eq!(m.possible_caller_counts(), (2, 2, 0));
        let rows = &m.interface_callers[0].callers.rows;
        assert!(!rows[0].heuristic);
        assert_eq!(rows[1].tier, Some(graph::HeuristicTier::Ext));
        assert!(rows[1].heuristic);
        let off = load_graph_index_with(
            &g,
            &root,
            IndexOptions {
                include_dispatch: false,
                ..Default::default()
            },
        );
        assert!(interface_answer(&off, 30, false)
            .interface_callers
            .is_empty());
    })
}

#[test]
fn interface_callers_ac_4_one_separate_budget_preserves_occurrences_and_relation_deduplication() {
    crate::test_process::run_test(None, || {
        let root = interface_callers_root();
        let mut g = interface_callers_graph();
        g.defs.push(def(
            "App.Dispatch.IAlarm",
            "IAlarm",
            "App.Dispatch",
            "interface",
            "Widgets/IAlarm.cs",
            1,
        ));
        g.names.push(graph::GraphName {
            name: "Handle".into(),
            kind: "method".into(),
            file: "Widgets/IAlarm.cs".into(),
            line: 2,
            owner: "App.Dispatch.IAlarm".into(),
        });
        g.edges.push(member_implements_edge(
            "Widgets/Widget.cs",
            5,
            "App.Dispatch.IAlarm",
            "Widgets/IAlarm.cs",
            "Handle",
        ));
        g.edges.push(g.edges[1].clone());
        g.edges.push(g.edges[2].clone());
        let mut alarm = g.edges[2].clone();
        if let graph::Edge::UsesMember { to, to_file, .. } = &mut alarm {
            *to = "App.Dispatch.IAlarm".into();
            *to_file = "Widgets/IAlarm.cs".into();
        }
        g.edges.push(alarm);
        let mut direct = g.edges[2].clone();
        if let graph::Edge::UsesMember { to, to_file, .. } = &mut direct {
            *to = "App.Dispatch.Widget".into();
            *to_file = "Widgets/Widget.cs".into();
        }
        g.edges.push(direct);
        let index = load_graph_index(&g, &root);
        for cap in [0, 1, 2, 3] {
            let m = interface_answer(&index, cap, false);
            assert_eq!(m.possible_caller_counts(), (3, cap, 3 - cap));
            assert_eq!(m.inbound.uses_member.total, 1);
            assert_eq!(m.inbound.uses_member.rows.len(), cap.min(1));
            assert_eq!(m.interface_callers.len(), 2);
            assert_eq!(
                m.interface_callers[0].interface_member,
                "App.Dispatch.IAlarm.Handle"
            );
            for g in &m.interface_callers {
                assert_eq!(g.callers.total, g.callers.rows.len() + g.callers.dropped);
            }
        }
        let m = interface_answer(&index, 0, true);
        assert_eq!(m.possible_caller_counts(), (3, 3, 0));
        assert_eq!(m.inbound.uses_member.rows.len(), 0);
        let rows = &m.interface_callers[1].callers.rows;
        assert_eq!(rows.len(), 2);
        assert_ne!(rows[0].occurrence_index, rows[1].occurrence_index);
        let picked = pick_refs(
            &index,
            &PickedSeed::Member(MemberCandidate {
                owner: "App.Dispatch.Widget".into(),
                name: "Handle".into(),
                file: "Widgets/Widget.cs".into(),
                line: 7,
            }),
            false,
            DEFAULT_CAP,
            0,
            OUTBOUND_CAP,
            true,
        );
        let RefsResult::Members(picked) = picked else {
            panic!("{picked:?}");
        };
        assert_eq!(picked[0].possible_caller_counts(), (3, 3, 0));
    })
}

#[test]
fn interface_callers_ac_5_serialization_is_additive_and_possibility_is_not_a_guess() {
    crate::test_process::run_test(None, || {
        let root = interface_callers_root();
        let g = interface_callers_graph();
        let index = load_graph_index(&g, &root);
        let m = interface_answer(&index, 30, false);
        let json = crate::query::json::refs_model_to_json(&m);
        assert!(json.contains("\"possible\":true"));
        assert!(!json.contains("\"heuristic\":true"));
        assert!(json.find("\"interfaceCallers\"").unwrap() > json.find("\"manifestGap\"").unwrap());
        assert!(json.find("\"interfaceCallers\"").unwrap() < json.find("\"outcome\"").unwrap());
        assert_eq!(m.possible_caller_counts(), (1, 1, 0));
        for text in [
            crate::render::render_refs_text(&m),
            crate::render::render_refs_compact(&m),
        ] {
            assert!(text.contains("0 direct inbound"), "{text}");
            assert!(
                text.contains("possible callers summary: total=1 shown=1 dropped=0"),
                "{text}"
            );
        }
    })
}

#[test]
fn interface_callers_ac_2_projection_cannot_resolve_an_ambiguous_seed() {
    crate::test_process::run_test(None, || {
        let root = interface_callers_root();
        let mut g = interface_callers_graph();
        g.defs.push(def(
            "Other.Widget",
            "Widget",
            "Other",
            "class",
            "Other.cs",
            1,
        ));
        g.names.push(graph::GraphName {
            name: "Handle".into(),
            kind: "method".into(),
            file: "Other.cs".into(),
            line: 2,
            owner: "Other.Widget".into(),
        });
        let mut previous = None;
        for include_dispatch in [true, false] {
            let index = load_graph_index_with(
                &g,
                &root,
                IndexOptions {
                    include_dispatch,
                    ..Default::default()
                },
            );
            let result = build_refs_model(
                &index,
                "Widget.Handle",
                false,
                DEFAULT_CAP,
                30,
                OUTBOUND_CAP,
                false,
            );
            let RefsResult::MemberAmbiguous(candidates) = result else {
                panic!("{result:?}");
            };
            assert_eq!(candidates.len(), 2);
            if let Some(previous) = previous {
                assert_eq!(candidates, previous);
            }
            previous = Some(candidates);
        }
    })
}

#[test]
fn interface_callers_ac_2_missing_or_changed_caller_source_never_becomes_evidence() {
    crate::test_process::run_test(None, || {
        let root = interface_callers_root();
        let g = interface_callers_graph();
        let index = load_graph_index(&g, &root);
        fs::write(
            root.join("Consumers/Caller.cs"),
            "\n\n\n\n\n\n\ncontract.HandleExtra();\n",
        )
        .unwrap();
        let m = interface_answer(&index, 30, false);
        assert_eq!(m.interface_callers.len(), 1);
        assert_eq!(m.possible_caller_counts(), (0, 0, 0));
        fs::remove_file(root.join("Consumers/Caller.cs")).unwrap();
        assert_eq!(
            interface_answer(&index, 30, false).possible_caller_counts(),
            (0, 0, 0)
        );
    })
}
