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

#[cfg(unix)]
#[test]
fn map_ignore_spawn_ac1_project_evaluation_and_certification_share_git() {
    crate::test_process::run_test(None, || {
        use std::collections::BTreeMap;
        use std::os::unix::fs::PermissionsExt;

        let fx = Fixture::empty("cold-map-ignore-spawns");
        fx.write("src/A/Anchor.cs", ANCHOR);
        fx.write("src/B/Second.cs", &ANCHOR.replace("Anchor", "Second"));
        fx.commit_all("sources");
        let real_git = test_process::clean_command("/usr/bin/which")
            .arg("git")
            .output()
            .unwrap();
        assert!(real_git.status.success(), "{real_git:?}");
        let tools = fx.base.join("tools");
        fs::create_dir(&tools).unwrap();
        let shim = tools.join("git");
        fs::write(
            &shim,
            r#"#!/bin/sh
(
    while [ "$#" -gt 0 ]; do
        case "$1" in
            -C|-c|--git-dir|--work-tree) shift 2 ;;
            --no-optional-locks|--literal-pathspecs) shift ;;
            *) break ;;
        esac
    done
    printf '%s\n' "$1" >> "$GIT_COMMAND_LOG"
)
exec "$REAL_GIT" "$@"
"#,
        )
        .unwrap();
        fs::set_permissions(shim, fs::Permissions::from_mode(0o755)).unwrap();
        let run = |scope: &str| {
            let log = fx.base.join("git.log");
            fs::write(&log, "").unwrap();
            let path = std::env::join_paths(
                std::iter::once(std::path::PathBuf::from(tools.as_os_str()))
                    .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
            )
            .unwrap();
            let output = fx
                .devscout_in(&fx.root)
                .args(["map", scope])
                .env("PATH", path)
                .env("REAL_GIT", String::from_utf8_lossy(&real_git.stdout).trim())
                .env("GIT_COMMAND_LOG", &log)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            assert!(
                String::from_utf8_lossy(&output.stdout).contains("rebuilt"),
                "{output:?}"
            );
            let mut counts = BTreeMap::new();
            for command in fs::read_to_string(log).unwrap().lines() {
                *counts.entry(command.to_owned()).or_insert(0) += 1;
            }
            counts
        };
        let empty = run(".");
        assert_eq!(empty.get("check-ignore"), None, "{empty:?}");

        fs::remove_dir_all(fx.root.join(".git/scout")).unwrap();
        fx.write("src/A/App.csproj", PROJECT);
        fx.write("src/B/App.csproj", PROJECT);
        fx.write(
            "Directory.Build.props",
            r#"<Project><Import Project="common/Usings.props"/></Project>"#,
        );
        fx.write(
            "common/Usings.props",
            r#"<Project><Import Project="base/Shared.props"/></Project>"#,
        );
        fx.write("common/base/Shared.props", USING);
        let projects = run(".");
        assert_eq!(facts(&fx).len(), 2);
        assert!(fx.record()["config_inputs"]["common/base/Shared.props"].is_string());
        assert_eq!(
            projects.get("check-ignore").copied(),
            Some(1),
            "{projects:?}"
        );
    })
}

#[cfg(unix)]
const PROJECT_POLICY_GIT: &str = r#"#!/bin/sh
(
    while [ "$#" -gt 0 ]; do
        case "$1" in
            -C|-c|--git-dir|--work-tree) shift 2 ;;
            --no-optional-locks|--literal-pathspecs) shift ;;
            *) break ;;
        esac
    done
    case "$*" in
        'config --includes --null --list') label=project-config ;;
        'config --includes --null --path --get core.excludesFile')
            label=project-excludes
            if [ "$GIT_TEST_MODE" = refuse ]; then
                printf '%s\n' "$label" >> "$GIT_COMMAND_LOG"
                exit 128
            fi ;;
        'ls-files --stage -z') label=staged ;;
        'ls-files --others --ignored '*) label=ignored ;;
        'rev-parse HEAD') label=head ;;
        *) label="$1" ;;
    esac
    printf '%s\n' "$label" >> "$GIT_COMMAND_LOG"
    if [ "$label" = check-ignore ] && [ "$GIT_TEST_MODE" = change ]; then
        "$REAL_GIT" -C "$GIT_TEST_ROOT" config core.excludesFile "$GIT_TEST_EXCLUDES" || exit 128
    fi
) || exit "$?"
exec "$REAL_GIT" "$@"
"#;

