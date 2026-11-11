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
