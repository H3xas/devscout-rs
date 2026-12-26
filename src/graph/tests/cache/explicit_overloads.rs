use super::*;

const DOMAIN: &str = "Domain/Pick.cs";
const SITE: &str = "Use/Run.cs";

const PICK_SRC: &str = "namespace App;\n\
    public interface IPick { void Choose(double left, int right); }\n\
    public class Pick : IPick\n\
    {\n\
    \tpublic void Choose(int left, double right) { }\n\
    \tvoid IPick.Choose(double left, int right) { }\n\
    }\n";

const RUNNER_SRC: &str =
    "namespace App { public class Runner { public void Run(Pick p) { p.Choose(1, 1); } } }";

fn sources() -> Vec<(&'static str, &'static str)> {
    vec![(DOMAIN, PICK_SRC), (SITE, RUNNER_SRC)]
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

/// The domain fragment as an earlier generation wrote it: no explicit-overload
/// mark, so every reader counts the explicit implementation.
fn payload_without_the_mark() -> String {
    let fragment = fresh().remove(DOMAIN).expect("domain fragment present");
    let mut value = serde_json::to_value(&fragment).expect("fragment serializes");
    for def in value["defs"].as_array_mut().expect("defs array") {
        if def["name"] == "Pick" {
            def.as_object_mut()
                .expect("def object")
                .remove("explicitOverloads");
        }
    }
    let runner = fresh().remove(SITE).unwrap();
    serde_json::to_string(&serde_json::json!({
        DOMAIN: {"mtime": 7, "fragment": value},
        SITE: {"mtime": 7, "fragment": runner},
    }))
    .unwrap()
}

fn choose_targets(g: &Graph) -> Vec<String> {
    g.edges
        .iter()
        .filter_map(|e| match e {
            Edge::UsesMember {
                from_file,
                member: Some(name),
                to,
                heuristic: false,
                ..
            } if from_file == SITE && name == "Choose" => Some(to.clone()),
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
fn explicit_overloads_ac_7_a_previous_generation_cache_is_re_extracted_once() {
    crate::test_process::run_test(None, || {
        let index = r#"{"Domain/Pick.cs":7,"Use/Run.cs":7}"#;
        let stale = payload_without_the_mark();

        let warm = temp_dir("explicit-overloads-warm-v55-cache");
        fs::create_dir_all(graph_dir(&warm).unwrap()).unwrap();
        plant_cache_pair(&warm, &stale, index, "-v55");
        let warm_graph = rebuild(&warm);
        assert_eq!(
            choose_targets(&warm_graph),
            vec!["App.Pick"],
            "the previous-generation payload is not read, so this run re-parses and holds the mark"
        );
        assert!(!graph_dir(&warm)
            .unwrap()
            .join("fragments-v55.json")
            .exists());
        assert!(graph_dir(&warm)
            .unwrap()
            .join("fragments-v66.json")
            .exists());

        let cold = temp_dir("explicit-overloads-cold-cache");
        fs::create_dir_all(graph_dir(&cold).unwrap()).unwrap();
        assert_eq!(
            choose_targets(&warm_graph),
            choose_targets(&rebuild(&cold)),
            "a run that ignored a previous-generation cache agrees with a cold one"
        );

        // The same payload at the current generation is reused on its matching
        // mtime, so this half fails the moment the generation move is reverted.
        let reused = temp_dir("explicit-overloads-current-generation-cache");
        fs::create_dir_all(graph_dir(&reused).unwrap()).unwrap();
        plant_cache_pair(&reused, &stale, index, "-v66");
        assert!(
            choose_targets(&rebuild(&reused)).is_empty(),
            "reusing the unmarked entry at the current generation loses the precise edge"
        );
    })
}
