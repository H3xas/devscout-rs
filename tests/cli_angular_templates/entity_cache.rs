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
    crate::test_process::run_test(None, || {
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
    })
}

#[test]
fn angular_entity_decoding_ac_5_unspaced_conjunction_cache() {
    crate::test_process::run_test(None, || {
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
                .any(|row| row["file"] == ENTITY_HTML
                    && matches!(row["line"].as_u64(), Some(10..=12))),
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
    })
}

#[test]
fn angular_literal_entities_ac_5_build_identity_refreshes_both_templates_and_stays_warm() {
    crate::test_process::run_test(None, || {
        use super::quoted_literals::{quoted_edges, QUOTED_HTML, QUOTED_TS};
        let fx = Fixture::build("quoted-build-refresh");
        let original_edges = quoted_edges(&fx.graph());
        let original_rows = fx.graph()["template_unsupported"].clone();
        let sources: Vec<_> = [QUOTED_HTML, QUOTED_TS]
            .into_iter()
            .map(|file| {
                let path = fx.repo.join(file);
                (
                    path.clone(),
                    fs::read(&path).unwrap(),
                    fs::metadata(path).unwrap().modified().unwrap(),
                )
            })
            .collect();
        let directory = fx.repo.join(".scout/graph");
        let generation = devscout_rs::graph::fragment_generation();
        let cache = directory.join(format!("fragments-v{generation}.json"));
        let index = directory.join(format!("fragments-index-v{generation}.json"));
        let mut payload = read_json(&cache);
        let mut keys = read_json(&index);
        let identity = payload["build_identity"].as_str().unwrap().to_string();
        assert_eq!(keys["build_identity"], identity);
        let mut other = identity.clone().into_bytes();
        other[0] = if other[0] == b'0' { b'1' } else { b'0' };
        let other = String::from_utf8(other).unwrap();
        let before_entries = payload["entries"].clone();
        let external = &mut payload["entries"][QUOTED_HTML]["fragment"];
        assert!(!external["reads"].as_array().unwrap().is_empty());
        external["reads"] = json!([]);
        external["gaps"] = json!([{"line":1,"reason":"unparsed-expression"}]);
        let mut planted = 0;
        for component in payload["entries"][QUOTED_TS]["fragment"]["components"]
            .as_array_mut()
            .unwrap()
        {
            if component["name"] == "QuotedInline" {
                assert!(!component["inline"]["reads"].as_array().unwrap().is_empty());
                component["inline"] = json!({"gaps":[{"line":15,"reason":"unparsed-expression"}]});
                planted += 1;
            }
        }
        assert_eq!(planted, 1);
        assert_ne!(before_entries[QUOTED_HTML], payload["entries"][QUOTED_HTML]);
        assert_ne!(before_entries[QUOTED_TS], payload["entries"][QUOTED_TS]);
        for (file, entry) in payload["entries"].as_object().unwrap() {
            assert_eq!(entry["mtime"], before_entries[file]["mtime"]);
            assert_eq!(entry["mtime"], keys["entries"][file]);
        }
        let header_before = (payload["payload"].clone(), payload["owner"].clone());
        payload["build_identity"] = json!(other);
        keys["build_identity"] = json!(other);
        write_json(&cache, &payload);
        write_json(&index, &keys);
        let result = fx.expect_ok(&["map", "."]);
        assert!(result.contains("graph rebuilt"), "{result}");
        let refreshed = read_json(&cache);
        assert_eq!(refreshed["build_identity"], identity);
        assert_eq!(read_json(&index)["build_identity"], identity);
        assert_eq!(
            (refreshed["payload"].clone(), refreshed["owner"].clone()),
            header_before
        );
        assert_eq!(quoted_edges(&fx.graph()), original_edges);
        assert_eq!(fx.graph()["template_unsupported"], original_rows);
        assert_eq!(
            refreshed["entries"][QUOTED_HTML],
            before_entries[QUOTED_HTML]
        );
        assert_eq!(refreshed["entries"][QUOTED_TS], before_entries[QUOTED_TS]);
        let pair: Vec<_> = [&cache, &index]
            .into_iter()
            .map(|p| {
                (
                    fs::read(p).unwrap(),
                    fs::metadata(p).unwrap().modified().unwrap(),
                )
            })
            .collect();
        let result = fx.expect_ok(&["map", "."]);
        assert!(result.contains("graph unchanged"), "{result}");
        assert_eq!(quoted_edges(&fx.graph()), original_edges);
        for (p, (bytes, modified)) in [&cache, &index].into_iter().zip(pair) {
            assert_eq!(fs::read(p).unwrap(), bytes);
            assert_eq!(fs::metadata(p).unwrap().modified().unwrap(), modified);
        }
        for (path, bytes, modified) in sources {
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), modified);
        }
    })
}
