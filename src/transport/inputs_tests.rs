use super::*;

fn project_namespaces(text: &str) -> Vec<String> {
    struct Fixture(String);
    impl Inputs for Fixture {
        fn root(&self) -> &Path {
            Path::new("/fixture")
        }
        fn read(&mut self, rel: &str) -> Read {
            if rel == "App.csproj" {
                Read::Bytes(self.0.as_bytes().into())
            } else {
                Read::Missing
            }
        }
    }
    usings::evaluate("App.csproj", &mut Fixture(text.into())).namespaces()
}

#[test]
fn transport_facts_ac_2_project_usings_follow_the_sdk_and_the_using_items() {
    let web = r#"<Project Sdk="Microsoft.NET.Sdk.Web">
  <PropertyGroup><TargetFramework>net8.0</TargetFramework><ImplicitUsings>enable</ImplicitUsings></PropertyGroup>
  <ItemGroup>
    <Using Include="Fixture.Shared" />
    <Using Remove="System.Linq" />
    <Using Include="Fixture.Aliased" Alias="Aliased" />
    <Using Include="Fixture.Statics" Static="true" />
  </ItemGroup>
</Project>"#;
    let namespaces = project_namespaces(web);
    assert!(namespaces.contains(&"Microsoft.Extensions.DependencyInjection".to_string()));
    assert!(namespaces.contains(&"Fixture.Shared".to_string()));
    assert!(!namespaces.contains(&"System.Linq".to_string()));
    assert!(!namespaces
        .iter()
        .any(|n| n == "Fixture.Aliased" || n == "Fixture.Statics"));

    let disabled = web.replace("enable", "disable");
    assert_eq!(
        project_namespaces(&disabled),
        vec!["Fixture.Shared".to_string()]
    );
    let other_sdk = web.replace("Microsoft.NET.Sdk.Web", "Vendor.Sdk");
    assert_eq!(project_namespaces(&other_sdk), Vec::<String>::new());
}

#[test]
fn transport_facts_ac_4_only_appsettings_files_are_settings_files() {
    assert!(is_settings_file("src/App/appsettings.json"));
    assert!(is_settings_file("src/App/appsettings.Development.json"));
    assert!(!is_settings_file("src/App/appsettings..json"));
    assert!(!is_settings_file("src/App/launchSettings.json"));
    assert!(!is_settings_file("src/App/appsettings.json.bak"));
}

#[test]
fn settings_manifest_ac_8_transport_inventory() {
    crate::test_process::run_test(None, || {
        let root = crate::test_process::fresh_dir("transport-settings");
        fs::create_dir_all(root.join("src/nested")).unwrap();
        fs::write(
            root.join("src/App.csproj"),
            r#"<Project Sdk="Microsoft.NET.Sdk"/>"#,
        )
        .unwrap();
        let inputs = [
            (
                "src/appsettings.json",
                br#"{"marker":"fictional-base"}"#.as_slice(),
            ),
            (
                "src/appsettings.Local.json",
                br#"{"marker":"fictional-local"}"#.as_slice(),
            ),
            ("src/AppSettings.Mixed.json", b"mixed basename"),
            ("src/appsettings.Production.JSON", b"upper extension"),
            ("src/nested/appsettings.json", b"outside project directory"),
        ];
        for (path, contents) in inputs {
            fs::write(root.join(path), contents).unwrap();
        }
        let model = crate::project::discover(&root, &[".".into()])
            .unwrap()
            .unwrap();
        let files = inputs.map(|(path, _)| path.to_string());
        let mut snapshot = ProjectInputSnapshot::new(&root).unwrap();
        let inventory = discover(&root, Some(&model), &files, &mut snapshot);
        let rows: Vec<_> = inventory
            .units
            .iter()
            .flat_map(|unit| {
                unit.settings.iter().map(|settings| {
                    (
                        unit.unit.as_str(),
                        settings.file.as_str(),
                        settings.digest.as_str(),
                    )
                })
            })
            .collect();

        assert_eq!(
            rows,
            vec![
                (
                    "src/App.csproj",
                    "src/appsettings.Local.json",
                    "67e167f6a7a3532498ea0aecb39b8514be87b5b7d8882e3f7481a3b4b81f1fc0"
                ),
                (
                    "src/App.csproj",
                    "src/appsettings.json",
                    "352ddce9da98007b91ec06f650997198a70f901ca130bdcb868da8d6fa3c0a59"
                ),
            ]
        );
    })
}
