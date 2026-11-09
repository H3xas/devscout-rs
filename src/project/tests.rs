use super::*;

fn scratch_dir(label: &str) -> crate::test_process::TestPath {
    crate::test_process::fresh_dir(&format!("scout-project-rs-{label}"))
}

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, contents).expect("write file");
}

// -- scan_csproj: ProjectReference / PackageReference -------------------

#[test]
fn scan_csproj_reads_include_from_a_self_closing_project_reference() {
    crate::test_process::run_test(None, || {
        let facts = scan_csproj(
            r#"<Project><ItemGroup><ProjectReference Include="../B/B.csproj" /></ItemGroup></Project>"#,
        );
        assert_eq!(facts.project_refs, vec!["../B/B.csproj".to_string()]);
    })
}

#[test]
fn scan_csproj_reads_include_from_an_open_close_project_reference() {
    crate::test_process::run_test(None, || {
        let facts = scan_csproj(
            r#"<ItemGroup><ProjectReference Include="../B/B.csproj"><Private>false</Private></ProjectReference></ItemGroup>"#,
        );
        assert_eq!(facts.project_refs, vec!["../B/B.csproj".to_string()]);
    })
}

#[test]
fn scan_csproj_reads_a_multi_line_attribute() {
    crate::test_process::run_test(None, || {
        let xml =
            "<ItemGroup>\n  <ProjectReference\n    Include=\"../B/B.csproj\"\n  />\n</ItemGroup>";
        let facts = scan_csproj(xml);
        assert_eq!(facts.project_refs, vec!["../B/B.csproj".to_string()]);
    })
}

#[test]
fn scan_csproj_reads_single_quoted_attributes() {
    crate::test_process::run_test(None, || {
        let facts = scan_csproj(
            r#"<ItemGroup><PackageReference Include='Microsoft.NET.Test.Sdk' Version='17.0.0' /></ItemGroup>"#,
        );
        assert!(facts.has_test_sdk);
    })
}

#[test]
fn scan_csproj_skips_a_project_reference_inside_a_comment() {
    crate::test_process::run_test(None, || {
        let xml = r#"
        <ItemGroup>
          <!-- <ProjectReference Include="../Fake/Fake.csproj" /> -->
          <ProjectReference Include="../Real/Real.csproj" />
        </ItemGroup>
    "#;
        let facts = scan_csproj(xml);
        assert_eq!(facts.project_refs, vec!["../Real/Real.csproj".to_string()]);
    })
}

#[test]
fn scan_csproj_detects_the_test_sdk_package_reference() {
    crate::test_process::run_test(None, || {
        let facts = scan_csproj(
            r#"<ItemGroup><PackageReference Include="Microsoft.NET.Test.Sdk" Version="17.8.0" /></ItemGroup>"#,
        );
        assert!(facts.has_test_sdk);
    })
}

#[test]
fn scan_csproj_reads_explicit_is_test_project_true() {
    crate::test_process::run_test(None, || {
        let facts =
            scan_csproj("<PropertyGroup><IsTestProject>true</IsTestProject></PropertyGroup>");
        assert_eq!(facts.is_test_project, Some(true));
    })
}

#[test]
fn scan_csproj_reads_explicit_is_test_project_false() {
    crate::test_process::run_test(None, || {
        let facts =
            scan_csproj("<PropertyGroup><IsTestProject>False</IsTestProject></PropertyGroup>");
        assert_eq!(facts.is_test_project, Some(false));
    })
}

#[test]
fn scan_props_reads_is_test_project() {
    crate::test_process::run_test(None, || {
        assert_eq!(
        scan_props("<Project><PropertyGroup><IsTestProject>true</IsTestProject></PropertyGroup></Project>"),
        Some(true)
    );
        assert_eq!(scan_props("<Project><PropertyGroup /></Project>"), None);
    })
}

// -- resolve_ref ----------------------------------------------------------

