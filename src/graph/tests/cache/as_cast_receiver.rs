use super::*;

const SOURCE: &str = "namespace App.Cast; public class Source { public void Read() { } } public class Buffer : Source { public new void Read() { } } public class Reader { private Source source = new Buffer(); public void Drain() { var b = source as Buffer; b!.Read(); } }";

fn fresh() -> HashMap<String, AnyFragment> {
    HashMap::from([(
        "Cast.cs".into(),
        AnyFragment::Cs(crate::graph::fragment_from_extraction(
            &crate::extract::extract(SOURCE),
        )),
    )])
}

fn rebuild(dir: &std::path::Path) -> Graph {
    let files = vec![GraphFile {
        rel: "Cast.cs".into(),
        mtime: 11,
    }];
    match rebuild_graph(dir, &files, &fresh(), true, None, None).unwrap() {
        RebuildOutcome::Rebuilt(g) => g,
        RebuildOutcome::NotRebuilt => unreachable!(),
    }
}

fn precise_to_buffer(g: &Graph) -> usize {
    g.edges
        .iter()
        .filter(|e| {
            matches!(
                e,
                Edge::UsesMember { to, member: Some(m), heuristic: false, .. }
                    if m == "Read" && to == "App.Cast.Buffer"
            )
        })
        .count()
}

// A cache written before the `as` receiver fact and the `!`-receiver read
// existed cannot answer for a file that uses either shape now.
#[test]
fn as_cast_receiver_ac_6_a_prior_generation_fragment_is_swept_and_matches_cold() {
    crate::test_process::run_test(None, || {
        let mut fragment = serde_json::to_value(fresh().remove("Cast.cs").unwrap()).unwrap();
        fragment["refs"]
            .as_array_mut()
            .unwrap()
            .retain(|r| r["member"].as_str() != Some("Read"));
        assert_eq!(
            fresh_with_refs_count(),
            1,
            "the fresh extraction records the read through `!`"
        );
        let stale = serde_json::to_string(
            &serde_json::json!({"Cast.cs": {"mtime":11,"fragment":fragment}}),
        )
        .unwrap();

        let warm = temp_dir("as-cast-old-cache");
        fs::create_dir_all(graph_dir(&warm).unwrap()).unwrap();
        plant_cache_pair(&warm, &stale, r#"{"Cast.cs":11}"#, "-v53");
        assert_eq!(precise_to_buffer(&rebuild(&warm)), 1);
        assert!(
            !graph_dir(&warm)
                .unwrap()
                .join("fragments-v53.json")
                .exists(),
            "the superseded pair is swept, so the file is extracted again"
        );
        assert!(!graph_dir(&warm)
            .unwrap()
            .join("fragments-index-v53.json")
            .exists());

        let cold = temp_dir("as-cast-cold-cache");
        assert_eq!(
            precise_to_buffer(&rebuild(&cold)),
            precise_to_buffer(&rebuild(&warm)),
            "a warm map over a superseded cache must answer exactly as a cold one"
        );

        let reused = temp_dir("as-cast-current-cache");
        fs::create_dir_all(graph_dir(&reused).unwrap()).unwrap();
        plant_cache_pair(&reused, &stale, r#"{"Cast.cs":11}"#, "-v66");
        assert_eq!(
        precise_to_buffer(&rebuild(&reused)),
        0,
        "reusing a fragment without the new facts loses the edge, which is why the generation moved"
    );
    })
}

fn fresh_with_refs_count() -> usize {
    let fragments = fresh();
    let AnyFragment::Cs(fragment) = fragments.get("Cast.cs").unwrap() else {
        unreachable!()
    };
    fragment
        .refs
        .iter()
        .filter(|r| r.member.as_deref() == Some("Read"))
        .count()
}
