use super::*;

fn isolated(fx: &Fixture) {
    let remaining = facts(fx);
    assert_eq!(remaining.len(), 2, "{remaining:?}");
    for file in ["src/A/Explicit.cs", "src/B/Second.cs"] {
        assert!(remaining.iter().any(|fact| fact["file"] == file));
    }
    assert_eq!(fx.record()["state"], "published");
    assert_eq!(query(fx), "fresh");
}

fn setup(prefix: &str) -> Fixture {
    let fx = mapped(prefix);
    fx.write("Directory.Build.props", USING);
    fx.write("src/A/Explicit.cs", "using MassTransit; namespace Fixture; [EntityName(\"explicit\")] public class Independent {}");
    fx
}

#[test]
fn transport_usings_ac_4_ignored_dependencies_refuse_when_absent_and_present() {
    crate::test_process::run_test(None, || {
        for (path, props) in [
            ("src/A/Local.props", "<Project><Import Project=\"Local.props\" Condition=\"Exists('Local.props')\"/><ItemGroup><Using Include=\"MassTransit\"/></ItemGroup></Project>"),
            ("src/A/Local.props", "<Project><Import Project=\"Local.props\"/><ItemGroup><Using Include=\"MassTransit\"/></ItemGroup></Project>"),
            ("src/A/flag.txt", "<Project><ItemGroup Condition=\"!Exists('flag.txt')\"><Using Include=\"MassTransit\"/></ItemGroup></Project>"),
            ("src/A/Shared.props", "<Project><Import Project=\"$([MSBuild]::GetPathOfFileAbove('Shared.props', '$(MSBuildThisFileDirectory)'))\"/></Project>"),
            ("src/A/Shared.props", "<Project><Import Project=\"$([MSBuild]::GetDirectoryNameOfFileAbove('$(MSBuildThisFileDirectory)', 'Shared.props'))/Shared.props\"/></Project>"),
        ] {
            let fx = setup("transport-ignored-dependencies");
            fx.write(".gitignore", &format!("/{path}\n"));
            fx.write("src/A/Directory.Build.props", props);
            fx.write("Shared.props", USING);
            for (at, present) in [false, true, false].into_iter().enumerate() {
                if present {
                    fx.write(path, "<Project/>");
                } else if fx.root.join(path).exists() {
                    fx.remove(path);
                }
                if at > 0 {
                    isolated(&fx);
                }
                map(&fx, ".");
                isolated(&fx);
                assert!(!fx.record()["config_inputs"].as_object().unwrap().contains_key(path));
                assert!(map(&fx, ".").contains("graph unchanged"));
            }
        }
    })
}

#[test]
fn transport_usings_ac_5_ignored_default_candidates_do_not_fall_back_to_ancestors() {
    crate::test_process::run_test(None, || {
        for name in ["Directory.Build.props", "Directory.Build.targets"] {
            let fx = setup("transport-ignored-default");
            let path = format!("src/A/{name}");
            fx.write(".gitignore", &format!("/{path}\n"));
            for (at, present) in [false, true, false].into_iter().enumerate() {
                if present {
                    fx.write(&path, "<Project/>");
                } else if fx.root.join(&path).exists() {
                    fx.remove(&path);
                }
                if at > 0 {
                    isolated(&fx);
                }
                map(&fx, ".");
                isolated(&fx);
                assert!(!fx.record()["config_inputs"]
                    .as_object()
                    .unwrap()
                    .contains_key(&path));
            }
        }
    })
}

#[cfg(unix)]
#[test]
fn transport_usings_ac_4_symlink_import_refuses_only_its_unit() {
    crate::test_process::run_test(None, || {
        let fx = setup("transport-symlink-import");
        fx.write("src/A/Directory.Build.props", "<Project><Import Project=\"link/Local.props\"/><ItemGroup><Using Include=\"MassTransit\"/></ItemGroup></Project>");
        fx.write("shared/Local.props", "<Project/>");
        std::os::unix::fs::symlink("../../shared", fx.root.join("src/A/link")).unwrap();
        map(&fx, ".");
        isolated(&fx);
        assert!(map(&fx, ".").contains("graph unchanged"));
        fx.remove("shared/Local.props");
        map(&fx, ".");
        isolated(&fx);
    })
}

