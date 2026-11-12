mod excluded;
#[path = "../freshness_fixture/mod.rs"]
mod fixture;
use fixture::test_process;

use fixture::{state_of, Fixture};
use serde_json::Value;
use std::fs;

const PROJECT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net8.0</TargetFramework></PropertyGroup></Project>";
const USING: &str = "<Project><ItemGroup><Using Include=\"MassTransit\"/></ItemGroup></Project>";
const ANCHOR: &str = "namespace Fixture; [EntityName(\"queue-a\")] public class Anchor {}";

fn mapped(prefix: &str) -> Fixture {
    Fixture::mapped(
        prefix,
        &[
            ("src/A/App.csproj", PROJECT),
            ("src/A/Anchor.cs", ANCHOR),
            ("src/B/App.csproj", PROJECT),
            (
                "src/B/Second.cs",
                "namespace Fixture; [EntityName(\"queue-b\")] public class SecondAnchor {}",
            ),
        ],
    )
    .0
}
fn map(fx: &Fixture, scope: &str) -> String {
    let out = fx.run(&["map", scope]);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}
fn facts(fx: &Fixture) -> Vec<Value> {
    let graph: Value = serde_json::from_str(&fx.read_abs(&fx.graph_path())).unwrap();
    graph["transport"].as_array().cloned().unwrap_or_default()
}
fn query(fx: &Fixture) -> String {
    state_of(&fx.run(&["refs", "Anchor", "--json"]))
}

#[test]
fn transport_usings_ac_5_shared_defaults_change_without_source_edits_and_stay_warm() {
    crate::test_process::run_test(None, || {
        let fx = mapped("transport-shared-inputs");
        assert!(facts(&fx).is_empty());
        fx.write("Directory.Build.props", USING);
        assert_eq!(query(&fx), "stale");
        map(&fx, ".");
        assert_eq!(facts(&fx).len(), 2);
        assert_eq!(query(&fx), "fresh");
        let graph = fs::read(fx.graph_path()).unwrap();
        assert!(map(&fx, ".").contains("graph unchanged"));
        assert_eq!(fs::read(fx.graph_path()).unwrap(), graph);
        let path = fx.root.join("Directory.Build.props");
        let mtime = fs::metadata(&path).unwrap().modified().unwrap();
        fx.write(
            "Directory.Build.props",
            &USING.replace("MassTransit", "Other.Space"),
        );
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
        assert_eq!(query(&fx), "stale");
        map(&fx, ".");
        assert!(facts(&fx).is_empty());
        fx.remove("Directory.Build.props");
        assert_eq!(query(&fx), "stale");
        map(&fx, ".");
        assert_eq!(query(&fx), "fresh");
    })
}

#[test]
fn transport_usings_ac_5_nearer_targets_imports_and_exists_are_watched_outside_scope() {
    crate::test_process::run_test(None, || {
        let fx = mapped("transport-scope-inputs");
        fx.write("shared/Extra.props", USING);
        fx.write("Directory.Build.props", "<Project><Import Project=\"shared/Extra.props\" Condition=\"Exists('Flag.txt')\"/></Project>");
        map(&fx, "src/A");
        assert!(facts(&fx).is_empty());
        fx.write("src/A/Flag.txt", "flag");
        assert_eq!(query(&fx), "stale");
        map(&fx, "src/A");
        assert_eq!(facts(&fx).len(), 1);
        fx.write("shared/Extra.props", "<Project/>");
        assert_eq!(query(&fx), "stale");
        map(&fx, "src/A");
        assert!(facts(&fx).is_empty());
        fx.write("shared/Extra.props", USING);
        map(&fx, "src/A");
        assert_eq!(facts(&fx).len(), 1);
        fx.write("src/Directory.Build.props", "<Project/>");
        assert_eq!(query(&fx), "stale");
        map(&fx, "src/A");
        assert!(facts(&fx).is_empty());
        fx.remove("src/Directory.Build.props");
        map(&fx, "src/A");
        assert_eq!(facts(&fx).len(), 1);
        fx.write(
            "Directory.Build.targets",
            "<Project><ItemGroup><Using Remove=\"MassTransit\"/></ItemGroup></Project>",
        );
        assert_eq!(query(&fx), "stale");
        map(&fx, "src/A");
        assert!(facts(&fx).is_empty());
        fx.remove("Directory.Build.targets");
        map(&fx, "src/A");
        assert_eq!(facts(&fx).len(), 1);
        fx.remove("shared/Extra.props");
        assert_eq!(query(&fx), "stale");
        map(&fx, "src/A");
        assert!(facts(&fx).is_empty());
        assert_eq!(query(&fx), "fresh");
    })
}

