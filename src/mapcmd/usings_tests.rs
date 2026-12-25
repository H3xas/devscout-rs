use super::*;

#[test]
fn transport_usings_ac_5_changed_snapshot_leaves_marker_and_next_map_recovers() {
    crate::test_process::run_test(None, || {
        let root = crate::test_process::fresh_dir("transport-input-publication");
        let git = crate::test_process::git_command()
            .args(["init", "-q"])
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(git.status.success());
        fs::write(
            root.join("App.csproj"),
            "<Project Sdk=\"Microsoft.NET.Sdk\"/>",
        )
        .unwrap();
        fs::write(
            root.join("Anchor.cs"),
            "namespace Fixture; [EntityName(\"queue\")] public class Anchor {}",
        )
        .unwrap();
        let props = root.join("Directory.Build.props");
        fs::write(&props, "<Project/>").unwrap();
        crate::project::inputs::before_certify(&root, move || {
            fs::write(
                props,
                "<Project><ItemGroup><Using Include=\"MassTransit\"/></ItemGroup></Project>",
            )
            .unwrap();
        });
        assert!(map_repo(&root, &[".".into()], MapOptions::default()).is_err());
        let record: serde_json::Value = serde_json::from_slice(
            &fs::read(freshness::record::record_path(&root).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(record["state"], "in-progress");
        let report = map_repo(&root, &[".".into()], MapOptions::default()).unwrap();
        assert!(report.graph_rebuilt);
        let graph = graph::read_graph(&root).unwrap();
        assert_eq!(graph.transport.len(), 1);
        let record: serde_json::Value = serde_json::from_slice(
            &fs::read(freshness::record::record_path(&root).unwrap()).unwrap(),
        )
        .unwrap();
        assert_ne!(record["state"], "in-progress");
        assert_eq!(
            record["config_inputs"]["Directory.Build.props"],
            freshness::record::sha256_hex(&fs::read(root.join("Directory.Build.props")).unwrap())
        );
    })
}
