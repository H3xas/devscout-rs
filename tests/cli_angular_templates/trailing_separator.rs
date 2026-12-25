use super::*;
use serde_json::json;

const TRAILING_TS: &str = "src/app/trailing-list.component.ts";
const TRAILING_HTML: &str = "src/app/trailing-list.component.html";
const INLINE_LINE: u64 = 14;

fn assert_no_gap(graph: &Value, file: &str, line: u64) {
    assert!(
        !graph["template_unsupported"]
            .as_array()
            .expect("template_unsupported")
            .iter()
            .any(|r| r["file"] == file && r["line"] == line),
        "no template_unsupported row on {file}:{line}"
    );
}

#[test]
fn angular_trailing_separator_ac_3_external_and_inline_templates_give_both_edges() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("trailing-ac3-edges");
        let graph = fx.graph();
        let list = owner(TRAILING_TS, "TrailingList");
        let inline = owner(TRAILING_TS, "TrailingInline");
        for member in ["title", "suffix"] {
            assert_eq!(
                edges_of(&graph, &list, member),
                [site(TRAILING_HTML, 1)],
                "external {member}"
            );
            assert_eq!(
                edges_of(&graph, &inline, member),
                [site(TRAILING_TS, INLINE_LINE)],
                "inline {member}"
            );
        }
        assert_no_gap(&graph, TRAILING_HTML, 1);
        assert_no_gap(&graph, TRAILING_TS, INLINE_LINE);
    })
}

#[test]
fn angular_trailing_separator_ac_3_refs_lists_the_template_line() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("trailing-ac3-refs");
        assert_eq!(
            rows(&fx.refs_json("TrailingList.title")),
            [site(TRAILING_HTML, 1)]
        );
        assert_eq!(
            rows(&fx.refs_json("TrailingInline.suffix")),
            [site(TRAILING_TS, INLINE_LINE)]
        );
    })
}

#[test]
fn angular_trailing_separator_ac_4_an_unchanged_template_is_rescanned_after_upgrading() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("trailing-ac4-refresh");
        let current = devscout_rs::graph::fragment_generation();
        let predecessor = current - 1;
        plant_predecessor_cache(&fx, predecessor, |payload| {
            let external = &mut payload["entries"][TRAILING_HTML]["fragment"];
            external["reads"] = json!([]);
            external["gaps"] = json!([{"line": 1, "reason": "unparsed-expression"}]);
            let components = payload["entries"][TRAILING_TS]["fragment"]["components"]
                .as_array_mut()
                .expect("the component file's fragment carries its inline scans");
            let mut planted = 0;
            for component in components {
                if component["name"].as_str() == Some("TrailingInline") {
                    component["inline"] = json!({
                        "gaps": [{"line": INLINE_LINE, "reason": "unparsed-expression"}],
                        "reads": [],
                    });
                    planted += 1;
                }
            }
            assert_eq!(planted, 1, "the payload carries the inline scan");
        });

        let rebuilt = fx.expect_ok(&["map", "."]);
        assert!(rebuilt.contains("graph rebuilt"), "{rebuilt}");

        let graph = fx.graph();
        let list = owner(TRAILING_TS, "TrailingList");
        let inline = owner(TRAILING_TS, "TrailingInline");
        for member in ["title", "suffix"] {
            assert_eq!(
                edges_of(&graph, &list, member),
                [site(TRAILING_HTML, 1)],
                "external {member}"
            );
            assert_eq!(
                edges_of(&graph, &inline, member),
                [site(TRAILING_TS, INLINE_LINE)],
                "inline {member}"
            );
        }
        assert_no_gap(&graph, TRAILING_HTML, 1);
        assert_no_gap(&graph, TRAILING_TS, INLINE_LINE);

        let graph_dir = fx.repo.join(".scout/graph");
        for name in [
            format!("fragments-v{predecessor}.json"),
            format!("fragments-index-v{predecessor}.json"),
        ] {
            assert!(!graph_dir.join(&name).exists(), "{name} is retired");
        }
        for name in [
            format!("fragments-v{current}.json"),
            format!("fragments-index-v{current}.json"),
        ] {
            assert!(graph_dir.join(&name).exists(), "{name} is written");
        }

        let before = member_edges(&graph);
        let again = fx.expect_ok(&["map", "."]);
        assert!(again.contains("graph unchanged"), "{again}");
        assert_eq!(member_edges(&fx.graph()), before);
    })
}
