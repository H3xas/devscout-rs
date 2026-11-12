use super::*;

fn fresh() -> HashMap<String, AnyFragment> {
    let source = "namespace App; class Locker { private int code; } class Reader { int Read(Locker x) => x.code; }";
    HashMap::from([(
        "Private.cs".into(),
        AnyFragment::Cs(crate::graph::fragment_from_extraction(
            &crate::extract::extract(source),
        )),
    )])
}

fn rebuild(dir: &std::path::Path) -> Graph {
    let files = vec![GraphFile {
        rel: "Private.cs".into(),
        mtime: 7,
    }];
    match rebuild_graph(dir, &files, &fresh(), true, None, None).unwrap() {
        RebuildOutcome::Rebuilt(g) => g,
        RebuildOutcome::NotRebuilt => unreachable!(),
    }
}

fn precise(g: &Graph) -> usize {
    g.edges.iter().filter(|e| matches!(e, Edge::UsesMember { member: Some(m), heuristic: false, .. } if m == "code")).count()
}

#[test]
fn private_member_access_ac_6_old_cache_is_swept_and_matches_cold() {
    crate::test_process::run_test(None, || {
        let mut fragment = serde_json::to_value(fresh().remove("Private.cs").unwrap()).unwrap();
        for def in fragment["defs"].as_array_mut().unwrap() {
            def.as_object_mut().unwrap().remove("privateMembers");
        }
        let stale = serde_json::to_string(
            &serde_json::json!({"Private.cs": {"mtime":7,"fragment":fragment}}),
        )
        .unwrap();
        let warm = temp_dir("private-member-old-cache");
        fs::create_dir_all(graph_dir(&warm).unwrap()).unwrap();
        plant_cache_pair(&warm, &stale, r#"{"Private.cs":7}"#, "-v53");
        assert_eq!(precise(&rebuild(&warm)), 0);
        assert!(!graph_dir(&warm)
            .unwrap()
            .join("fragments-v53.json")
            .exists());
        assert!(!graph_dir(&warm)
            .unwrap()
            .join("fragments-index-v53.json")
            .exists());
        let cold = temp_dir("private-member-cold-cache");
        assert_eq!(precise(&rebuild(&cold)), 0);
        let reused = temp_dir("private-member-current-cache");
        fs::create_dir_all(graph_dir(&reused).unwrap()).unwrap();
        plant_cache_pair(&reused, &stale, r#"{"Private.cs":7}"#, "-v65");
        assert_eq!(precise(&rebuild(&reused)), 1);
    })
}
