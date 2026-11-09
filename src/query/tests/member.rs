use super::*;

use crate::query::json::refs_model_j;

// `impact`/`tests` have no member-shaped answer of their own (unlike
// `refs`/`read`): a member seed answers AS its unique declaring type, so
// these fixtures exercise `resolve_impact_seed`/`build_impact_model` and
// `build_tests_model` directly rather than duplicating `refs_bare_member.rs`'s
// edge-verified fallback.

fn name_row(name: &str, kind: &str, file: &str, line: usize, owner: &str) -> graph::GraphName {
    graph::GraphName {
        name: name.into(),
        kind: kind.into(),
        file: file.into(),
        line,
        owner: owner.into(),
    }
}

// `Cellar` and `Cask` both declare `Rack` (the ambiguous case); `Cellar`
// alone declares `Uncork` (the unique case) and, oddly but on purpose, a
// SECOND name row spells `Cellar` again as a method on `Sommelier` -- this is
// what a query for the bare name `Cellar` must never reach: the type ladder
// runs to completion before the member ladder is tried at all.
fn member_seed_fixture() -> (graph::Graph, crate::test_process::TestPath) {
    let mut g = make_graph(
        vec![
            def(
                "App.Store.Cellar",
                "Cellar",
                "App.Store",
                "class",
                "Store/Cellar.cs",
                3,
            ),
            def(
                "App.Store.Cask",
                "Cask",
                "App.Store",
                "class",
                "Store/Cask.cs",
                3,
            ),
            def(
                "App.Store.Sommelier",
                "Sommelier",
                "App.Store",
                "class",
                "Store/Sommelier.cs",
                3,
            ),
        ],
        vec![
            uses_member(
                "Store/Sommelier.cs",
                5,
                "App.Store.Cellar",
                "Store/Cellar.cs",
            ),
            uses_member("Store/Sommelier.cs", 6, "App.Store.Cask", "Store/Cask.cs"),
        ],
    );
    g.names = vec![
        name_row("Cellar", "class", "Store/Cellar.cs", 3, ""),
        name_row("Rack", "method", "Store/Cellar.cs", 5, "App.Store.Cellar"),
        name_row("Uncork", "method", "Store/Cellar.cs", 7, "App.Store.Cellar"),
        name_row("Cask", "class", "Store/Cask.cs", 3, ""),
        name_row("Rack", "method", "Store/Cask.cs", 5, "App.Store.Cask"),
        name_row("Sommelier", "class", "Store/Sommelier.cs", 3, ""),
        name_row(
            "Cellar",
            "method",
            "Store/Sommelier.cs",
            9,
            "App.Store.Sommelier",
        ),
    ];
    let root = temp_repo_root("member-seed");
    write_manifest_fixture(
        &root,
        &["Store/Cellar.cs", "Store/Cask.cs", "Store/Sommelier.cs"],
    );
    (g, root)
}

#[test]
fn resolve_member_seed_finds_a_unique_bare_member() {
    crate::test_process::run_test(None, || {
        let (g, root) = member_seed_fixture();
        let index = load_graph_index(&g, &root);
        assert_eq!(
            resolve_member_seed(&index, "Uncork"),
            MemberSeedResolution::Resolved("App.Store.Cellar".to_string())
        );
    })
}

#[test]
fn resolve_member_seed_lists_candidates_when_two_types_declare_the_name() {
    crate::test_process::run_test(None, || {
        let (g, root) = member_seed_fixture();
        let index = load_graph_index(&g, &root);
        let MemberSeedResolution::Ambiguous(candidates) = resolve_member_seed(&index, "Rack")
        else {
            panic!("expected Ambiguous");
        };
        let owners: Vec<&str> = candidates.iter().map(|c| c.owner.as_str()).collect();
        assert_eq!(
        owners,
        vec!["App.Store.Cellar", "App.Store.Cask"],
        "name-index order, never a bare type list: each row still carries its own file and line"
    );
        assert_eq!(candidates[0].file, "Store/Cellar.cs");
        assert_eq!(candidates[0].line, 5);
    })
}

#[test]
fn resolve_member_seed_accepts_type_dot_member_and_namespace_dot_type_dot_member() {
    crate::test_process::run_test(None, || {
        let (g, root) = member_seed_fixture();
        let index = load_graph_index(&g, &root);
        assert_eq!(
            resolve_member_seed(&index, "Cellar.Rack"),
            MemberSeedResolution::Resolved("App.Store.Cellar".to_string()),
            "Type.Member narrows the otherwise-ambiguous bare name"
        );
        assert_eq!(
            resolve_member_seed(&index, "App.Store.Cellar.Rack"),
            MemberSeedResolution::Resolved("App.Store.Cellar".to_string()),
            "Namespace.Type.Member reaches the same def"
        );
    })
}