#[test]
fn resolve_ref_resolves_dotdot_and_backslashes_against_the_csproj_directory() {
    crate::test_process::run_test(None, || {
        let facts = scan_csproj(r#"<ProjectReference Include="..\..\Shared\Shared.csproj" />"#);
        assert_eq!(
            facts.project_refs,
            vec!["../../Shared/Shared.csproj".to_string()]
        );
        assert_eq!(
            resolve_ref("tests/T", "../../Shared/Shared.csproj"),
            "Shared/Shared.csproj"
        );
    })
}

#[test]
fn resolve_ref_keeps_an_out_of_root_target_as_a_normalised_string_that_matches_nothing() {
    crate::test_process::run_test(None, || {
        let resolved = resolve_ref("src/A", "../../../Outside/Outside.csproj");
        assert_eq!(resolved, "../Outside/Outside.csproj");
        assert!(resolved.starts_with(".."));
    })
}

// -- from_units: sorting, closure, reachability --------------------------

fn unit(id: &str, dir: &str, refs: &[&str], test: bool) -> Unit {
    Unit {
        id: id.to_string(),
        name: id.trim_end_matches(".csproj").to_string(),
        dir: dir.to_string(),
        refs: refs.iter().map(|r| r.to_string()).collect(),
        test,
    }
}

#[test]
fn from_units_sorts_by_id_and_reachable_is_reflexive_and_directional() {
    crate::test_process::run_test(None, || {
        let model = ProjectModel::from_units(vec![
            unit("src/C/C.csproj", "src/C", &[], false),
            unit("src/A/A.csproj", "src/A", &["src/B/B.csproj"], false),
            unit("src/B/B.csproj", "src/B", &["src/C/C.csproj"], false),
        ]);

        let ids: Vec<&str> = model.units.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["src/A/A.csproj", "src/B/B.csproj", "src/C/C.csproj"]
        );

        let a = model
            .units
            .iter()
            .position(|u| u.id == "src/A/A.csproj")
            .unwrap();
        let b = model
            .units
            .iter()
            .position(|u| u.id == "src/B/B.csproj")
            .unwrap();
        let c = model
            .units
            .iter()
            .position(|u| u.id == "src/C/C.csproj")
            .unwrap();

        assert!(model.reachable(a, a), "a unit reaches itself");
        assert!(model.reachable(a, c), "A -> B -> C is transitive");
        assert!(!model.reachable(b, a), "B does not reference A");
        assert!(!model.reachable(c, b), "C references nothing");
        assert!(!model.reachable(c, a), "C cannot reach A");
    })
}

#[test]
fn from_units_ignores_an_unresolved_reference_in_the_closure() {
    crate::test_process::run_test(None, || {
        let model = ProjectModel::from_units(vec![unit(
            "src/A/A.csproj",
            "src/A",
            &["src/Missing/Missing.csproj"],
            false,
        )]);
        let a = 0;
        assert!(model.closure[a].is_empty());
        assert!(!model.reachable(a, 99));
    })
}

#[test]
fn from_units_closes_a_reference_cycle_without_revisiting_a_unit() {
    crate::test_process::run_test(None, || {
        // A -> B -> C -> A: the walk must terminate, every unit must reach the
        // other two, and a unit's own index is never listed in its closure.
        let model = ProjectModel::from_units(vec![
            unit("src/A/A.csproj", "src/A", &["src/B/B.csproj"], false),
            unit("src/B/B.csproj", "src/B", &["src/C/C.csproj"], false),
            unit("src/C/C.csproj", "src/C", &["src/A/A.csproj"], false),
        ]);
        for from in 0..3 {
            assert_eq!(
                model.closure[from].len(),
                2,
                "unit {from} reaches the other two"
            );
            assert!(!model.closure[from].contains(&from));
            for to in 0..3 {
                assert!(model.reachable(from, to), "{from} -> {to} inside the cycle");
            }
        }
    })
}

