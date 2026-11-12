use super::*;
use serde_json::json;

const KEYED_TS: &str = "src/app/keyed-panel.component.ts";
const KEYED_HTML: &str = "src/app/keyed-panel.component.html";
const INLINE_OFFSET: u64 = 14;

fn inline_line(line: u64) -> u64 {
    line + INLINE_OFFSET
}

fn reasons(graph: &Value, file: &str, line: u64) -> Vec<String> {
    graph["template_unsupported"]
        .as_array()
        .expect("template_unsupported")
        .iter()
        .filter(|r| r["file"] == file && r["line"] == line)
        .map(|r| r["reason"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn angular_this_keyed_ac_4_external_and_inline_templates_give_edges_and_rows() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("this-keyed-ac4");
        let graph = fx.graph();
        for class in ["Panel", "InlinePanel"] {
            let to = owner(KEYED_TS, class);
            for (member, line) in [("title", 1), ("my-prop", 2)] {
                let expected = if class == "Panel" {
                    site(KEYED_HTML, line)
                } else {
                    site(KEYED_TS, inline_line(line))
                };
                assert_eq!(
                    edges_of(&graph, &to, member),
                    [expected],
                    "{class} {member}"
                );
            }
        }
        for (file, offset) in [(KEYED_HTML, 0), (KEYED_TS, INLINE_OFFSET)] {
            for line in [1, 2] {
                assert_eq!(
                    reasons(&graph, file, line + offset),
                    Vec::<String>::new(),
                    "{file}:{line}"
                );
            }
            assert_eq!(
                reasons(&graph, file, 3 + offset),
                ["unknown-member"],
                "{file}:3"
            );
            for line in [4, 5] {
                assert_eq!(
                    reasons(&graph, file, line + offset),
                    ["unparsed-expression"],
                    "{file}:{line}"
                );
            }
        }
    })
}

#[test]
fn angular_this_keyed_ac_4_refs_lists_the_template_line() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("this-keyed-ac4-refs");
        assert_eq!(rows(&fx.refs_json("Panel.title")), [site(KEYED_HTML, 1)]);
        assert_eq!(
            rows(&fx.refs_json("InlinePanel.title")),
            [site(KEYED_TS, inline_line(1))]
        );
    })
}

#[test]
fn angular_this_keyed_ac_5_an_unchanged_template_is_rescanned_after_upgrading() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("this-keyed-ac5-refresh");
        let current = devscout_rs::graph::fragment_generation();
        let predecessor = current - 1;
        plant_predecessor_cache(&fx, predecessor, |payload| {
            let external = &mut payload["entries"][KEYED_HTML]["fragment"];
            external["reads"] = json!([]);
            external["gaps"] = json!([]);
            let components = payload["entries"][KEYED_TS]["fragment"]["components"]
                .as_array_mut()
                .expect("the component file's fragment carries its inline scans");
            let mut planted = 0;
            for component in components {
                if component["name"].as_str() == Some("InlinePanel") {
                    component["inline"] = json!({"gaps": [], "reads": []});
                    planted += 1;
                }
            }
            assert_eq!(planted, 1, "the payload carries the inline scan");
        });

        let rebuilt = fx.expect_ok(&["map", "."]);
        assert!(rebuilt.contains("graph rebuilt"), "{rebuilt}");

        let graph = fx.graph();
        let panel = owner(KEYED_TS, "Panel");
        assert_eq!(edges_of(&graph, &panel, "title"), [site(KEYED_HTML, 1)]);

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
