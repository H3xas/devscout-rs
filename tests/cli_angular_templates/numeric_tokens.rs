use super::*;
use serde_json::json;

const NUMERIC_TS: &str = "src/app/numeric-forms.component.ts";
const NUMERIC_HTML: &str = "src/app/numeric-forms.component.html";

// The inline component repeats each template line this many lines below the
// matching line of its external template.
const INLINE_OFFSET: u64 = 18;

fn rows_at(graph: &Value, file: &str, line: u64) -> Vec<String> {
    graph["template_unsupported"]
        .as_array()
        .expect("template_unsupported")
        .iter()
        .filter(|r| r["file"] == file && r["line"] == line)
        .map(|r| r["reason"].as_str().unwrap().to_string())
        .collect()
}

fn assert_one_gap(graph: &Value, file: &str, line: u64) {
    assert_eq!(
        rows_at(graph, file, line),
        ["unparsed-expression"],
        "{file}:{line}"
    );
}

fn assert_no_row(graph: &Value, file: &str, line: u64) {
    assert!(rows_at(graph, file, line).is_empty(), "{file}:{line}");
}

fn sites(from: &str, lines: impl IntoIterator<Item = u64>) -> Vec<(String, u64)> {
    lines.into_iter().map(|line| site(from, line)).collect()
}

#[test]
fn angular_numeric_tokens_ac_1_each_form_reads_the_other_operand() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("numeric-ac1-edges");
        let graph = fx.graph();
        let external = owner(NUMERIC_TS, "NumericForms");
        let inline = owner(NUMERIC_TS, "NumericInline");
        assert_eq!(
            edges_of(&graph, &external, "count"),
            sites(NUMERIC_HTML, (1..=9).chain(28..=31))
        );
        assert_eq!(
            edges_of(&graph, &inline, "count"),
            sites(
                NUMERIC_TS,
                (1..=9).chain(28..=31).map(|line| line + INLINE_OFFSET)
            )
        );
        assert_eq!(edges_of(&graph, &external, "save"), [site(NUMERIC_HTML, 8)]);
        assert_eq!(
            edges_of(&graph, &inline, "save"),
            [site(NUMERIC_TS, 8 + INLINE_OFFSET)]
        );
        for line in 1..=9 {
            assert_no_row(&graph, NUMERIC_HTML, line);
            assert_no_row(&graph, NUMERIC_TS, line + INLINE_OFFSET);
        }
    })
}

#[test]
fn angular_numeric_tokens_ac_2_a_refused_form_reads_nothing_on_its_line() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("numeric-ac2-refusals");
        let graph = fx.graph();
        let external = owner(NUMERIC_TS, "NumericForms");
        let inline = owner(NUMERIC_TS, "NumericInline");
        for line in 10..=20 {
            assert_one_gap(&graph, NUMERIC_HTML, line);
            assert_one_gap(&graph, NUMERIC_TS, line + INLINE_OFFSET);
            let external_count = edges_of(&graph, &external, "count");
            assert!(
                !external_count.contains(&site(NUMERIC_HTML, line)),
                "{NUMERIC_HTML}:{line} keeps no read"
            );
            let inline_count = edges_of(&graph, &inline, "count");
            assert!(
                !inline_count.contains(&site(NUMERIC_TS, line + INLINE_OFFSET)),
                "{NUMERIC_TS}:{line} keeps no read"
            );
        }
    })
}

#[test]
fn angular_numeric_tokens_ac_3_a_number_before_an_identifier_refuses() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("numeric-ac3-identifiers");
        let graph = fx.graph();
        let external = owner(NUMERIC_TS, "NumericForms");
        let inline = owner(NUMERIC_TS, "NumericInline");
        for member in ["title", "foo"] {
            assert_eq!(edges_of(&graph, &external, member), [], "{member}");
            assert_eq!(edges_of(&graph, &inline, member), [], "{member}");
        }
        for line in 21..=25 {
            assert_one_gap(&graph, NUMERIC_HTML, line);
            assert_one_gap(&graph, NUMERIC_TS, line + INLINE_OFFSET);
        }
    })
}

