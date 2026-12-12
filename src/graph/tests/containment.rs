use super::*;
use crate::extract::{Extent, Point};

fn row(id: &str, kind: &str, file: &str, lines: (usize, usize), extent: Option<Extent>) -> Def {
    Def {
        id: id.to_string(),
        name: id.rsplit(['.', '#']).next().unwrap().to_string(),
        namespace: String::new(),
        kind: kind.to_string(),
        file: file.to_string(),
        line: lines.0,
        methods: Vec::new(),
        test_methods: Vec::new(),
        also_in: Vec::new(),
        end_line: lines.1,
        local: false,
        extent: BuildOnly(extent),
    }
}

fn span(start: (usize, usize), end: (usize, usize)) -> Option<Extent> {
    Some(Extent {
        start: Point(start.0, start.1),
        end: Point(end.0, end.1),
    })
}

fn call(file: &str, line: usize, to: &str, to_file: &str, points: &[(usize, usize)]) -> Edge {
    let mut edge = Edge::Call {
        from_file: file.to_string(),
        from_line: line,
        to: to.to_string(),
        to_file: to_file.to_string(),
        inside: Inside::default(),
    };
    let inside = edge.inside_mut().unwrap();
    for &(row, column) in points {
        inside.absorb(&Inside::at(Some(Point(row, column))));
    }
    edge
}

fn graph(defs: Vec<Def>, edges: Vec<Edge>) -> Graph {
    Graph {
        schema_version: GRAPH_SCHEMA_VERSION,
        built_at_head: None,
        defs,
        edges,
        stats: serde_json::from_str(
            r#"{"def_count":0,"file_count":0,"edges_by_kind":{"inherits":0,"uses-type":0,"imports":0,"uses-member":0,"ctor-di":0},"ambiguous_count":0,"ambiguous_pct":0,"unresolved_external_count":0}"#,
        )
        .unwrap(),
        names: Vec::new(),
        units: Vec::new(),
        unresolved_imports: Vec::new(),
        transport: Vec::new(),
        template_unsupported: Vec::new(),
        external_type_uses: Vec::new(),
    }
}

fn levels(g: &Graph) -> Vec<Option<InsideLevel>> {
    g.edges
        .iter()
        .map(|e| e.inside().and_then(Inside::level))
        .collect()
}

#[test]
fn read_containment_ac_5_the_start_point_is_inside_and_the_end_point_is_not() {
    crate::test_process::run_test(None, || {
        let extent = span((0, 10), (0, 40)).unwrap();
        assert!(extent.contains(Point(0, 10)));
        assert!(extent.contains(Point(0, 39)));
        assert!(!extent.contains(Point(0, 40)));
        assert!(!extent.contains(Point(0, 9)));
        assert!(extent.contains(Point(0, 20)));
    })
}

#[test]
fn read_containment_ac_5_points_decide_and_the_outermost_point_wins() {
    crate::test_process::run_test(None, || {
        let target = row(
            "a.js#one",
            "function",
            "a.js",
            (1, 1),
            span((0, 7), (0, 30)),
        );
        let mut g = graph(
            vec![target],
            vec![
                call("a.js", 1, "a.js#one", "a.js", &[(0, 7)]),
                call("a.js", 1, "a.js#one", "a.js", &[(0, 30)]),
                call("a.js", 1, "a.js#one", "a.js", &[(0, 12), (0, 50)]),
                call("a.js", 1, "a.js#one", "a.js", &[(0, 12), (0, 13)]),
            ],
        );
        mark_inside(&mut g);
        assert_eq!(
            levels(&g),
            vec![
                Some(InsideLevel::Target),
                None,
                None,
                Some(InsideLevel::Target)
            ]
        );
    })
}

#[test]
fn read_containment_ac_5_a_cross_file_edge_or_an_unknown_target_stays_unmarked() {
    crate::test_process::run_test(None, || {
        let target = row("a.js#one", "function", "a.js", (1, 3), span((0, 0), (2, 1)));
        let mut g = graph(
            vec![target],
            vec![
                call("b.js", 1, "a.js#one", "a.js", &[(0, 5)]),
                call("b.js", 2, "a.js#one", "a.js", &[]),
                call("a.js", 2, "a.js#missing", "a.js", &[(1, 2)]),
            ],
        );
        mark_inside(&mut g);
        assert_eq!(levels(&g), vec![None, None, None]);
    })
}