#[test]
fn transport_usings_ac_5_new_upward_match_changes_evidence() {
    crate::test_process::run_test(None, || {
        let fx = mapped("transport-upward-inputs");
        fx.write("Directory.Build.props", "<Project><Import Project=\"$([MSBuild]::GetPathOfFileAbove('Shared.props', '$(MSBuildProjectDirectory)'))\"/></Project>");
        fx.write("Shared.props", USING);
        map(&fx, "src/A");
        assert_eq!(facts(&fx).len(), 1);
        fx.write("src/Shared.props", "<Project/>");
        assert_eq!(query(&fx), "stale");
        map(&fx, "src/A");
        assert!(facts(&fx).is_empty());
    })
}

#[test]
fn transport_usings_ac_7_shapes_and_source_evidence_survive_refusal() {
    crate::test_process::run_test(None, || {
        let fx = mapped("transport-contracts");
        fx.write("src/A/Explicit.cs", "using MassTransit; namespace Fixture; [EntityName(\"explicit\")] public class Independent {} ");
        map(&fx, ".");
        let units =
            serde_json::from_str::<Value>(&fx.read_abs(&fx.graph_path())).unwrap()["units"].clone();
        assert_eq!(facts(&fx).len(), 1);
        fx.write("Directory.Build.props", USING);
        map(&fx, ".");
        assert_eq!(facts(&fx).len(), 3);
        let graph: Value = serde_json::from_str(&fx.read_abs(&fx.graph_path())).unwrap();
        assert_eq!(graph["units"], units);
        fx.write(
            "src/A/Directory.Build.props",
            "<Project><Import Project=\"Missing.props\"/></Project>",
        );
        map(&fx, ".");
        let remaining = facts(&fx);
        assert_eq!(remaining.len(), 2);
        assert!(remaining
            .iter()
            .any(|fact| fact["file"] == "src/A/Explicit.cs"));
        assert!(remaining
            .iter()
            .any(|fact| fact["file"] == "src/B/Second.cs"));
    })
}

#[cfg(unix)]
#[test]
fn transport_usings_ac_7_mapping_uses_no_build_tool_with_missing_and_sentinel_tools() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::PermissionsExt;
        let fx = mapped("transport-no-build-tools");
        fx.write("Directory.Build.props", USING);
        let tools = fx.base.join("tools");
        fs::create_dir_all(&tools).unwrap();
        // Git remains available because freshness and ignore discovery use it.
        let git = test_process::clean_command("/usr/bin/which")
            .arg("git")
            .output()
            .unwrap();
        std::os::unix::fs::symlink(
            String::from_utf8(git.stdout).unwrap().trim(),
            tools.join("git"),
        )
        .unwrap();
        let log = fx.base.join("tool.log");
        for sentinels in [false, true] {
            if sentinels {
                for name in ["dotnet", "msbuild", "MSBuild"] {
                    let path = tools.join(name);
                    fs::write(
                        &path,
                        format!("#!/bin/sh\necho called >> '{}'\nexit 97\n", log.display()),
                    )
                    .unwrap();
                    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
                }
            }
            for args in [vec!["map", "."], vec!["map", ".", "--no-semantic"]] {
                let output = test_process::devscout_command()
                    .current_dir(&fx.root)
                    .args(args)
                    .env("HOME", &fx.home)
                    .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
                    .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
                    .env("PATH", &tools)
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{output:?}");
            }
        }
        assert!(!log.exists(), "mapping invoked a build tool");
        assert_eq!(facts(&fx).len(), 2);
    })
}

#[test]
fn transport_usings_ac_4_unrelated_ignored_condition_is_not_an_input() {
    crate::test_process::run_test(None, || {
        let fx = mapped("transport-unrelated-condition");
        fx.write(".gitignore", "ignored.flag\n");
        fx.write("src/A/ignored.flag", "ignored");
        fx.write("src/B/ignored.flag", "ignored");
        fx.write("Directory.Build.props", "<Project><PropertyGroup Condition=\"Exists('ignored.flag')\"><Unused>true</Unused></PropertyGroup><ItemGroup><Using Include=\"MassTransit\"/></ItemGroup></Project>");
        map(&fx, ".");
        assert_eq!(facts(&fx).len(), 2);
        assert_eq!(query(&fx), "fresh");
        assert!(fx.record()["config_inputs"]
            .as_object()
            .unwrap()
            .keys()
            .all(|path| !path.ends_with("ignored.flag")));
    })
}