#[test]
fn resolve_member_seed_refuses_a_qualifier_naming_the_wrong_type() {
    crate::test_process::run_test(None, || {
        let (g, root) = member_seed_fixture();
        let index = load_graph_index(&g, &root);
        assert_eq!(
            resolve_member_seed(&index, "Cask.Uncork"),
            MemberSeedResolution::NotFound,
            "Cask declares no Uncork -- the qualifier admits no owner at all"
        );
    })
}

#[test]
fn resolve_member_seed_finds_nothing_for_a_name_the_graph_does_not_hold() {
    crate::test_process::run_test(None, || {
        let (g, root) = member_seed_fixture();
        let index = load_graph_index(&g, &root);
        assert_eq!(
            resolve_member_seed(&index, "Xylophone"),
            MemberSeedResolution::NotFound
        );
    })
}

// C1: the type ladder runs to completion, and wins, before the member ladder
// is ever consulted. `Cellar` is both a type AND (via the fixture's odd
// second name row) a method name on `Sommelier`; every verb must still
// answer as the type.
#[test]
fn a_name_that_resolves_to_a_type_never_falls_through_to_the_member_ladder() {
    crate::test_process::run_test(None, || {
        let (g, root) = member_seed_fixture();
        let index = load_graph_index(&g, &root);

        match resolve_impact_seed(&index, "Cellar") {
            SeedResolution::Resolved { kind, ids } => {
                assert_eq!(kind, SeedKind::Symbol);
                assert_eq!(ids, vec!["App.Store.Cellar".to_string()]);
            }
            other => panic!("expected Resolved, got {other:?}"),
        }

        match build_tests_model(&index, "Cellar") {
            TestsResult::Resolved(model) => {
                assert_eq!(model.symbol, "App.Store.Cellar");
            }
            other => panic!("expected Resolved, got {other:?}"),
        }
    })
}

// C4: an exact member match resolves instead of a caller ever seeing a
// zero-hit "fall back to text search" note for it (the note itself is
// `cli.rs`'s job; what this pins is that resolution SUCCEEDS here, on both
// verbs that previously had no member ladder at all).
#[test]
fn impact_and_tests_answer_a_bare_member_seed_instead_of_reporting_zero_hits() {
    crate::test_process::run_test(None, || {
        let (g, root) = member_seed_fixture();
        let index = load_graph_index(&g, &root);

        let ImpactResult::Resolved(model) = build_impact_model(
            &index,
            "Uncork",
            1,
            DEFAULT_CAP,
            true,
            DEFAULT_IFACE_MAX_FANIN,
            DEFAULT_HUB_MAX_INDEGREE,
        ) else {
            panic!("a member seed with a real inbound reference must resolve, not zero-hit");
        };
        assert_eq!(model.seed_files, vec!["Store/Cellar.cs".to_string()]);

        let TestsResult::Resolved(model) = build_tests_model(&index, "Uncork") else {
            panic!("a member seed must resolve on `tests` too");
        };
        assert_eq!(model.symbol, "App.Store.Cellar");
    })
}

#[test]
fn impact_and_tests_answer_ambiguous_member_ambiguous_not_a_bare_type_list() {
    crate::test_process::run_test(None, || {
        let (g, root) = member_seed_fixture();
        let index = load_graph_index(&g, &root);

        match build_impact_model(
            &index,
            "Rack",
            1,
            DEFAULT_CAP,
            true,
            DEFAULT_IFACE_MAX_FANIN,
            DEFAULT_HUB_MAX_INDEGREE,
        ) {
            ImpactResult::MemberAmbiguous(candidates) => {
                assert_eq!(candidates.len(), 2);
            }
            other => panic!("expected MemberAmbiguous, got {other:?}"),
        }

        match build_tests_model(&index, "Rack") {
            TestsResult::MemberAmbiguous(candidates) => {
                assert_eq!(candidates.len(), 2);
            }
            other => panic!("expected MemberAmbiguous, got {other:?}"),
        }
    })
}

