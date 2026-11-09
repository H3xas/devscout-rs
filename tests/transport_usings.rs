//! Static project namespace evidence has the same boundary for every unit.

#[path = "transport_usings_map/mod.rs"]
mod map;
mod test_process;
mod transport_usings_support;
use transport_usings_support::{
    usings::{Read, UsingsEvidence},
    Fixture,
};

const PROJECT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">{}</Project>";

fn project(body: &str) -> String {
    PROJECT.replace("{}", body)
}
fn known(files: &[(&str, &str)]) -> (Option<String>, Vec<String>) {
    let UsingsEvidence::Known {
        implicit_usings,
        namespaces,
    } = Fixture::memory(files).evaluate("App.csproj")
    else {
        panic!("refused");
    };
    (implicit_usings, namespaces)
}

#[test]
fn transport_usings_ac_1_imports_match_recorded_evaluation() {
    for case in transport_usings_support::oracle()["cases"]
        .as_array()
        .unwrap()
    {
        transport_usings_support::assert_case(case);
    }
}

#[test]
fn transport_usings_ac_2_property_group_guard_uses_entry_state() {
    let text = project("<PropertyGroup><TargetFramework>net8.0</TargetFramework><Flag>true</Flag></PropertyGroup><PropertyGroup Condition=\"'$(Flag)' == 'true'\"><Flag>false</Flag><ImplicitUsings>enable</ImplicitUsings></PropertyGroup>");
    assert_eq!(known(&[("App.csproj", &text)]).0, Some("enable".into()));
}

#[test]
fn transport_usings_ac_2_absent_empty_and_unknown_are_distinct() {
    assert_eq!(known(&[("App.csproj", &project(""))]).0, None);
    assert_eq!(
        known(&[(
            "App.csproj",
            &project("<PropertyGroup><ImplicitUsings/></PropertyGroup>")
        )])
        .0,
        Some("".into())
    );
    let text = project("<PropertyGroup><ImplicitUsings>enable</ImplicitUsings><ImplicitUsings Condition=\"'$(Unknown)' == 'yes'\">disable</ImplicitUsings></PropertyGroup>");
    assert_eq!(
        Fixture::memory(&[("App.csproj", &text)]).evaluate("App.csproj"),
        UsingsEvidence::NoEvidence
    );
}

#[test]
fn transport_usings_ac_3_units_do_not_share_properties_or_items() {
    let shared = "<Project><ItemGroup><Using Include=\"$(UnitNamespace)\"/></ItemGroup></Project>";
    let a = project("<PropertyGroup><UnitNamespace>Fixture.First</UnitNamespace></PropertyGroup>");
    let b = project("<PropertyGroup><UnitNamespace>Fixture.Second</UnitNamespace></PropertyGroup>");
    let mut fixture = Fixture::memory(&[
        ("a/App.csproj", &a),
        ("b/App.csproj", &b),
        ("Directory.Build.props", shared),
    ]);
    for (path, expected) in [
        ("a/App.csproj", "Fixture.First"),
        ("b/App.csproj", "Fixture.Second"),
    ] {
        assert_eq!(
            fixture.evaluate(path).namespaces(),
            vec![expected.to_string()]
        );
    }
}

#[test]
fn transport_usings_ac_4_relevant_unknowns_refuse_and_unrelated_ones_do_not() {
    for body in [
        "<PropertyGroup><TargetFramework>net8.0</TargetFramework><PropertyGroup><ImplicitUsings>enable</ImplicitUsings></PropertyGroup></PropertyGroup>",
        "<ItemGroup><Using Include=\"Fixture.Known\"/><Using Remove=\"Fixture.Known\" Condition=\"'$(Unknown)' == 'true'\"/></ItemGroup>",
        "<ItemGroup><Using Include=\"Fixture.Known\" Condition=\"'$(Unknown)' == 'true'\"/></ItemGroup>",
        "<Import Project=\"Absent.props\"/>",
        "<Import Project=\"../Outside.props\"/>",
        "<Import Project=\"*.props\"/>",
        "<ItemGroup><Using Include=\"Fixture.*\"/></ItemGroup>",
        "<ItemGroup><Using Update=\"Fixture.Known\"/></ItemGroup>",
        "<Import Project=\"Extra.props\" Condition=\"'$(Unknown)' == 'yes'\"/>",
    ] {
        assert_eq!(Fixture::memory(&[("App.csproj", &project(body))]).evaluate("App.csproj"), UsingsEvidence::NoEvidence, "{body}");
    }
    let text = project("<PropertyGroup Condition=\"'$(Unknown)' == 'true'\"><Unrelated>$(Unsupported.Function())</Unrelated></PropertyGroup><ItemGroup><Using Include=\"Fixture.Known\"/></ItemGroup>");
    assert_eq!(known(&[("App.csproj", &text)]).1, vec!["Fixture.Known"]);
    let text = text.replace("Fixture.Known", "$(Unrelated)");
    assert_eq!(
        Fixture::memory(&[("App.csproj", &text)]).evaluate("App.csproj"),
        UsingsEvidence::NoEvidence
    );
}

