use super::*;

fn ts_def(file: &str, name: &str) -> graph::Def {
    def(&format!("{file}#{name}"), name, "", "function", file, 1)
}

fn call(from: &str, line: usize, to_file: &str, name: &str) -> graph::Edge {
    graph::Edge::Call {
        from_file: from.into(),
        from_line: line,
        to: format!("{to_file}#{name}"),
        to_file: to_file.into(),
        inside: Default::default(),
    }
}

fn jsx_use(from: &str, line: usize, to_file: &str, name: &str) -> graph::Edge {
    graph::Edge::JsxUse {
        from_file: from.into(),
        from_line: line,
        to: format!("{to_file}#{name}"),
        to_file: to_file.into(),
        inside: Default::default(),
    }
}

fn dispatch_edge(from: &str, line: usize, to_file: &str, name: &str) -> graph::Edge {
    graph::Edge::Dispatch {
        from_file: from.into(),
        from_line: line,
        to: format!("{to_file}#{name}"),
        to_file: to_file.into(),
        inside: Default::default(),
    }
}

fn import(from: &str, line: usize, to_file: &str, bound: &[&str]) -> graph::Edge {
    graph::Edge::Import {
        from_file: from.into(),
        from_line: line,
        target: "./x".into(),
        to_file: to_file.into(),
        via: None,
        bound_defs: bound.iter().map(|n| format!("{to_file}#{n}")).collect(),
        inside: Default::default(),
    }
}

fn graph_and_root(label: &str) -> (graph::Graph, crate::test_process::TestPath) {
    let defs = vec![ts_def("lib/a.ts", "alpha"), ts_def("lib/a.ts", "beta")];
    let edges = vec![
        call("app/one.ts", 3, "lib/a.ts", "alpha"),
        jsx_use("app/two.tsx", 4, "lib/a.ts", "alpha"),
        dispatch_edge("app/three.ts", 5, "lib/a.ts", "beta"),
        import("app/one.ts", 1, "lib/a.ts", &["alpha", "beta"]),
        import("app/ns.ts", 1, "lib/a.ts", &[]),
        call("app/four.js", 2, "lib/a.ts", "beta"),
    ];
    let root = stage4_root(&defs, &edges, label);
    (make_graph(defs, edges), root)
}

#[test]
fn each_ts_kind_is_admitted_inbound_under_its_definition_and_outbound_under_its_file() {
    crate::test_process::run_test(None, || {
        let (g, root) = graph_and_root("ts-admission");
        let index = load_graph_index(&g, &root);
        let alpha = &index.inbound["lib/a.ts#alpha"].ts;
        assert_eq!(
            (&alpha.call, &alpha.jsx_use, &alpha.dispatch, &alpha.import),
            (&vec![0], &vec![1], &vec![], &vec![3])
        );
        let beta = &index.inbound["lib/a.ts#beta"].ts;
        assert_eq!(
            (&beta.call, &beta.dispatch, &beta.import),
            (&vec![5], &vec![2], &vec![3]),
            "a JavaScript caller is admitted like any other"
        );
        let one = &index.outbound_by_file["app/one.ts"].ts;
        assert_eq!((&one.call, &one.import), (&vec![0], &vec![3]));
        assert_eq!(
            index.outbound_by_file["app/one.ts"].uses_member,
            Vec::<usize>::new()
        );
    })
}

#[test]
fn an_import_binding_no_definition_is_not_admitted() {
    crate::test_process::run_test(None, || {
        let (g, root) = graph_and_root("ts-unbound-import");
        let index = load_graph_index(&g, &root);
        assert!(
            !index.outbound_by_file.contains_key("app/ns.ts"),
            "a namespace import earns no adjacency"
        );
        assert!(index
            .inbound
            .values()
            .all(|entry| !entry.ts.import.contains(&4)));
    })
}

#[test]
fn no_dispatch_no_guess_and_no_bus_leave_the_ts_adjacency_alone() {
    crate::test_process::run_test(None, || {
        let (g, root) = graph_and_root("ts-flags");
        let full = load_graph_index(&g, &root);
        for opts in [
            IndexOptions {
                include_dispatch: false,
                ..IndexOptions::default()
            },
            IndexOptions {
                include_guesses: false,
                ..IndexOptions::default()
            },
            IndexOptions {
                include_bus: false,
                ..IndexOptions::default()
            },
        ] {
            let narrowed = load_graph_index_with(&g, &root, opts);
            for id in ["lib/a.ts#alpha", "lib/a.ts#beta"] {
                assert_eq!(
                    narrowed.inbound[id].ts.lists(),
                    full.inbound[id].ts.lists(),
                    "{opts:?} changed {id}"
                );
            }
        }
    })
}

#[test]
fn admitted_ts_edges_count_toward_the_hub_indegree_and_unbound_imports_do_not() {
    crate::test_process::run_test(None, || {
        let (g, root) = graph_and_root("ts-hub");
        let index = load_graph_index(&g, &root);
        assert_eq!(
            index.hub_indegree.get("lib/a.ts").copied(),
            Some(4),
            "one, two, three and four reference it; the namespace-only file does not"
        );
    })
}

#[test]
fn nested_declarations_ac_8_value_use_alone_drives_tables_and_traversal() {
    crate::test_process::run_test(None, || {
        let defs = vec![
            ts_def("lib/value.ts", "value"),
            ts_def("app/bridge.ts", "bridge"),
        ];
        let edges = vec![
            graph::Edge::ts_reference(
                "value-use",
                "app/bridge.ts".into(),
                3,
                "lib/value.ts#value".into(),
                "lib/value.ts".into(),
            )
            .unwrap(),
            graph::Edge::ts_reference(
                "value-use",
                "app/value.test.ts".into(),
                7,
                "app/bridge.ts#bridge".into(),
                "app/bridge.ts".into(),
            )
            .unwrap(),
            graph::Edge::ts_reference(
                "value-use",
                "app/direct.test.ts".into(),
                9,
                "lib/value.ts#value".into(),
                "lib/value.ts".into(),
            )
            .unwrap(),
        ];
        let root = stage4_root(&defs, &edges, "value-dependency");
        let serialized = serde_json::to_vec(&make_graph(defs, edges)).unwrap();
        let g: graph::Graph = serde_json::from_slice(&serialized).unwrap();
        let index = load_graph_index(&g, &root);
        let RefsResult::Resolved(model) = build_refs_model(
            &index,
            "value",
            true,
            DEFAULT_CAP,
            INBOUND_CAP,
            OUTBOUND_CAP,
            false,
        ) else {
            panic!("unresolved")
        };
        assert_eq!(model.inbound.ts.value_use.total, 2);
        assert_eq!(model.inbound.ts.call.total, 0);
        assert!(json::refs_model_to_json(&model).contains("\"why\":\"value-use\""));
        assert_eq!(model.inbound.ts.value_use.rows[0].line, 3);
        let tests = build_tests_model(&index, "value");
        let text = format!("{tests:?}");
        assert!(text.contains("app/direct.test.ts"), "{text}");
        let impact = build_impact_model(&index, "value", 2, DEFAULT_CAP, false, 100, 1000);
        let text = format!("{impact:?}");
        assert!(
            text.contains("app/value.test.ts") && text.contains("ValueUse"),
            "{text}"
        );
    });
}