#[test]
fn angular_numeric_tokens_ac_4_a_directive_key_after_a_number_keeps_its_value() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("numeric-ac4-key");
        let graph = fx.graph();
        assert_eq!(
            edges_of(&graph, &owner(NUMERIC_TS, "NumericForms"), "cond"),
            [site(NUMERIC_HTML, 26)]
        );
        assert_eq!(
            edges_of(&graph, &owner(NUMERIC_TS, "NumericInline"), "cond"),
            [site(NUMERIC_TS, 26 + INLINE_OFFSET)]
        );
        assert_no_row(&graph, NUMERIC_HTML, 26);
        assert_no_row(&graph, NUMERIC_TS, 26 + INLINE_OFFSET);
    })
}

#[test]
fn angular_numeric_tokens_ac_5_a_number_key_refuses_and_other_keys_read() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("numeric-ac5-keys");
        let graph = fx.graph();
        let external = owner(NUMERIC_TS, "NumericForms");
        let inline = owner(NUMERIC_TS, "NumericInline");
        assert_one_gap(&graph, NUMERIC_HTML, 27);
        assert_one_gap(&graph, NUMERIC_TS, 27 + INLINE_OFFSET);
        assert!(!edges_of(&graph, &external, "count").contains(&site(NUMERIC_HTML, 27)));
        assert!(!edges_of(&graph, &inline, "count").contains(&site(NUMERIC_TS, 27 + INLINE_OFFSET)));
        for line in 28..=31 {
            assert_no_row(&graph, NUMERIC_HTML, line);
            assert_no_row(&graph, NUMERIC_TS, line + INLINE_OFFSET);
            assert!(edges_of(&graph, &external, "count").contains(&site(NUMERIC_HTML, line)));
            assert!(edges_of(&graph, &inline, "count")
                .contains(&site(NUMERIC_TS, line + INLINE_OFFSET)));
        }
    })
}

#[test]
fn angular_numeric_tokens_ac_6_a_predecessor_scan_is_re_extracted() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("numeric-ac6-refresh");
        let current = devscout_rs::graph::fragment_generation();
        let predecessor = current - 1;
        plant_predecessor_cache(&fx, predecessor, |payload| {
            let external = &mut payload["entries"][NUMERIC_HTML]["fragment"];
            external["reads"] = json!([]);
            external["gaps"] = json!([{"line": 4, "reason": "unparsed-expression"}]);
            let components = payload["entries"][NUMERIC_TS]["fragment"]["components"]
                .as_array_mut()
                .expect("the component file's fragment carries its inline scans");
            let mut planted = 0;
            for component in components {
                if component["name"].as_str() == Some("NumericInline") {
                    component["inline"] = json!({
                        "reads": [],
                        "gaps": [{"line": 4 + INLINE_OFFSET, "reason": "unparsed-expression"}],
                    });
                    planted += 1;
                }
            }
            assert_eq!(planted, 1, "the payload carries the inline scan");
        });

        let rebuilt = fx.expect_ok(&["map", "."]);
        assert!(rebuilt.contains("graph rebuilt"), "{rebuilt}");

        let graph = fx.graph();
        assert_no_row(&graph, NUMERIC_HTML, 4);
        assert_no_row(&graph, NUMERIC_TS, 4 + INLINE_OFFSET);
        assert!(
            edges_of(&graph, &owner(NUMERIC_TS, "NumericForms"), "count")
                .contains(&site(NUMERIC_HTML, 4))
        );
        assert!(
            edges_of(&graph, &owner(NUMERIC_TS, "NumericInline"), "count")
                .contains(&site(NUMERIC_TS, 4 + INLINE_OFFSET))
        );
        assert_one_gap(&graph, NUMERIC_HTML, 21);
        assert_one_gap(&graph, NUMERIC_TS, 21 + INLINE_OFFSET);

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