#[test]
fn transport_usings_ac_4_tracked_import_keeps_git_ignore_exception() {
    crate::test_process::run_test(None, || {
        let fx = setup("transport-tracked-import");
        fx.write("src/A/Local.props", USING);
        fx.commit_all("tracked configuration");
        fx.write(".gitignore", "Local.props\n");
        fx.write(
            "src/A/Directory.Build.props",
            "<Project><Import Project=\"Local.props\"/></Project>",
        );
        map(&fx, ".");
        assert_eq!(facts(&fx).len(), 3);
        assert_eq!(query(&fx), "fresh");
        assert!(fx.record()["config_inputs"]["src/A/Local.props"].is_string());
    })
}

#[cfg(unix)]
#[test]
fn transport_usings_ac_5_symlink_appearance_invalidates_missing_lookups() {
    crate::test_process::run_test(None, || {
        for (import, link, target, scope, initial) in [
            (
                "link/Local.props",
                "src/A/link",
                "../../shared/target",
                ".",
                3,
            ),
            (
                "../../shared/link/Local.props",
                "shared/link",
                "target",
                "src/A",
                2,
            ),
            (
                "Local.props",
                "src/A/Local.props",
                "../../shared/target/Local.props",
                ".",
                3,
            ),
        ] {
            let fx = setup("transport-symlink-appearance");
            fx.write(
                "shared/target/Local.props",
                "<Project><ItemGroup><Using Remove=\"MassTransit\"/></ItemGroup></Project>",
            );
            fx.write("src/A/Directory.Build.props", &format!("<Project><ItemGroup><Using Include=\"MassTransit\"/></ItemGroup><Import Project=\"{import}\" Condition=\"Exists('{import}')\"/></Project>"));
            map(&fx, scope);
            assert_eq!(facts(&fx).len(), initial);
            assert_eq!(query(&fx), "fresh");
            std::os::unix::fs::symlink(target, fx.root.join(link)).unwrap();
            assert_ne!(query(&fx), "fresh", "{import}");
            map(&fx, scope);
            assert_eq!(facts(&fx).len(), initial - 1);
            assert_eq!(fx.record()["state"], "published");
            assert_eq!(query(&fx), "fresh");
            fx.write("shared/target/Local.props", "<Project/>");
            assert_eq!(query(&fx), "fresh");
            assert!(map(&fx, scope).contains("graph unchanged"));
        }
    })
}

#[test]
fn transport_usings_ac_7_gitlink_projects_keep_required_reads_and_source_evidence() {
    crate::test_process::run_test(None, || {
        let fx = setup("transport-gitlink-project");
        fixture::git(&fx.root, &["init", "-q", "vendor"]);
        fx.write("vendor/App.csproj", PROJECT);
        fx.write("vendor/Anchor.cs", "using MassTransit; namespace Fixture; [EntityName(\"vendor\")] public class VendorAnchor {}");
        fx.write("vendor/Directory.Build.props", "<Project><PropertyGroup><IsTestProject>true</IsTestProject></PropertyGroup><ItemGroup><Using Include=\"MassTransit\"/></ItemGroup></Project>");
        fx.write(
            "vendor/Implicit.cs",
            "namespace Fixture; [EntityName(\"unproven\")] public class Unproven {}",
        );
        let head = fixture::git(&fx.root, &["rev-parse", "HEAD"]);
        fixture::git(
            &fx.root,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{},vendor", head.trim()),
            ],
        );
        map(&fx, ".");
        let graph: Value = serde_json::from_str(&fx.read_abs(&fx.graph_path())).unwrap();
        assert!(
            graph["units"]
                .as_array()
                .unwrap()
                .iter()
                .any(|unit| unit["id"] == "vendor/App.csproj" && unit["test"] == true),
            "{}",
            graph["units"]
        );
        assert!(facts(&fx)
            .iter()
            .any(|fact| fact["file"] == "vendor/Anchor.cs"));
        assert!(facts(&fx)
            .iter()
            .any(|fact| fact["file"] == "src/B/Second.cs"));
        assert!(!facts(&fx)
            .iter()
            .any(|fact| fact["file"] == "vendor/Implicit.cs"));
        assert_eq!(fx.record()["state"], "published");
        assert!(map(&fx, ".").contains("graph unchanged"));
    })
}