#[test]
fn transport_usings_ac_4_cycle_unreadable_and_xml_refusal() {
    let app = project("<Import Project=\"A.props\"/>");
    let mut fixture = Fixture::memory(&[
        ("App.csproj", &app),
        (
            "A.props",
            "<Project><Import Project=\"A.props\"/></Project>",
        ),
    ]);
    assert_eq!(fixture.evaluate("App.csproj"), UsingsEvidence::NoEvidence);
    fixture.files.insert("A.props".into(), Read::Unreadable);
    assert_eq!(fixture.evaluate("App.csproj"), UsingsEvidence::NoEvidence);
    for xml in [
        "<Project>",
        "<!DOCTYPE Project><Project/>",
        "<Project>&external;</Project>",
    ] {
        fixture
            .files
            .insert("A.props".into(), Read::Bytes(xml.as_bytes().into()));
        assert_eq!(fixture.evaluate("App.csproj"), UsingsEvidence::NoEvidence);
    }
}

#[test]
fn transport_usings_ac_4_false_import_never_follows_unsafe_path() {
    let app = project("<Import Project=\"../outside\" Condition=\"false\"/><ItemGroup Condition=\"true And !(false Or false)\"><Using Include=\"Fixture.Known\"/></ItemGroup>");
    assert_eq!(known(&[("App.csproj", &app)]).1, vec!["Fixture.Known"]);
}

#[test]
fn transport_usings_ac_4_imported_sdk_and_malformed_conditions_refuse() {
    let app = project("<Import Project=\"Extra.props\"/>");
    let imported = "<Project Sdk=\"Microsoft.NET.Sdk.Web\"><PropertyGroup><ImplicitUsings>enable</ImplicitUsings></PropertyGroup></Project>";
    assert_eq!(
        Fixture::memory(&[("App.csproj", &app), ("Extra.props", imported)]).evaluate("App.csproj"),
        UsingsEvidence::NoEvidence
    );
    let malformed = project("<ItemGroup Condition=\"&quot;a&quot; == &quot;a&quot;\"><Using Include=\"Fixture.Wrong\"/></ItemGroup>");
    assert_eq!(
        Fixture::memory(&[("App.csproj", &malformed)]).evaluate("App.csproj"),
        UsingsEvidence::NoEvidence
    );
    let app = project("<ItemGroup Condition=\"false And unsupported(1)\"><Using Include=\"Fixture.False\"/></ItemGroup>");
    assert_eq!(
        Fixture::memory(&[("App.csproj", &app)]).evaluate("App.csproj"),
        UsingsEvidence::NoEvidence
    );
}

#[test]
fn transport_usings_ac_4_document_and_expansion_limits_are_inclusive() {
    let prefix = "<Project Sdk=\"Microsoft.NET.Sdk\"><!--";
    let suffix = "--></Project>";
    let exact = format!(
        "{prefix}{}{suffix}",
        "x".repeat(1024 * 1024 - prefix.len() - suffix.len())
    );
    assert!(matches!(
        Fixture::memory(&[("App.csproj", &exact)]).evaluate("App.csproj"),
        UsingsEvidence::Known { .. }
    ));
    let over = exact.replace("<!--", "<!--x");
    assert_eq!(
        Fixture::memory(&[("App.csproj", &over)]).evaluate("App.csproj"),
        UsingsEvidence::NoEvidence
    );
    for (length, refuses) in [(65536, false), (65537, true)] {
        let text = project(&format!("<PropertyGroup><N>{}</N></PropertyGroup><ItemGroup><Using Include=\"$(N)\"/></ItemGroup>", "N".repeat(length)));
        assert_eq!(
            matches!(
                Fixture::memory(&[("App.csproj", &text)]).evaluate("App.csproj"),
                UsingsEvidence::NoEvidence
            ),
            refuses
        );
    }
}

#[test]
fn transport_usings_ac_4_import_and_probe_limits_terminate() {
    for count in [256, 257] {
        let app = project(&"<Import Project=\"Extra.props\"/>".repeat(count));
        let value = Fixture::memory(&[("App.csproj", &app), ("Extra.props", "<Project/>")])
            .evaluate("App.csproj");
        assert_eq!(matches!(value, UsingsEvidence::NoEvidence), count > 256);
    }
    let mut fixture =
        Fixture::memory(&[("App.csproj", &project("<Import Project=\"p0.props\"/>"))]);
    for at in 0..65 {
        let text = format!("<Project><Import Project=\"p{}.props\"/></Project>", at + 1);
        fixture
            .files
            .insert(format!("p{at}.props"), Read::Bytes(text.as_bytes().into()));
    }
    assert_eq!(fixture.evaluate("App.csproj"), UsingsEvidence::NoEvidence);
    let body: String = (0..2049)
        .map(|n| format!("<Import Project=\"p{n}.props\" Condition=\"Exists('flag{n}')\"/>"))
        .collect();
    let text = project(&body);
    assert_eq!(
        Fixture::memory(&[("App.csproj", &text)]).evaluate("App.csproj"),
        UsingsEvidence::NoEvidence
    );
}

