use super::*;

use crate::query::json::refs_model_j;

// The rule every owner language shares: a `uses-member` row needs the edge's
// own recorded member to equal the queried name, and its line to carry that
// name as a whole token. The two checks catch different things -- the recorded
// member says which read produced the edge, the token check hides an edge
// whose line moved after a source edit -- so neither one alone is the rule.

const OWNER: &str = "App.Shapes.Widget";
const WIDGET: &str = "Shapes/Widget.cs";
const CONSUMER: &str = "Shapes/Consumer.cs";

fn widget_def() -> graph::Def {
    def(OWNER, "Widget", "App.Shapes", "class", WIDGET, 3)
}

fn name_row(name: &str, kind: &str, file: &str, line: usize, owner: &str) -> graph::GraphName {
    graph::GraphName {
        name: name.into(),
        kind: kind.into(),
        file: file.into(),
        line,
        owner: owner.into(),
    }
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

fn consumer_root(label: &str, body: &str) -> PathBuf {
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
}

// A bare member seed is ambiguous only across types that keep an edge for it.
// A type whose edges all record other members answers nothing, even when its
// lines carry the queried name.
#[test]
fn member_rows_ac_4_ambiguity_rests_on_recorded_members() {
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
}

#[test]
fn member_rows_ac_5_a_recorded_member_off_its_line_gives_no_row() {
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
}

#[test]
fn member_rows_ac_5_an_edge_with_no_recorded_member_gives_no_row() {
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
}
