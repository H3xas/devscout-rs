use super::*;

#[test]
fn read_excludes_references_inside_the_target_declaration_span() {
    crate::test_process::run_test(None, || {
        let root = temp_repo_root("read-self-inbound");
        fs::create_dir_all(root.join("Core")).unwrap();
        fs::create_dir_all(root.join("Consumers")).unwrap();
        fs::write(
            root.join("Core/Widget.cs"),
            "namespace App;\npublic class Widget\n{\n    Widget Again() => new Widget();\n}\n",
        )
        .unwrap();
        fs::write(
            root.join("Consumers/Reader.cs"),
            "namespace App;\npublic class Reader { Widget Value; }\n",
        )
        .unwrap();
        write_manifest_fixture(&root, &["Core/Widget.cs", "Consumers/Reader.cs"]);
        let mut target = def("App.Widget", "Widget", "App", "class", "Core/Widget.cs", 2);
        target.end_line = 5;
        let graph = make_graph(
            vec![target],
            vec![
                uses_type("Core/Widget.cs", 4, "App.Widget", "Core/Widget.cs"),
                uses_type("Consumers/Reader.cs", 2, "App.Widget", "Core/Widget.cs"),
            ],
        );
        let index = load_graph_index(&graph, &root);
        let ReadResult::Resolved(model) = build_read_model(&index, "Widget") else {
            panic!("Widget must resolve")
        };
        assert_eq!(model.refs.inbound.uses_type.total, 1);
        assert_eq!(
            model.refs.inbound.uses_type.rows[0].file,
            "Consumers/Reader.cs"
        );
    })
}

// The C# extractor makes no edge from an enum body, so a hand-built graph pins
// the `enum` level: a member reference inside the enum but outside the member
// is inside `read E` and outside `read E.Member`.
#[test]
fn read_containment_ac_4_an_enum_level_edge_is_inside_the_enum_only() {
    crate::test_process::run_test(None, || {
        let root = temp_repo_root("read-enum-level");
        fs::create_dir_all(root.join("Core")).unwrap();
        fs::write(
        root.join("Core/Color.cs"),
        "namespace App;\npublic enum Color\n{\n    Red,\n    Green = Red,\n}\npublic class Paint { Color c = Color.Red; }\n",
    )
    .unwrap();
        write_manifest_fixture(&root, &["Core/Color.cs"]);
        let mut color = def("App.Color", "Color", "App", "enum", "Core/Color.cs", 2);
        color.end_line = 6;
        let mut red = def(
            "App.Color.Red",
            "Red",
            "App",
            "enum-member",
            "Core/Color.cs",
            4,
        );
        red.end_line = 4;
        let marked = |line: usize, level: Option<graph::InsideLevel>| {
            let mut edge = uses_member("Core/Color.cs", line, "App.Color.Red", "Core/Color.cs");
            if let Some(level) = level {
                *edge.inside_mut().unwrap() = graph::Inside::marked(level);
            }
            edge
        };
        let mut graph = make_graph(vec![color, red], Vec::new());
        graph.edges = vec![
            marked(5, Some(graph::InsideLevel::Enum)),
            marked(4, Some(graph::InsideLevel::Target)),
            marked(7, None),
        ];
        let index = load_graph_index(&graph, &root);
        let lines = |query: &str| {
            let ReadResult::Resolved(model) = build_read_model(&index, query) else {
                panic!("{query} must resolve")
            };
            let table = &model.refs.inbound.uses_member;
            let lines: Vec<usize> = table.rows.iter().map(|r| r.line).collect();
            (table.total, lines)
        };
        assert_eq!(lines("App.Color"), (1, vec![7]));
        let (total, mut member_lines) = lines("App.Color.Red");
        member_lines.sort_unstable();
        assert_eq!((total, member_lines), (2, vec![5, 7]));
    })
}