#[test]
fn unit_of_file_climbs_to_a_root_level_unit_from_any_nested_file() {
    crate::test_process::run_test(None, || {
        let model = ProjectModel::from_units(vec![unit("A.csproj", "", &[], false)]);
        assert_eq!(model.unit_of_file("Elsewhere/Deep/x.cs"), Some(0));
    })
}

#[test]
fn unit_of_file_returns_none_when_no_ancestor_directory_has_exactly_one_unit() {
    crate::test_process::run_test(None, || {
        // The only unit owns "src/A"; a file outside that whole directory
        // chain (root itself owns no unit here) never resolves.
        let model = ProjectModel::from_units(vec![unit("src/A/A.csproj", "src/A", &[], false)]);
        assert_eq!(model.unit_of_file("other/y.cs"), None);
    })
}

// -- discover: end to end over real temp directories ---------------------

#[test]
fn discover_returns_none_when_no_csproj_is_under_scope_or_above_it() {
    crate::test_process::run_test(None, || {
        let root = scratch_dir("no-csproj");
        write_file(&root.join("src/a.cs"), "class A {}\n");

        let result = discover(&root, &["src".to_string()]).unwrap();
        assert!(result.is_none());
    })
}

#[test]
fn discover_builds_units_closure_and_test_flags_for_a_referenced_project_chain() {
    crate::test_process::run_test(None, || {
        let root = scratch_dir("chain");
        write_file(
            &root.join("src/A/A.csproj"),
            r#"<Project><ItemGroup><ProjectReference Include="../B/B.csproj" /></ItemGroup></Project>"#,
        );
        write_file(
            &root.join("src/B/B.csproj"),
            r#"<Project><ItemGroup><ProjectReference Include="../C/C.csproj" /></ItemGroup></Project>"#,
        );
        write_file(&root.join("src/C/C.csproj"), "<Project></Project>");
        write_file(
            &root.join("tests/T/T.csproj"),
            r#"<Project>
            <ItemGroup>
              <PackageReference Include="Microsoft.NET.Test.Sdk" Version="17.8.0" />
              <ProjectReference Include="../../src/A/A.csproj" />
            </ItemGroup>
           </Project>"#,
        );
        write_file(&root.join("src/A/Sub/x.cs"), "class X {}\n");

        let model = discover(&root, &["src".to_string(), "tests".to_string()])
            .unwrap()
            .expect("csproj files were written under scope");

        let idx = |id: &str| model.units.iter().position(|u| u.id == id).unwrap();
        let a = idx("src/A/A.csproj");
        let b = idx("src/B/B.csproj");
        let c = idx("src/C/C.csproj");
        let t = idx("tests/T/T.csproj");

        assert!(model.reachable(a, c), "A -> B -> C must be transitive");
        assert!(!model.reachable(b, a), "B does not reference A");
        assert_eq!(model.unit_of_file("src/A/Sub/x.cs"), Some(a));
        assert!(model.units[t].test, "T carries the test SDK package");
        assert!(model.reachable(t, a), "T directly references A");
    })
}

#[test]
fn discover_directory_with_two_csproj_files_is_skipped_when_resolving_a_file_beneath_it() {
    crate::test_process::run_test(None, || {
        let root = scratch_dir("two-csproj-dir");
        write_file(&root.join("src/Root.csproj"), "<Project></Project>");
        write_file(&root.join("src/shared/X.csproj"), "<Project></Project>");
        write_file(&root.join("src/shared/Y.csproj"), "<Project></Project>");
        write_file(&root.join("src/shared/deep/z.cs"), "class Z {}\n");

        let model = discover(&root, &["src".to_string()]).unwrap().unwrap();

        let root_unit = model
            .units
            .iter()
            .position(|u| u.id == "src/Root.csproj")
            .unwrap();
        // "src/shared" owns two csproj files, so it is never mapped; a file
        // under it (directly or nested) resolves to the nearest single-csproj
        // ancestor, "src" (owning Root.csproj).
        assert_eq!(model.unit_of_file("src/shared/deep/z.cs"), Some(root_unit));
        assert_eq!(model.unit_of_file("src/shared/w.cs"), Some(root_unit));
    })
}