#[test]
fn read_containment_ac_5_without_points_or_an_extent_the_line_rule_applies() {
    crate::test_process::run_test(None, || {
        let with_extent = row("a.js#one", "function", "a.js", (2, 4), span((1, 0), (3, 1)));
        let without_extent = row("a.js#two", "function", "a.js", (6, 6), None);
        let mut g = graph(
            vec![with_extent, without_extent],
            vec![
                call("a.js", 3, "a.js#one", "a.js", &[]),
                call("a.js", 5, "a.js#one", "a.js", &[]),
                call("a.js", 6, "a.js#two", "a.js", &[(5, 40)]),
                call("a.js", 7, "a.js#two", "a.js", &[(6, 0)]),
            ],
        );
        mark_inside(&mut g);
        assert_eq!(
            levels(&g),
            vec![
                Some(InsideLevel::Target),
                None,
                Some(InsideLevel::Target),
                None
            ]
        );
    })
}

fn uses_member(line: usize, to: &str, points: &[(usize, usize)]) -> Edge {
    let mut edge = Edge::uses_member(
        "E.cs".to_string(),
        line,
        to.to_string(),
        "E.cs".to_string(),
        None,
        None,
    );
    let inside = edge.inside_mut().unwrap();
    for &(row, column) in points {
        inside.absorb(&Inside::at(Some(Point(row, column))));
    }
    edge
}

#[test]
fn read_containment_ac_4_a_member_reference_inside_the_enum_gets_the_enum_level() {
    crate::test_process::run_test(None, || {
        let color = row("N.Color", "enum", "E.cs", (1, 5), span((0, 0), (4, 1)));
        let red = row(
            "N.Color.Red",
            "enum-member",
            "E.cs",
            (2, 2),
            span((1, 4), (1, 7)),
        );
        let mut g = graph(
            vec![color, red],
            vec![
                uses_member(2, "N.Color.Red", &[(1, 5)]),
                uses_member(3, "N.Color.Red", &[(2, 12)]),
                uses_member(6, "N.Color.Red", &[(5, 20)]),
                uses_member(3, "N.Color.Red", &[]),
                uses_member(2, "N.Color.Red", &[]),
                uses_member(6, "N.Color.Red", &[]),
            ],
        );
        mark_inside(&mut g);
        assert_eq!(
            levels(&g),
            vec![
                Some(InsideLevel::Target),
                Some(InsideLevel::Enum),
                None,
                Some(InsideLevel::Enum),
                Some(InsideLevel::Target),
                None,
            ]
        );
    })
}

#[test]
fn read_containment_ac_5_an_import_edge_is_inside_only_when_every_bound_def_holds_it() {
    crate::test_process::run_test(None, || {
        let one = row("a.js#one", "const", "a.js", (1, 3), span((0, 6), (2, 1)));
        let two = row("a.js#two", "const", "a.js", (4, 4), span((3, 6), (3, 30)));
        let import = |bound: &[&str]| Edge::Import {
            from_file: "a.js".to_string(),
            from_line: 2,
            target: "./a".to_string(),
            to_file: "a.js".to_string(),
            via: None,
            bound_defs: bound.iter().map(|s| (*s).to_string()).collect(),
            inside: Inside::default(),
        };
        let mut g = graph(
            vec![one, two],
            vec![import(&["a.js#one"]), import(&["a.js#one", "a.js#two"])],
        );
        mark_inside(&mut g);
        assert_eq!(levels(&g), vec![Some(InsideLevel::Target), None]);
    })
}

#[test]
fn read_containment_ac_5_no_build_only_state_survives_the_pass() {
    crate::test_process::run_test(None, || {
        let target = row(
            "a.js#one",
            "function",
            "a.js",
            (1, 1),
            span((0, 7), (0, 30)),
        );
        let mut g = graph(
            vec![target],
            vec![call("a.js", 1, "a.js#one", "a.js", &[(0, 9)])],
        );
        mark_inside(&mut g);
        assert!(g.defs.iter().all(|d| d.extent.0.is_none()));
        assert!(g
            .edges
            .iter()
            .all(|e| e.inside().is_some_and(|i| i.points().is_empty())));
        let text = serde_json::to_string(&g).unwrap();
        let back: Graph = serde_json::from_str(&text).unwrap();
        assert_eq!(back, g);
        assert!(
            text.contains(r#""to_file":"a.js","inside":"target"}"#),
            "{text}"
        );
    })
}

#[test]
fn read_containment_ac_5_an_unknown_marker_value_is_refused() {
    crate::test_process::run_test(None, || {
        let edge = r#"{"kind":"call","from_file":"a.js","from_line":1,"to":"a.js#one","to_file":"a.js","inside":"outer"}"#;
        assert!(serde_json::from_str::<Edge>(edge).is_err());
        let marked = edge.replace("outer", "enum");
        let parsed: Edge = serde_json::from_str(&marked).unwrap();
        assert_eq!(
            parsed.inside().and_then(Inside::level),
            Some(InsideLevel::Enum)
        );
        assert_eq!(serde_json::to_string(&parsed).unwrap(), marked);
    })
}
