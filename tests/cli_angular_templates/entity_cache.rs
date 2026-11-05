use super::*;
use serde_json::{json, Value};

const ENTITY_TS: &str = "src/app/entity-forms.component.ts";
const ENTITY_HTML: &str = "src/app/entity-forms.component.html";
const PREDECESSOR: u32 = 49;

// The facts the previous generation recorded for this fixture: the reference
// forms already decoded, and each conjunction whose second ampersand begins
// no complete reference refused as a whole expression.
fn pre_fix_payload(payload: &mut Value) {
    if let Some(fragment) = payload["entries"][ENTITY_HTML].get_mut("fragment") {
        let reads = fragment["reads"].as_array_mut().expect("reads");
        let planted = reads.len();
        reads.retain(|read| read["line"].as_u64().is_some_and(|line| line <= 9));
        assert!(
            reads.len() < planted,
            "the payload carries the conjunction reads this plant drops"
        );
        fragment["gaps"] = json!([
            {"line": 10, "reason": "unparsed-expression"},
            {"line": 11, "reason": "unparsed-expression"},
            {"line": 12, "reason": "unparsed-expression"},
        ]);
    }
    let Some(components) = payload["entries"][ENTITY_TS]["fragment"]["components"].as_array_mut()
    else {
        panic!("the component file's fragment carries its inline scans");
    };
    let mut planted = 0;
    for component in components {
        if component["name"].as_str() == Some("EntityConjunction") {
            component["inline"] = json!({
                "gaps": [
                    {"line": 54, "reason": "unparsed-expression"},
                    {"line": 54, "reason": "unparsed-expression"},
                ],
            });
            planted += 1;
        }
    }
    assert_eq!(
        planted, 1,
        "the payload carries the inline conjunction scan"
    );
}

fn entity_edges(graph: &Value) -> Vec<(String, u64, String, String)> {
    let forms = owner(ENTITY_TS, "EntityForms");
    let inline = [
        owner(ENTITY_TS, "EntitySingle"),
        owner(ENTITY_TS, "EntityDouble"),
        owner(ENTITY_TS, "EntityBacktick"),
        owner(ENTITY_TS, "EntityConjunction"),
    ];
    member_edges(graph)
        .into_iter()
        .filter(|(_, _, to, _)| *to == forms || inline.contains(to))
        .collect()
}

#[test]
fn angular_entity_decoding_ac_5_an_unchanged_template_is_rescanned_after_upgrading() {
    let fx = Fixture::build("entity-ac5-refresh");
    plant_predecessor_cache(&fx, PREDECESSOR, pre_fix_payload);

    let rebuilt = fx.expect_ok(&["map", "."]);
    assert!(rebuilt.contains("graph rebuilt"), "{rebuilt}");

    let graph = fx.graph();
    let forms = owner(ENTITY_TS, "EntityForms");
    assert_eq!(
        edges_of(&graph, &forms, "entityFirst"),
        [1, 3, 5, 6, 8, 11, 13]
            .into_iter()
            .map(|line| site(ENTITY_HTML, line))
            .collect::<Vec<_>>(),
        "the external template is scanned again from its unchanged source"
    );
    assert_eq!(
        edges_of(&graph, &owner(ENTITY_TS, "EntitySingle"), "entityReady"),
        [site(ENTITY_TS, 20)],
        "so is the inline scan the component file's fragment persisted"
    );
    assert_eq!(
        edges_of(&graph, &owner(ENTITY_TS, "EntityBacktick"), "entityLimit"),
        [site(ENTITY_TS, 41), site(ENTITY_TS, 42)]
    );
    assert!(
        !graph["template_unsupported"]
            .as_array()
            .expect("template_unsupported")
            .iter()
            .any(|r| r["file"] == ENTITY_HTML || (r["file"] == ENTITY_TS && r["line"] == 54)),
        "no entity-caused row survives the upgrade"
    );

    let graph_dir = fx.repo.join(".scout/graph");
    let current = devscout_rs::graph::fragment_generation();
    for name in [
        format!("fragments-v{PREDECESSOR}.json"),
        format!("fragments-index-v{PREDECESSOR}.json"),
    ] {
        assert!(!graph_dir.join(&name).exists(), "{name} is retired");
    }
    for name in [
        format!("fragments-v{current}.json"),
        format!("fragments-index-v{current}.json"),
    ] {
        assert!(graph_dir.join(&name).exists(), "{name} is written");
    }

    // An unchanged map after the upgrade reuses the refreshed pair, and the
    // facts it reuses are the ones the rebuild produced.
    let before = entity_edges(&graph);
    let again = fx.expect_ok(&["map", "."]);
    assert!(again.contains("graph unchanged"), "{again}");
    assert_eq!(entity_edges(&fx.graph()), before);
}

#[test]
fn angular_entity_decoding_ac_5_unspaced_conjunction_cache() {
    let fx = Fixture::build("entity-ac5-conjunction");
    plant_predecessor_cache(&fx, PREDECESSOR, pre_fix_payload);

    let rebuilt = fx.expect_ok(&["map", "."]);
    assert!(rebuilt.contains("graph rebuilt"), "{rebuilt}");

    let graph = fx.graph();
    let forms = owner(ENTITY_TS, "EntityForms");
    for (member, line) in [
        ("entityCaption", 10),
        ("entityLimit", 10),
        ("entityFirst", 11),
        ("entityReady", 11),
        ("entityResult", 12),
        ("entityLimit", 12),
    ] {
        assert!(
            edges_of(&graph, &forms, member).contains(&site(ENTITY_HTML, line)),
            "{member} at line {line}"
        );
    }
    let conjunction = owner(ENTITY_TS, "EntityConjunction");
    for member in ["entityCaption", "entityLimit", "entityFirst", "entityReady"] {
        assert_eq!(
            edges_of(&graph, &conjunction, member),
            [site(ENTITY_TS, 54)],
            "{member}"
        );
    }
    let rows = graph["template_unsupported"]
        .as_array()
        .expect("template_unsupported");
    assert!(
        !rows
            .iter()
            .any(|row| row["file"] == ENTITY_HTML && matches!(row["line"].as_u64(), Some(10..=12))),
        "the external conjunction lines keep no gap"
    );
    assert!(
        !rows
            .iter()
            .any(|row| row["file"] == ENTITY_TS && row["line"] == 54),
        "the inline conjunction keeps no gap"
    );

    let before = entity_edges(&graph);
    let again = fx.expect_ok(&["map", "."]);
    assert!(again.contains("graph unchanged"), "{again}");
    assert_eq!(entity_edges(&fx.graph()), before);
}
