use super::*;
use crate::query::refs::build_refs_model_inner;

const SERVICE: &str = "src/Service.cs";
const CALLER: &str = "src/Caller.cs";
const SERVICE_CS: &str = "namespace App;\npublic class Service\n{\n    public void Run() { }\n}\n";
const CALLER_CS: &str =
    "namespace App;\npublic class Caller\n{\n    void Go(Service s) { s.Run(); }\n}\n";

// A folder with a graph and, when `keyed`, a manifest that states the content
// key of each file.
fn root(prefix: &str, keyed: bool) -> (graph::Graph, crate::test_process::TestPath) {
    let root = temp_repo_root(prefix);
    let index_dir = root.join(".git/scout/index");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(&index_dir).unwrap();
    let files = [(SERVICE, SERVICE_CS), (CALLER, CALLER_CS)];
    let mut entries = serde_json::Map::new();
    for (path, source) in files {
        std::fs::write(root.join(path), source).unwrap();
        let digest = crate::freshness::record::sha256_bytes(source.as_bytes());
        let key = if keyed {
            crate::content_key::cache_key(&digest)
        } else {
            0
        };
        entries.insert(path.to_string(), serde_json::json!({ "mtime": key }));
    }
    let manifest = serde_json::json!({ "path_encoding": "unix-hex-v1", "entries": entries });
    std::fs::write(index_dir.join("manifest.json"), manifest.to_string()).unwrap();
    let fragments: Vec<_> = files
        .iter()
        .map(|(path, source)| {
            (
                (*path).to_string(),
                graph::fragment_from_extraction(&crate::extract::extract(source)),
            )
        })
        .collect();
    (crate::resolve::resolve_graph(&root, &fragments), root)
}

fn member_rows(index: &GraphIndex, cache: &mut LineCache) -> Vec<InboundRow> {
    let result = build_refs_model_inner(
        index,
        "Service.Run",
        false,
        DEFAULT_CAP,
        INBOUND_CAP,
        OUTBOUND_CAP,
        false,
        false,
        cache,
    );
    let RefsResult::Members(models) = result else {
        panic!("one owner answers: {result:?}")
    };
    models[0].inbound.uses_member.rows.clone()
}

#[test]
fn rows_after_edit_ac_5_reads() {
    crate::test_process::run_test(None, || {
        let (graph, root) = root("edit-reads", true);
        let index = load_graph_index(&graph, &root);
        index.content_keys.set_all_current(true);
        let mut cache = LineCache::for_index(&index);
        let rows = member_rows(&index, &mut cache);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source, "void Go(Service s) { s.Run(); }");
        assert!(!rows[0].stale);
        assert_eq!(cache.disk_reads(), 1, "the check reads no file again");

        std::fs::write(root.join(CALLER), format!("// above\n{CALLER_CS}")).unwrap();
        let mut cache = LineCache::for_index(&index);
        let rows = member_rows(&index, &mut cache);
        assert_eq!(rows.len(), 1, "the recorded caller stays");
        assert!(rows[0].stale && rows[0].source.is_empty());
        assert_eq!(cache.disk_reads(), 1);

        index.content_keys.set_all_current(false);
        let mut cache = LineCache::for_index(&index);
        member_rows(&index, &mut cache);
        assert_eq!(
            cache.disk_reads(),
            2,
            "without a fresh index the declaring file is compared too, once"
        );
    })
}

#[test]
fn rows_after_edit_ac_5_the_token_test_applies_without_a_recorded_change() {
    crate::test_process::run_test(None, || {
        for keyed in [true, false] {
            let (mut graph, root) = root("edit-token", keyed);
            for edge in &mut graph.edges {
                if let graph::Edge::UsesMember { from_line, .. } = edge {
                    *from_line = 2;
                }
            }
            let index = load_graph_index(&graph, &root);
            let rows = member_rows(&index, &mut LineCache::for_index(&index));
            assert!(rows.is_empty(), "keyed {keyed}: line 2 has no call");
        }

        let (graph, root) = root("edit-unknown", false);
        std::fs::write(root.join(CALLER), format!("// above\n{CALLER_CS}")).unwrap();
        let index = load_graph_index(&graph, &root);
        let rows = member_rows(&index, &mut LineCache::for_index(&index));
        assert!(rows.is_empty(), "a file without a key keeps the old rule");
    })
}
