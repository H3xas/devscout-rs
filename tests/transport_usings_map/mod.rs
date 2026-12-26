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
classify() {
    while [ "$#" -gt 0 ]; do
        case "$1" in
            -C|-c|--git-dir|--work-tree) shift 2 ;;
            --no-optional-locks|--literal-pathspecs) shift ;;
            *) break ;;
        esac
    done
    case "$*" in
        'config --includes --null --list') label=project-config ;;
        'config --includes --null --path --get core.excludesFile') label=project-excludes ;;
        'ls-files --stage -z') label=staged ;;
        'ls-files --others --ignored '*) label=ignored ;;
        'rev-parse --path-format=absolute --git-path index --git-path info/exclude --shared-index-path')
            label=project-paths ;;
        'config --includes --show-scope -z --list') label=program-settings ;;
        'rev-parse HEAD') label=head ;;
        *) label="$1" ;;
    esac
}
classify "$@"
printf '%s\n' "$label" >> "$GIT_COMMAND_LOG"
if [ "$GIT_TEST_MODE" = transient ]; then
    if [ "$label" = project-paths ] && [ ! -e "$GIT_WINDOW_MARKER" ]; then
        "$REAL_GIT" -C "$GIT_TEST_ROOT" config core.excludesFile "$GIT_TEST_EXCLUDES" || exit 128
        : > "$GIT_WINDOW_MARKER"
    elif [ "$label" = check-ignore ]; then
        "$REAL_GIT" "$@"
        status=$?
        "$REAL_GIT" -C "$GIT_TEST_ROOT" config --unset core.excludesFile || exit 128
        exit "$status"
    fi
fi
exec "$REAL_GIT" "$@"
"#;

#[cfg(unix)]
fn project_policy_fixture(label: &str) -> Fixture {
    let fx = Fixture::empty(label);
    fx.write("src/A/Anchor.cs", ANCHOR);
    fx.write("src/A/App.csproj", PROJECT);
    fx.write("Directory.Build.props", USING);
    fx.commit_all("project");
    fx
}

#[cfg(unix)]
fn map_with_project_policy_log(fx: &Fixture, mode: &str) -> (std::process::Output, String) {
    use std::os::unix::fs::PermissionsExt;

    let real_git = test_process::clean_command("/usr/bin/which")
        .arg("git")
        .output()
        .unwrap();
    assert!(real_git.status.success(), "{real_git:?}");
    let tools = fx.base.join("tools");
    fs::create_dir(&tools).unwrap();
    let shim = tools.join("git");
    fs::write(&shim, PROJECT_POLICY_GIT).unwrap();
    fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::join_paths(
        std::iter::once(std::path::PathBuf::from(tools.as_os_str()))
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let global = fx.base.join("git.config");
    let excludes = fx.base.join("git.excludes");
    let log = fx.base.join("git.log");
    let marker = fx.base.join("window-entered");
    fs::write(&global, "").unwrap();
    fs::write(&excludes, "Directory.Build.props\n").unwrap();
    let local = fx.root.join(".git/config");
    // Whole-second timestamp checks also run on files created by the fixture.
    for path in [&shim, &global, &local] {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
    }
    let config = fs::read(&local).unwrap();
    let index = fs::read(fx.root.join(".git/index")).unwrap();
    let output = fx
        .devscout_in(&fx.root)
        .args(["map", "."])
        .env("PATH", &path)
        .env("REAL_GIT", String::from_utf8_lossy(&real_git.stdout).trim())
        .env("GIT_CONFIG_GLOBAL", &global)
        .env("GIT_COMMAND_LOG", &log)
        .env("GIT_TEST_MODE", mode)
        .env("GIT_TEST_ROOT", &fx.root)
        .env("GIT_TEST_EXCLUDES", &excludes)
        .env("GIT_WINDOW_MARKER", &marker)
        .output()
        .unwrap();
    assert_eq!(fs::read(&local).unwrap(), config);
    assert_eq!(fs::read(fx.root.join(".git/index")).unwrap(), index);
    assert!(!fx.root.join(".git/index.lock").exists());
    if mode == "transient" {
        assert!(marker.exists(), "{output:?}");
    }
    (output, fs::read_to_string(log).unwrap())
}

#[cfg(unix)]
#[test]
fn cold_map_git_children_ac3_pins_the_clean_project_observation_count() {
    crate::test_process::run_test(None, || {
        let fx = project_policy_fixture("cold-project-git-count");
        let (output, log) = map_with_project_policy_log(&fx, "");
        assert!(output.status.success(), "{output:?}");
        assert_eq!(facts(&fx).len(), 1);
        assert_eq!(log.lines().count(), 20, "{log}");
        for (command, expected) in [
            ("project-excludes", 2),
            ("project-config", 2),
            ("project-paths", 2),
            ("ignored", 3),
            ("staged", 1),
            ("check-ignore", 1),
            ("program-settings", 2),
            ("status", 2),
            ("head", 2),
        ] {
            assert_eq!(
                log.lines().filter(|line| *line == command).count(),
                expected,
                "{log}"
            );
        }
    })
}

#[cfg(unix)]
#[test]
fn cold_map_git_policy_window_ac3_refuses_a_transient_excludes_change() {
    crate::test_process::run_test(None, || {
        let fx = project_policy_fixture("transient-project-excludes");
        let (output, log) = map_with_project_policy_log(&fx, "transient");
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert_eq!(
            output.stdout,
            b"error: incomplete index publication: project ignore policy changed\n"
        );
        assert!(output.stderr.is_empty(), "{output:?}");
        assert_eq!(fx.record()["state"], "in-progress");
        assert_eq!(
            log.lines()
                .filter(|line| *line == "project-excludes")
                .count(),
            2,
            "{log}"
        );
    })
}
