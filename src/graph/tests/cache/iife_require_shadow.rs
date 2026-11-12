use super::*;

const SOURCE: &str = "s.js";

fn files() -> Vec<GraphFile> {
    vec![GraphFile {
        rel: SOURCE.to_string(),
        mtime: 5,
    }]
}

// The fragment an unchanged file carries under the pre-fix generation: no
// definition for the declaration a same-name `require` binding hid, and no
// reference to it.
fn pre_fix_fragment() -> serde_json::Value {
    serde_json::json!({"ts": 1, "defs": [], "imports": [], "reexports": [], "refs": []})
}

fn corrected_fragment() -> AnyFragment {
    let ts: crate::extract::TsFragment = serde_json::from_value(serde_json::json!({
        "ts": 1,
        "defs": [{"name": "helper", "kind": "function", "line": 7, "endLine": 7, "local": true}],
        "imports": [],
        "reexports": [],
        "refs": [{"kind": "call", "name": "helper", "line": 8}],
    }))
    .unwrap();
    AnyFragment::Ts(ts)
}

fn rebuilt(dir: &std::path::Path) -> Graph {
    let mut fresh = HashMap::new();
    fresh.insert(SOURCE.to_string(), corrected_fragment());
    match rebuild_graph(dir, &files(), &fresh, true, None, None).unwrap() {
        RebuildOutcome::Rebuilt(g) => g,
        RebuildOutcome::NotRebuilt => unreachable!("changed is true"),
    }
}

fn helper_def(g: &Graph) -> Option<&Def> {
    g.defs.iter().find(|d| d.id == "s.js#helper")
}

#[test]
fn iife_require_shadow_ac_5_pre_fix_pair_is_replaced_and_the_result_holds() {
    crate::test_process::run_test(None, || {
        let stale = serde_json::to_string(&serde_json::json!({
            "s.js": {"mtime": 5, "fragment": pre_fix_fragment()},
        }))
        .unwrap();
        let index = r#"{"s.js":5}"#;

        // The control: the identical entry at the current generation is reused on
        // its matching key, and the missing declaration stays missing. That is
        // the loss the generation move prevents, so this half fails the moment
        // the rename is reverted.
        let reused = temp_dir("iife-require-shadow-current-generation-cache");
        fs::create_dir_all(graph_dir(&reused).unwrap()).unwrap();
        plant_cache_pair(&reused, &stale, index, "-v65");
        assert!(helper_def(&rebuilt(&reused)).is_none());

        let dir = temp_dir("iife-require-shadow-pre-fix-cache");
        fs::create_dir_all(graph_dir(&dir).unwrap()).unwrap();
        plant_cache_pair(&dir, &stale, index, "-v45");
        let g = rebuilt(&dir);
        let def = helper_def(&g).expect("the next map re-extracts the unchanged source");
        assert_eq!(def.line, 7);
        assert!(def.local);
        assert!(g
            .edges
            .iter()
            .any(|e| matches!(e, Edge::Call { from_file, from_line, to, .. }
            if from_file == SOURCE && *from_line == 8 && to == "s.js#helper")));

        assert!(graph_dir(&dir).unwrap().join("fragments-v65.json").exists());
        assert!(graph_dir(&dir)
            .unwrap()
            .join("fragments-index-v65.json")
            .exists());
        assert!(!graph_dir(&dir).unwrap().join("fragments-v45.json").exists());
        assert!(!graph_dir(&dir)
            .unwrap()
            .join("fragments-index-v45.json")
            .exists());
        let cache =
            fs::read_to_string(graph_dir(&dir).unwrap().join("fragments-v65.json")).unwrap();
        assert!(cache.contains("\"helper\""), "{cache}");

        // A further warm map keeps the corrected result.
        let warm = rebuilt(&dir);
        assert!(helper_def(&warm).is_some());
        assert_eq!(helper_def(&warm).map(|d| d.line), Some(7));

        // v46 landed between the base and this change and records other facts, so
        // its pair is retired too: an unchanged file remaps instead of keeping the
        // missing declaration.
        let next = temp_dir("iife-require-shadow-retired-v46-cache");
        fs::create_dir_all(graph_dir(&next).unwrap()).unwrap();
        plant_cache_pair(&next, &stale, index, "-v46");
        let g = rebuilt(&next);
        assert_eq!(helper_def(&g).map(|d| d.line), Some(7));
        assert!(graph_dir(&next)
            .unwrap()
            .join("fragments-v65.json")
            .exists());
        assert!(!graph_dir(&next)
            .unwrap()
            .join("fragments-v46.json")
            .exists());
        assert!(!graph_dir(&next)
            .unwrap()
            .join("fragments-index-v46.json")
            .exists());
    })
}
