use super::*;

const SITE: &str = "src/App/Inner.cs";

fn sources() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "src/Lib/Seals.cs",
            "\nnamespace Lib.Live\n{\n    public class Seal { public void Press() { } }\n}\n\nnamespace Lib.Old\n{\n    public class Seal { public void Press() { } }\n}\n",
        ),
        (
            SITE,
            "\nnamespace App\n{\n    using Lib.Old;\n    using Seal = Lib.Live.Seal;\n\n    namespace Inner\n    {\n        public class Clerk\n        {\n            public void Work()\n            {\n                var seal = new Seal();\n                seal.Press();\n            }\n        }\n    }\n}\n",
        ),
    ]
}

fn fresh() -> HashMap<String, AnyFragment> {
    sources()
        .into_iter()
        .map(|(rel, src)| {
            (
                rel.to_string(),
                AnyFragment::Cs(crate::graph::fragment_from_extraction(
                    &crate::extract::extract(src),
                )),
            )
        })
        .collect()
}

fn files() -> Vec<GraphFile> {
    sources()
        .into_iter()
        .map(|(rel, _)| GraphFile {
            rel: rel.to_string(),
            mtime: 7,
        })
        .collect()
}

/// The site fragment as the previous generation wrote it: its alias carries
/// no `namespace`, while its plain using keeps the one that generation
/// already recorded.
fn payload_without_the_alias_namespace() -> String {
    let fragment = fresh().remove(SITE).expect("site fragment present");
    let mut entry = serde_json::json!({"mtime": 7, "fragment": fragment});
    let usings = entry["fragment"]["usings"]
        .as_array_mut()
        .expect("the site records usings");
    let mut stripped = 0;
    for using in usings.iter_mut() {
        let using = using.as_object_mut().unwrap();
        if using.contains_key("alias") && using.remove("namespace").is_some() {
            stripped += 1;
        }
    }
    assert_eq!(stripped, 1, "the site's alias is declared inside a block");
    serde_json::to_string(&serde_json::json!({ SITE: entry })).unwrap()
}

fn press_targets(g: &Graph) -> Vec<String> {
    g.edges
        .iter()
        .filter_map(|e| match e {
            Edge::UsesMember {
                to,
                member,
                heuristic: false,
                ..
            } if member.as_deref() == Some("Press") => Some(to.clone()),
            _ => None,
        })
        .collect()
}

fn rebuild(dir: &std::path::Path) -> Graph {
    match rebuild_graph(dir, &files(), &fresh(), true, None, None).unwrap() {
        RebuildOutcome::Rebuilt(g) => g,
        RebuildOutcome::NotRebuilt => unreachable!("changed is true"),
    }
}

#[test]
fn alias_levels_ac_6_a_prior_generation_fragment_is_not_reused_for_an_outer_block_alias() {
    crate::test_process::run_test(None, || {
        let index = r#"{"src/App/Inner.cs":7}"#;
        let stale = payload_without_the_alias_namespace();

        let warm = temp_dir("alias-levels-warm-v44-cache");
        fs::create_dir_all(graph_dir(&warm).unwrap()).unwrap();
        plant_cache_pair(&warm, &stale, index, "-v44");
        let warm_graph = rebuild(&warm);
        assert_eq!(press_targets(&warm_graph), vec!["Lib.Live.Seal"]);
        assert!(!graph_dir(&warm)
            .unwrap()
            .join("fragments-v44.json")
            .exists());
        assert!(!graph_dir(&warm)
            .unwrap()
            .join("fragments-index-v44.json")
            .exists());

        let cold = temp_dir("alias-levels-cold-cache");
        fs::create_dir_all(graph_dir(&cold).unwrap()).unwrap();
        assert_eq!(press_targets(&warm_graph), press_targets(&rebuild(&cold)));

        // The same entry at the current generation is reused on its matching
        // mtime, and its alias then reads at compilation-unit level, where the
        // block's plain using answers first. The rename is what prevents that.
        let reused = temp_dir("alias-levels-current-generation-cache");
        fs::create_dir_all(graph_dir(&reused).unwrap()).unwrap();
        plant_cache_pair(&reused, &stale, index, "-v66");
        assert_eq!(press_targets(&rebuild(&reused)), vec!["Lib.Old.Seal"]);
    })
}