#[test]
fn discover_props_precedence_beats_the_test_sdk_package() {
    crate::test_process::run_test(None, || {
        let root = scratch_dir("props-precedence");
        write_file(
            &root.join("src/App/App.csproj"),
            r#"<Project><ItemGroup><PackageReference Include="Microsoft.NET.Test.Sdk" Version="17.8.0" /></ItemGroup></Project>"#,
        );
        write_file(
        &root.join("src/App/Directory.Build.props"),
        "<Project><PropertyGroup><IsTestProject>false</IsTestProject></PropertyGroup></Project>",
    );

        let model = discover(&root, &["src".to_string()]).unwrap().unwrap();
        let app = model
            .units
            .iter()
            .position(|u| u.id == "src/App/App.csproj")
            .unwrap();
        assert!(
            !model.units[app].test,
            "an explicit Directory.Build.props IsTestProject must beat the test-SDK package"
        );
    })
}

#[test]
fn discover_name_suffix_fallback_when_nothing_else_says_test() {
    crate::test_process::run_test(None, || {
        let root = scratch_dir("name-suffix");
        write_file(
            &root.join("src/App.Tests/App.Tests.csproj"),
            "<Project></Project>",
        );
        write_file(&root.join("src/App/App.csproj"), "<Project></Project>");

        let model = discover(&root, &["src".to_string()]).unwrap().unwrap();
        let tests_unit = model
            .units
            .iter()
            .position(|u| u.id == "src/App.Tests/App.Tests.csproj")
            .unwrap();
        let app_unit = model
            .units
            .iter()
            .position(|u| u.id == "src/App/App.csproj")
            .unwrap();

        assert!(model.units[tests_unit].test, "name ends with .Tests");
        assert!(!model.units[app_unit].test);
    })
}

#[test]
fn discover_finds_a_directory_build_props_above_the_scope_root_via_ancestor_scan() {
    crate::test_process::run_test(None, || {
        let root = scratch_dir("ancestor-props");
        write_file(
            &root.join("Directory.Build.props"),
            "<Project><PropertyGroup><IsTestProject>true</IsTestProject></PropertyGroup></Project>",
        );
        write_file(&root.join("src/A/A.csproj"), "<Project></Project>");

        let model = discover(&root, &["src".to_string()]).unwrap().unwrap();
        let a = model
            .units
            .iter()
            .position(|u| u.id == "src/A/A.csproj")
            .unwrap();
        assert!(
            model.units[a].test,
            "the root Directory.Build.props sits above the scope dir and must still be found"
        );
    })
}

#[test]
fn discover_ancestor_scan_does_not_recurse_into_sibling_directories() {
    crate::test_process::run_test(None, || {
        let root = scratch_dir("ancestor-no-recurse");
        write_file(&root.join("src/A/A.csproj"), "<Project></Project>");
        // Sibling of "src", one level below the ancestor "root" -- must NOT
        // be found: the ancestor check on "root" is non-recursive.
        write_file(&root.join("other/Other.csproj"), "<Project></Project>");

        let model = discover(&root, &["src".to_string()]).unwrap().unwrap();
        assert_eq!(model.units.len(), 1);
        assert_eq!(model.units[0].id, "src/A/A.csproj");
    })
}

#[test]
fn discover_ignores_sln_files() {
    crate::test_process::run_test(None, || {
        let root = scratch_dir("sln-ignored");
        write_file(
            &root.join("Repo.sln"),
            "Microsoft Visual Studio Solution File",
        );
        write_file(&root.join("src/A/A.csproj"), "<Project></Project>");

        let model = discover(&root, &["src".to_string()]).unwrap().unwrap();
        assert_eq!(model.units.len(), 1);
        assert_eq!(model.units[0].id, "src/A/A.csproj");
    })
}