// `--pick`'s own re-resolution builds exactly this string and feeds it back
// in, so the seed it constructs must itself resolve the same way a caller
// typing it by hand would.
#[test]
fn qualified_seed_of_a_candidate_resolves_back_to_that_same_owner() {
    crate::test_process::run_test(None, || {
        let (g, root) = member_seed_fixture();
        let index = load_graph_index(&g, &root);
        let MemberSeedResolution::Ambiguous(candidates) = resolve_member_seed(&index, "Rack")
        else {
            panic!("expected Ambiguous");
        };
        assert_eq!(
            resolve_member_seed(&index, &qualified_seed(&candidates[0])),
            MemberSeedResolution::Resolved(candidates[0].owner.clone())
        );
    })
}

// The rule every owner language shares: a `uses-member` row needs the edge's
// own recorded member to equal the queried name, and its line to carry that
// name as a whole token. The two checks catch different things -- the recorded
// member says which read produced the edge, the token check hides an edge
// whose line moved after a source edit -- so neither one alone is the rule.

// The same `uses-member` edge, recording the member its line reads.
pub(super) fn reads(mut edge: graph::Edge, name: &str) -> graph::Edge {
    if let graph::Edge::UsesMember { member, .. } = &mut edge {
        *member = Some(name.into());
    }
    edge
}

const OWNER: &str = "App.Shapes.Widget";
const WIDGET: &str = "Shapes/Widget.cs";
const CONSUMER: &str = "Shapes/Consumer.cs";

fn widget_def() -> graph::Def {
    def(OWNER, "Widget", "App.Shapes", "class", WIDGET, 3)
}

fn widget_names() -> Vec<graph::GraphName> {
    vec![
        name_row("Widget", "class", WIDGET, 3, ""),
        name_row("Width", "method", WIDGET, 5, OWNER),
    ]
}

fn member_models(index: &GraphIndex, query: &str) -> Vec<RefsModel> {
    match build_refs_model(
        index,
        query,
        false,
        DEFAULT_CAP,
        INBOUND_CAP,
        OUTBOUND_CAP,
        false,
    ) {
        RefsResult::Members(models) => models,
        other => panic!("expected Members, got {other:?}"),
    }
}

fn consumer_root(label: &str, body: &str) -> crate::test_process::TestPath {
    let root = temp_repo_root(label);
    write_manifest_fixture(&root, &[WIDGET, CONSUMER]);
    fs::create_dir_all(root.join("Shapes")).expect("fixture dir");
    fs::write(root.join(CONSUMER), body).expect("fixture file");
    root
}

// Every line below carries `Width` as a whole token, so the token check alone
// keeps all four first edges of each pair. Only the recorded member separates
// them: each first edge records `Height`, each second edge records `Width`.
#[test]
fn member_rows_ac_3_each_edge_population_keeps_only_the_queried_member() {
    crate::test_process::run_test(None, || {
        let body = "var Width = w.Height;\n\
                var Width = w.Width;\n\
                var Width = w.Height;\n\
                w.Width = Width;\n\
                var Width = w.Height;\n\
                w.Width = Width;\n\
                var Width = w.Height;\n\
                w.Width = Width;\n";
        let root = consumer_root("member-rows-populations", body);

        let semantic = |line: usize, member: &str| {
            graph::Edge::uses_member_semantic(
                CONSUMER.into(),
                line,
                OWNER.into(),
                WIDGET.into(),
                Some(member.into()),
                graph::SemanticProvenance::Semantic,
                None,
            )
        };
        let mut graph = make_graph(
            vec![widget_def()],
            vec![
                reads(uses_member(CONSUMER, 1, OWNER, WIDGET), "Height"),
                reads(uses_member(CONSUMER, 2, OWNER, WIDGET), "Width"),
                reads(ext_uses_member(CONSUMER, 3, OWNER, WIDGET), "Height"),
                reads(ext_uses_member(CONSUMER, 4, OWNER, WIDGET), "Width"),
                reads(heuristic_uses_member(CONSUMER, 5, OWNER, WIDGET), "Height"),
                reads(heuristic_uses_member(CONSUMER, 6, OWNER, WIDGET), "Width"),
                semantic(7, "Height"),
                semantic(8, "Width"),
            ],
        );
        graph.names = widget_names();
        let index = load_graph_index(&graph, &root);

        let models = member_models(&index, "Widget.Width");
        assert_eq!(models.len(), 1);
        let rows = &models[0].inbound.uses_member.rows;
        assert_eq!(
            rows.iter().map(|r| r.line).collect::<Vec<_>>(),
            vec![2, 8, 4, 6],
            "precise and compiler-fact rows rank before the guessed tiers"
        );
        assert_eq!(
            rows.iter().map(|r| r.tier).collect::<Vec<_>>(),
            vec![
                None,
                None,
                Some(graph::HeuristicTier::Ext),
                Some(graph::HeuristicTier::Guess)
            ],
            "a kept row keeps the tier its population gives it"
        );
        assert_eq!(
            rows.iter().map(|r| r.heuristic).collect::<Vec<_>>(),
            vec![false, false, true, true]
        );
        assert_eq!(models[0].inbound.uses_member.total, 4);

        let rendered = refs_model_j(&models[0], Outcome::Hit).to_json_string();
        let json: serde_json::Value = serde_json::from_str(&rendered).expect("valid JSON");
        assert_eq!(
            json["inbound"]["uses-member"]["rows"]
                .as_array()
                .expect("rows array")
                .iter()
                .map(|r| r["why"].as_str().expect("why"))
                .collect::<Vec<_>>(),
            vec![
                "uses-member-precise",
                "uses-member-precise",
                "uses-member-ext",
                "uses-member-guess"
            ]
        );
    })
}

