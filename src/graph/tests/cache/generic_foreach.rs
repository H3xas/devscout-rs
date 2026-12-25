use super::*;

const DOMAIN: &str = "namespace App { public class Box<T> { public void Ping() {} } \
     public class Item {} public class Gadget {} \
     public interface IItemUser { void Use(Box<Item> value); } \
     public interface IGadgetUser { void Use(Box<Gadget> value); } \
     public interface ICombined : IGadgetUser, IItemUser {} }";

const SITE: &str = "Use/Run.cs";

const RUN: &str = "namespace App { public class Runner { public void Run(ICombined receiver, \
     System.Collections.Generic.List<Box<Item>> boxes) { \
     foreach (Box<Item> x in boxes) { receiver.Use(x); x.Ping(); } } } }";

fn sources() -> Vec<(&'static str, &'static str)> {
    vec![("Domain/Types.cs", DOMAIN), (SITE, RUN)]
}

fn fragments() -> HashMap<String, AnyFragment> {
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

/// The site fragment as the pre-fix generation wrote it: the loop variable
/// carried no fact, so the call argument has no recorded type and the
/// receiver call names no receiver type.
fn pre_fix_payload() -> String {
    fn strip(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                if let Some(serde_json::Value::Array(args)) = map.get_mut("argTypes") {
                    for arg in args.iter_mut() {
                        *arg = serde_json::Value::Null;
                    }
                }
                if map.get("member").and_then(|m| m.as_str()) == Some("Ping") {
                    map.remove("receiverType");
                    map.remove("receiverTypeQualified");
                    map.remove("receiverArgs");
                }
                for child in map.values_mut() {
                    strip(child);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    strip(item);
                }
            }
            _ => {}
        }
    }
    let fragment = fragments().remove(SITE).expect("site fragment present");
    let mut entry = serde_json::json!({"mtime": 7, "fragment": fragment});
    strip(&mut entry["fragment"]);
    serde_json::to_string(&serde_json::json!({ SITE: entry })).unwrap()
}

fn rebuilt(dir: &std::path::Path) -> Graph {
    match rebuild_graph(dir, &files(), &fragments(), true, None, None).unwrap() {
        RebuildOutcome::Rebuilt(g) => g,
        RebuildOutcome::NotRebuilt => unreachable!("changed is true"),
    }
}

fn targets(g: &Graph, member: &str) -> Vec<String> {
    g.edges
        .iter()
        .filter_map(|edge| match edge {
            Edge::UsesMember {
                from_file,
                to,
                heuristic: false,
                member: m,
                ..
            } if from_file == SITE && m.as_deref() == Some(member) => Some(to.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn generic_foreach_ac_5_a_prior_generation_fragment_is_re_extracted() {
    crate::test_process::run_test(None, || {
        let index = r#"{"Use/Run.cs":7}"#;
        let stale = pre_fix_payload();

        let dir = temp_dir("generic-foreach-prior-generation-cache");
        fs::create_dir_all(graph_dir(&dir).unwrap()).unwrap();
        plant_cache_pair(&dir, &stale, index, "-v48");
        let warm = rebuilt(&dir);

        let cold_dir = temp_dir("generic-foreach-cold-cache");
        fs::create_dir_all(graph_dir(&cold_dir).unwrap()).unwrap();
        let cold = rebuilt(&cold_dir);

        assert_eq!(
            targets(&warm, "Use"),
            vec!["App.IItemUser".to_string()],
            "the prior-generation entry is not read, so the loop variable is \
         extracted again and the compatible owner binds"
        );
        assert_eq!(
            targets(&warm, "Use"),
            targets(&cold, "Use"),
            "a run that ignored a prior-generation cache agrees with a cold one"
        );
        assert_eq!(
            targets(&warm, "Ping"),
            vec!["App.Box".to_string()],
            "and so does the receiver call"
        );
        assert!(!graph_dir(&dir).unwrap().join("fragments-v48.json").exists());
        assert!(!graph_dir(&dir)
            .unwrap()
            .join("fragments-index-v48.json")
            .exists());
        assert!(graph_dir(&dir).unwrap().join("fragments-v65.json").exists());
        assert!(graph_dir(&dir)
            .unwrap()
            .join("fragments-index-v65.json")
            .exists());

        // A later warm run reuses the corrected pair and keeps the result.
        let later = rebuilt(&dir);
        assert_eq!(targets(&later, "Use"), targets(&warm, "Use"));
        assert_eq!(targets(&later, "Ping"), targets(&warm, "Ping"));
    })
}

#[test]
fn generic_foreach_ac_5_the_current_generation_reuses_the_same_payload() {
    crate::test_process::run_test(None, || {
        let index = r#"{"Use/Run.cs":7}"#;
        let stale = pre_fix_payload();

        // The control: the identical degraded entry at the CURRENT generation is
        // reused on its matching key, and the loop variable stays untyped, so the
        // incompatible owner is reached first and answers. That is the loss the
        // generation move prevents, so this half fails the moment the rename is
        // reverted -- and it fails the same way if the planted payload stops
        // modelling a pre-fix entry.
        let reused = temp_dir("generic-foreach-current-generation-cache");
        fs::create_dir_all(graph_dir(&reused).unwrap()).unwrap();
        plant_cache_pair(&reused, &stale, index, "-v65");
        let g = rebuilt(&reused);
        assert_eq!(
            targets(&g, "Use"),
            vec!["App.IGadgetUser".to_string()],
            "reusing the untyped entry at the current generation is exactly the \
         imprecision the rename prevents"
        );
        assert_eq!(targets(&g, "Ping"), Vec::<String>::new());
    })
}