#[cfg(unix)]
#[test]
fn cold_map_git_children_ac3_resolves_only_configured_excludes_paths() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::PermissionsExt;

        let fx = Fixture::empty("cold-map-project-policy");
        fx.write("src/A/Anchor.cs", ANCHOR);
        fx.write("src/A/App.csproj", PROJECT);
        fx.write("Directory.Build.props", USING);
        fx.commit_all("project");

        let real_git = test_process::clean_command("/usr/bin/which")
            .arg("git")
            .output()
            .unwrap();
        assert!(real_git.status.success(), "{real_git:?}");
        let tools = fx.base.join("tools");
        fs::create_dir(&tools).unwrap();
        let shim = tools.join("git");
        fs::write(&shim, PROJECT_POLICY_GIT).unwrap();
        fs::set_permissions(shim, fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::join_paths(
            std::iter::once(std::path::PathBuf::from(tools.as_os_str()))
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        let global = fx.base.join("git.config");
        let excludes = fx.base.join("git.excludes");
        fs::write(&global, "").unwrap();
        fs::write(&excludes, "").unwrap();

        let run = |scope: &str, mode: &str| {
            let log = fx.base.join("git.log");
            let index = fs::read(fx.root.join(".git/index")).unwrap();
            fs::write(&log, "").unwrap();
            let output = fx
                .devscout_in(&fx.root)
                .args(["map", scope])
                .env("PATH", &path)
                .env("REAL_GIT", String::from_utf8_lossy(&real_git.stdout).trim())
                .env("GIT_CONFIG_GLOBAL", &global)
                .env("GIT_COMMAND_LOG", &log)
                .env("GIT_TEST_MODE", mode)
                .env("GIT_TEST_ROOT", &fx.root)
                .env("GIT_TEST_EXCLUDES", &excludes)
                .output()
                .unwrap();
            assert_eq!(fs::read(fx.root.join(".git/index")).unwrap(), index);
            assert!(!fx.root.join(".git/index.lock").exists());
            (output, fs::read_to_string(log).unwrap())
        };
        let count = |log: &str, name: &str| log.lines().filter(|line| *line == name).count();

        let (clean, log) = run(".", "");
        assert!(clean.status.success(), "{clean:?}");
        assert_eq!(facts(&fx).len(), 1);
        assert_eq!(count(&log, "project-excludes"), 0, "{log}");
        assert_eq!(count(&log, "project-config"), 2, "{log}");
        assert_eq!(count(&log, "ignored"), 3, "{log}");
        assert_eq!(count(&log, "staged"), 1, "{log}");
        assert_eq!(count(&log, "check-ignore"), 1, "{log}");
        assert_eq!(count(&log, "status"), 2, "{log}");
        assert_eq!(count(&log, "head"), 2, "{log}");

        let (changed, log) = run("src/A", "change");
        assert!(!changed.status.success(), "{changed:?}");
        assert!(
            String::from_utf8_lossy(&changed.stdout).contains("project ignore policy changed"),
            "{changed:?}"
        );
        assert_eq!(count(&log, "project-config"), 2, "{log}");
        assert_eq!(count(&log, "project-excludes"), 1, "{log}");

        let (configured, log) = run(".", "");
        assert!(configured.status.success(), "{configured:?}");
        assert_eq!(count(&log, "project-excludes"), 2, "{log}");

        let (refused, log) = run(".", "refuse");
        assert!(!refused.status.success(), "{refused:?}");
        assert!(
            String::from_utf8_lossy(&refused.stdout)
                .contains("project ignore policy could not be read"),
            "{refused:?}"
        );
        assert_eq!(count(&log, "project-excludes"), 1, "{log}");
    })
}