#[test]
fn transport_usings_ac_4_node_active_depth_and_byte_budgets_are_bounded() {
    for count in [65534, 65535] {
        let text = project(&"<!--x-->".repeat(count));
        assert_eq!(
            matches!(
                Fixture::memory(&[("App.csproj", &text)]).evaluate("App.csproj"),
                UsingsEvidence::NoEvidence
            ),
            count > 65534
        );
    }
    for count in [63, 64] {
        let mut fixture =
            Fixture::memory(&[("App.csproj", &project("<Import Project=\"p0.props\"/>"))]);
        for at in 0..count {
            let text = if at + 1 == count {
                "<Project/>".into()
            } else {
                format!("<Project><Import Project=\"p{}.props\"/></Project>", at + 1)
            };
            fixture
                .files
                .insert(format!("p{at}.props"), Read::Bytes(text.as_bytes().into()));
        }
        assert_eq!(
            matches!(fixture.evaluate("App.csproj"), UsingsEvidence::NoEvidence),
            count > 63
        );
    }
    let payload = format!(
        "<Project><!--{}--></Project>",
        "x".repeat(1024 * 1024 - "<Project><!----></Project>".len())
    );
    let imports: String = (0..17)
        .map(|n| format!("<Import Project=\"p{n}.props\"/>"))
        .collect();
    let mut fixture = Fixture::memory(&[("App.csproj", &project(&imports))]);
    for at in 0..17 {
        fixture.files.insert(
            format!("p{at}.props"),
            Read::Bytes(payload.as_bytes().into()),
        );
    }
    assert_eq!(fixture.evaluate("App.csproj"), UsingsEvidence::NoEvidence);
}

#[test]
fn transport_usings_ac_3_parse_cache_never_transfers_project_sdk_admission() {
    let first = project("<PropertyGroup><TargetFramework>net8.0</TargetFramework><ImplicitUsings>enable</ImplicitUsings></PropertyGroup>");
    let second = project("<Import Project=\"First.csproj\"/>");
    let mut fixture = Fixture::memory(&[("First.csproj", &first), ("Second.csproj", &second)]);
    let mut cache = transport_usings_support::usings::Cache::default();
    assert!(matches!(
        cache.evaluate("First.csproj", &mut fixture),
        UsingsEvidence::Known { .. }
    ));
    assert_eq!(
        cache.evaluate("Second.csproj", &mut fixture),
        UsingsEvidence::NoEvidence
    );
}

#[test]
fn transport_usings_ac_4_malformed_relevant_xml_attributes_supply_no_evidence() {
    for body in [
        "<PropertyGroup><TargetFramework>net8.0</TargetFramework><PropertyGroup><ImplicitUsings>enable</ImplicitUsings></PropertyGroup></PropertyGroup>",
        "<ItemGroup><Using Include=\"Fixture.Known\"/><Using Remove=\"\"/></ItemGroup>",
        "<ItemGroup Unsupported=\"value\"><Using Include=\"Fixture.Known\"/></ItemGroup>",
        "<PropertyGroup Unsupported=\"value\"><ImplicitUsings>enable</ImplicitUsings></PropertyGroup>",
        "<ItemGroup xmlns:x=\"urn:other\"><Using x:Include=\"Fixture.Known\"/></ItemGroup>",
    ] {
        assert_eq!(Fixture::memory(&[("App.csproj", &project(body))]).evaluate("App.csproj"), UsingsEvidence::NoEvidence, "{body}");
    }
}

#[test]
fn transport_usings_ac_2_comment_contents_are_not_xml_declarations() {
    let app = project("<!-- <!DOCTYPE Project> <ImplicitUsings>enable</ImplicitUsings> --><ItemGroup><Using Include=\"Fixture.Plain\"/></ItemGroup>");
    assert_eq!(known(&[("App.csproj", &app)]).1, vec!["Fixture.Plain"]);
}

#[test]
fn transport_usings_ac_4_unrelated_item_metadata_is_not_a_using_declaration() {
    let app = project("<ItemGroup><PackageReference Include=\"Fixture.Package\"><Using Condition=\"'$(Ambient)' == 'yes'\">unsupported</Using></PackageReference><Using Include=\"Fixture.Plain\"/></ItemGroup>");
    assert_eq!(known(&[("App.csproj", &app)]).1, vec!["Fixture.Plain"]);
}

#[test]
fn transport_usings_ac_2_ordinal_comparison_does_not_fold_across_ascii_boundary() {
    let app = project("<ItemGroup><Using Include=\"Fixture.Wrong\" Condition=\"'I' == 'ı' Or 'S' == 'ſ'\"/></ItemGroup>");
    assert!(known(&[("App.csproj", &app)]).1.is_empty());
}

#[test]
fn transport_usings_ac_1_literal_path_sigils_are_not_item_or_property_expressions() {
    let app = project("<Import Project=\"shared@inputs/Extra$.props\"/>");
    let imported = "<Project><ItemGroup><Using Include=\"Fixture.Literal\"/></ItemGroup></Project>";
    assert_eq!(
        known(&[
            ("App.csproj", &app),
            ("shared@inputs/Extra$.props", imported)
        ])
        .1,
        vec!["Fixture.Literal"]
    );
}
