use super::*;

const SITE: &str = "src/App/Host.cs";

// The prior generation counted the comment as a named child, so the
// directive recorded a plain using of its target and the alias `W` was lost.
fn sources() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "src/Widgets/Widget.cs",
            "namespace App.Widgets { public class Widget { } }",
        ),
        (
            SITE,
            "using W = /*c*/ App.Widgets.Widget;\n\nnamespace App;\n\npublic class Host\n{\n    public W Prop { get; }\n}\n",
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

/// The site fragment as the PRIOR generation wrote it: a plain using of the
/// alias target where the alias belongs.
fn payload_with_the_lost_alias() -> String {
    let fragment = fresh().remove(SITE).expect("site fragment present");
    let mut entry = serde_json::json!({"mtime": 7, "fragment": fragment});
    let usings = entry["fragment"]["usings"]
        .as_array_mut()
        .expect("the fragment records its usings");
    assert_eq!(usings.len(), 1, "the site has one using directive");
    usings[0] = serde_json::to_value(crate::graph::FragUsing::Plain {
        text: "App.Widgets.Widget".into(),
        global: false,
        namespace: String::new(),
    })
    .unwrap();
    serde_json::to_string(&serde_json::json!({ SITE: entry })).unwrap()
}

fn type_targets(g: &Graph) -> Vec<String> {
    g.edges
        .iter()
        .filter_map(|e| match e {
            Edge::UsesType { from_file, to, .. } if from_file == SITE => Some(to.clone()),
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
fn using_comment_extras_ac_5_a_prior_generation_cache_is_re_extracted() {
    crate::test_process::run_test(None, || {
        let index = r#"{"src/App/Host.cs":7}"#;
        let stale = payload_with_the_lost_alias();

        let warm = temp_dir("using-comment-extras-warm-v54-cache");
        fs::create_dir_all(graph_dir(&warm).unwrap()).unwrap();
        plant_cache_pair(&warm, &stale, index, "-v54");
        let warm_graph = rebuild(&warm);
        assert_eq!(
            type_targets(&warm_graph),
            vec!["App.Widgets.Widget"],
            "the v54 payload is not read, so this run re-parses the source and keeps the alias"
        );
        assert!(!graph_dir(&warm)
            .unwrap()
            .join("fragments-v54.json")
            .exists());

        let cold = temp_dir("using-comment-extras-cold-cache");
        fs::create_dir_all(graph_dir(&cold).unwrap()).unwrap();
        assert_eq!(
            type_targets(&warm_graph),
            type_targets(&rebuild(&cold)),
            "a run that ignored a prior-generation cache agrees with a cold one"
        );

        // The same payload at the current generation is reused on its matching
        // mtime, so this half fails the moment the generation move is reverted.
        let reused = temp_dir("using-comment-extras-current-generation-cache");
        fs::create_dir_all(graph_dir(&reused).unwrap()).unwrap();
        plant_cache_pair(&reused, &stale, index, "-v65");
        assert!(
            type_targets(&rebuild(&reused)).is_empty(),
            "reusing the lost-alias entry at the current generation leaves `W` unbound"
        );
    })
}
