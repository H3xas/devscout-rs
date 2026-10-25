use super::*;
use serde_json::{json, Value};

const ENTITY_TS: &str = "src/app/entity-forms.component.ts";
const ENTITY_HTML: &str = "src/app/entity-forms.component.html";
const PREDECESSOR: &str = "v48";
const CURRENT: &str = "v49";

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {path:?}: {e}"))
}

fn write_json(path: &Path, value: &Value) {
    let text = serde_json::to_vec(value).expect("serialize");
    fs::write(path, text).unwrap_or_else(|e| panic!("write {path:?}: {e}"));
}

// A scan of the fixture with the pre-fix scanner: every binding that carries
// a character reference is one gap, and the interpolation beside it still
// reads what it can.
fn pre_fix_scan(reads: &[(&str, u64)], gaps: &[u64]) -> Value {
    let mut value = json!({
        "reads": reads
            .iter()
            .map(|(name, line)| json!({"name": name, "line": line}))
            .collect::<Vec<_>>(),
    });
    if !gaps.is_empty() {
        value["gaps"] = json!(gaps
            .iter()
            .map(|line| json!({"line": line, "reason": "unparsed-expression"}))
            .collect::<Vec<_>>());
    }
    value
}

fn pre_fix_payload(payload: &mut Value) {
    if let Some(fragment) = payload["entries"][ENTITY_HTML].get_mut("fragment") {
        *fragment = pre_fix_scan(&[("entityCaption", 1)], &[1, 2, 3, 4, 5, 6, 7, 8]);
    }
    let Some(components) = payload["entries"][ENTITY_TS]["fragment"]["components"].as_array_mut()
    else {
        panic!("the component file's fragment carries its inline scans");
    };
    for component in components {
        let scan = match component["name"].as_str() {
            Some("EntitySingle") => Some(pre_fix_scan(&[("entityCaption", 20)], &[20])),
            Some("EntityDouble") => Some(pre_fix_scan(&[("entityCaption", 30)], &[30])),
            Some("EntityBacktick") => Some(pre_fix_scan(&[("entityCaption", 41)], &[41, 42])),
            _ => None,
        };
        if let Some(scan) = scan {
            component["inline"] = scan;
        }
    }
}

/// Plants a valid predecessor-generation pair holding the pre-fix scan and
/// removes the current pair, so the next ordinary `map` meets a real upgrade
/// state rather than an empty index.
fn plant_predecessor_pair(fx: &Fixture) {
    let graph_dir = fx.repo.join(".scout/graph");
    let mut payload = read_json(&graph_dir.join(format!("fragments-{CURRENT}.json")));
    pre_fix_payload(&mut payload);
    let index = read_json(&graph_dir.join(format!("fragments-index-{CURRENT}.json")));
    write_json(
        &graph_dir.join(format!("fragments-{PREDECESSOR}.json")),
        &payload,
    );
    write_json(
        &graph_dir.join(format!("fragments-index-{PREDECESSOR}.json")),
        &index,
    );
    fs::remove_file(graph_dir.join(format!("fragments-{CURRENT}.json"))).unwrap();
    fs::remove_file(graph_dir.join(format!("fragments-index-{CURRENT}.json"))).unwrap();
}

fn entity_edges(graph: &Value) -> Vec<(String, u64, String, String)> {
    let forms = owner(ENTITY_TS, "EntityForms");
    let inline = [
        owner(ENTITY_TS, "EntitySingle"),
        owner(ENTITY_TS, "EntityDouble"),
        owner(ENTITY_TS, "EntityBacktick"),
    ];
    member_edges(graph)
        .into_iter()
        .filter(|(_, _, to, _)| *to == forms || inline.contains(to))
        .collect()
}

#[test]
fn angular_entity_decoding_ac_5_an_unchanged_template_is_rescanned_after_upgrading() {
    let fx = Fixture::build("entity-ac5-refresh");
    plant_predecessor_pair(&fx);

    let rebuilt = fx.expect_ok(&["map", "."]);
    assert!(rebuilt.contains("graph rebuilt"), "{rebuilt}");

    let graph = fx.graph();
    let forms = owner(ENTITY_TS, "EntityForms");
    assert_eq!(
        edges_of(&graph, &forms, "entityFirst"),
        [1, 3, 5, 6, 8]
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
            .any(|r| r["file"] == ENTITY_HTML),
        "no entity-caused row survives the upgrade"
    );

    let graph_dir = fx.repo.join(".scout/graph");
    for name in [
        format!("fragments-{PREDECESSOR}.json"),
        format!("fragments-index-{PREDECESSOR}.json"),
    ] {
        assert!(!graph_dir.join(&name).exists(), "{name} is retired");
    }
    for name in [
        format!("fragments-{CURRENT}.json"),
        format!("fragments-index-{CURRENT}.json"),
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
