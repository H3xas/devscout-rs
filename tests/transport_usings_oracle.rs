//! Checked-in evidence keeps the static evaluator independent of installed build tools.

mod test_process;
mod transport_usings_support;

#[test]
fn transport_usings_ac_6_replay_pinned_oracle() {
    let oracle = transport_usings_support::oracle();
    assert_eq!(oracle["sdk"], "8.0.121");
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/transport-usings/cases.json")).unwrap();
    let recorded: Vec<_> = oracle["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| serde_json::json!({"name": case["name"], "refused":case["refused"]}))
        .collect();
    assert_eq!(serde_json::json!(recorded), manifest);
    for case in oracle["cases"].as_array().unwrap() {
        transport_usings_support::assert_case(case);
    }
}

#[test]
#[ignore = "requires the pinned .NET SDK"]
fn transport_usings_ac_6_live_pinned_oracle() {
    crate::test_process::run_test(None, || {
        use std::{fs, path::Path};
        let scratch = test_process::fresh_dir("transport-oracle");
        fn copy(source: &Path, target: &Path) {
            fs::create_dir_all(target).unwrap();
            for entry in fs::read_dir(source).unwrap() {
                let path = entry.unwrap().path();
                let destination = target.join(path.file_name().unwrap());
                if path.is_dir() {
                    copy(&path, &destination);
                } else {
                    fs::copy(&path, destination).unwrap();
                }
            }
        }
        let fixtures = scratch.join("fixtures");
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/transport-usings"),
            &fixtures,
        );
        let home = scratch.join("home");
        fs::create_dir_all(&home).unwrap();
        let dotnet = std::env::var_os("TRANSPORT_ORACLE_DOTNET").unwrap_or_else(|| "dotnet".into());
        let command = |cwd: &Path| {
            let mut cmd = test_process::clean_command(&dotnet);
            cmd.current_dir(cwd)
                .env("HOME", &home)
                .env("DOTNET_CLI_HOME", &home)
                .env("SCOUT_REGISTRY", scratch.join("registry.json"))
                .env("SCOUT_CONTENT_DB", scratch.join("content.db"))
                .env("NUGET_PACKAGES", scratch.join("packages"))
                .env("DOTNET_SKIP_FIRST_TIME_EXPERIENCE", "1")
                .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
                .env("DOTNET_NOLOGO", "true")
                .env("DOTNET_GENERATE_ASPNET_CERTIFICATE", "false")
                .env("MSBuildEnableWorkloadResolver", "false");
            cmd
        };
        let version = command(&fixtures)
            .arg("--version")
            .output()
            .expect("pinned SDK is required");
        assert!(version.status.success(), "SDK version check failed");
        assert_eq!(String::from_utf8_lossy(&version.stdout).trim(), "8.0.121");
        for case in transport_usings_support::oracle()["cases"]
            .as_array()
            .unwrap()
        {
            let name = case["name"].as_str().unwrap();
            let output = command(&fixtures.join(name).join("app"))
                .args([
                    "msbuild",
                    "Fixture.csproj",
                    "-getProperty:ImplicitUsings",
                    "-getItem:Using",
                ])
                .output()
                .unwrap();
            let diagnostics = String::from_utf8_lossy(&output.stdout).to_string()
                + &String::from_utf8_lossy(&output.stderr);
            let codes: std::collections::BTreeSet<_> = diagnostics
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|word| {
                    word.len() == 7
                        && word.starts_with("MSB")
                        && word[3..].bytes().all(|c| c.is_ascii_digit())
                })
                .collect();
            assert_eq!(
                serde_json::json!(codes),
                case["diagnostics"],
                "{name}: normalized diagnostics"
            );
            if case["error"] == true {
                assert!(
                    !output.status.success(),
                    "{name}: expected evaluation error"
                );
            } else {
                assert!(
                    output.status.success(),
                    "{name}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                let stdout = String::from_utf8(output.stdout).unwrap();
                let start = stdout.find('{').expect("oracle JSON");
                let preamble = stdout[..start].trim();
                assert!(preamble.is_empty() || preamble == "An issue was encountered verifying workloads. For more information, run \"dotnet workload update\".", "unexpected preamble: {preamble}");
                let stderr = String::from_utf8(output.stderr).unwrap();
                assert!(
                    stderr.trim().is_empty()
                        || stderr
                            .lines()
                            .all(|line| line.starts_with("CSSM_ModuleLoad():")
                                || (matches!(name, "repeated-import" | "cycle")
                                    && line.contains("warning MSB4011:")
                                    && line.contains("This subsequent import will be ignored."))),
                    "unexpected diagnostics: {stderr}"
                );
                let data: serde_json::Value = serde_json::from_str(&stdout[start..]).unwrap();
                assert_eq!(
                    data["Properties"]["ImplicitUsings"], case["implicit"],
                    "{name}"
                );
                let items: Vec<_> = data["Items"]["Using"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|item| {
                        item.get("Alias").is_none()
                            && item
                                .get("Static")
                                .and_then(|v| v.as_str())
                                .is_none_or(|v| !v.eq_ignore_ascii_case("true"))
                    })
                    .map(|item| item["Identity"].as_str().unwrap().to_string())
                    .collect();
                assert_eq!(
                    serde_json::json!(items),
                    case["items"],
                    "{name}: item order"
                );
                let mut normalized = items;
                normalized.sort();
                normalized.dedup();
                assert_eq!(serde_json::json!(normalized), case["namespaces"], "{name}");
            }
            transport_usings_support::assert_case(case);
            println!("{name}: pinned oracle and static evidence agree with recorded expectations");
        }
    })
}

#[test]
fn transport_usings_ac_6_a_missing_pinned_sdk_refuses_the_live_check() {
    crate::test_process::run_test(None, || {
        let scratch = test_process::fresh_dir("transport-oracle-missing-sdk");
        let home = scratch.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let output = test_process::clean_command(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "transport_usings_ac_6_live_pinned_oracle",
            ])
            .env(
                "TRANSPORT_ORACLE_DOTNET",
                scratch.join("unavailable/dotnet"),
            )
            .env("HOME", &home)
            .env("SCOUT_REGISTRY", home.join("registry.json"))
            .env("SCOUT_CONTENT_DB", home.join("content.db"))
            .env("DEVSCOUT_TEST_TMP_ROOT", &scratch)
            .output()
            .unwrap();
        assert!(!output.status.success());
        let text = String::from_utf8_lossy(&output.stdout).to_string()
            + &String::from_utf8_lossy(&output.stderr);
        assert!(text.contains("pinned SDK is required"), "{text}");
    })
}

#[test]
fn test_temp_cleanup_ac_4_expected_oracle_failure_uses_the_parent_outcome() {
    crate::test_process::run_test(None, || {
        let root = test_process::fresh_dir("oracle-parent-outcome");
        let output = test_process::clean_command(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "transport_usings_ac_6_a_missing_pinned_sdk_refuses_the_live_check",
            ])
            .env("DEVSCOUT_TEST_TMP_ROOT", &root)
            .env("DEVSCOUT_TEST_KEEP_FAILED", "1")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(std::fs::read_dir(&root).unwrap().next().is_none());
    })
}