// A bare member seed is ambiguous only across types that keep an edge for it.
// A type whose edges all record other members answers nothing, even when its
// lines carry the queried name.
#[test]
fn member_rows_ac_4_ambiguity_rests_on_recorded_members() {
    crate::test_process::run_test(None, || {
        let root = temp_repo_root("member-rows-ambiguity");
        write_manifest_fixture(&root, &["Box/Box.cs", "Crate/Crate.cs", "Box/Consumer.cs"]);
        fs::create_dir_all(root.join("Box")).expect("fixture dir");
        fs::create_dir_all(root.join("Crate")).expect("fixture dir");
        fs::write(
            root.join("Box/Consumer.cs"),
            "var Size = b.Width;\n\
         b.Size.ToString();\n\
         var Size = c.Width;\n",
        )
        .expect("fixture file");

        let mut graph = make_graph(
            vec![
                def("App.Box.Box", "Box", "App.Box", "class", "Box/Box.cs", 3),
                def(
                    "App.Crate.Crate",
                    "Crate",
                    "App.Crate",
                    "class",
                    "Crate/Crate.cs",
                    3,
                ),
            ],
            vec![
                reads(
                    uses_member("Box/Consumer.cs", 1, "App.Box.Box", "Box/Box.cs"),
                    "Width",
                ),
                reads(
                    uses_member("Box/Consumer.cs", 2, "App.Box.Box", "Box/Box.cs"),
                    "Size",
                ),
                reads(
                    uses_member("Box/Consumer.cs", 3, "App.Crate.Crate", "Crate/Crate.cs"),
                    "Width",
                ),
            ],
        );
        graph.names = vec![
            name_row("Box", "class", "Box/Box.cs", 3, ""),
            name_row("Size", "method", "Box/Box.cs", 5, "App.Box.Box"),
            name_row("Crate", "class", "Crate/Crate.cs", 3, ""),
            name_row("Size", "method", "Crate/Crate.cs", 5, "App.Crate.Crate"),
        ];
        let index = load_graph_index(&graph, &root);

        let models = member_models(&index, "Size");
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "App.Box.Box.Size");
        assert_eq!(
            models[0]
                .inbound
                .uses_member
                .rows
                .iter()
                .map(|r| r.line)
                .collect::<Vec<_>>(),
            vec![2]
        );
    })
}

#[test]
fn member_rows_ac_5_a_recorded_member_off_its_line_gives_no_row() {
    crate::test_process::run_test(None, || {
        let root = consumer_root("member-rows-off-line", "var Area = w.Extent;\n");
        let mut graph = make_graph(
            vec![widget_def()],
            vec![reads(uses_member(CONSUMER, 1, OWNER, WIDGET), "Width")],
        );
        graph.names = widget_names();
        let index = load_graph_index(&graph, &root);

        let models = member_models(&index, "Widget.Width");
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].inbound.uses_member.total, 0);
        assert!(models[0].inbound.uses_member.rows.is_empty());
    })
}

#[test]
fn member_rows_ac_5_an_edge_with_no_recorded_member_gives_no_row() {
    crate::test_process::run_test(None, || {
        let root = consumer_root("member-rows-no-member", "var area = w.Width;\n");
        let mut graph = make_graph(
            vec![widget_def()],
            vec![uses_member(CONSUMER, 1, OWNER, WIDGET)],
        );
        graph.names = widget_names();
        let index = load_graph_index(&graph, &root);

        let models = member_models(&index, "Widget.Width");
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].inbound.uses_member.total, 0);
        assert!(models[0].inbound.uses_member.rows.is_empty());
    })
}
