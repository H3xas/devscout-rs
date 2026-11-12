use super::*;

const ESM_MODES: [&str; 2] = ["node16", "nodenext"];

// The two ESM usages of the ticket: a static import in an ESM-format file and
// a literal dynamic `import()` in a CommonJS-format file.
const ESM_USAGES: [(&str, Form); 2] =
    [("src/use.ts", Form::Static), ("src/use.cts", Form::Dynamic)];

fn tsconfig_for(mode: &str, options: &str) -> String {
    format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"{options}}}}}"#)
}

fn project(tsconfig: &str, files: &[&str], manifests: &[(&str, &str)]) -> Temp {
    let root = Temp::new();
    root.write("tsconfig.json", tsconfig);
    root.write("package.json", r#"{"type":"module"}"#);
    for (name, content) in manifests {
        root.write(name, content);
    }
    for file in files {
        if !manifests.iter().any(|(name, _)| name == file) {
            root.write(file, "");
        }
    }
    root
}

fn with_usages<'a>(files: &[&'a str]) -> Vec<&'a str> {
    let mut all = files.to_vec();
    for (from, _) in ESM_USAGES {
        if !all.contains(&from) {
            all.push(from);
        }
    }
    all
}

fn reason_of(answer: Resolution) -> Option<Reason> {
    match answer {
        Resolution::Unresolved(reason) => Some(reason),
        _ => None,
    }
}

fn assert_esm_reason(
    options: &str,
    files: &[&str],
    manifests: &[(&str, &str)],
    spec: &str,
    expected: Reason,
) {
    for mode in ESM_MODES {
        let tsconfig = tsconfig_for(mode, options);
        for (from, form) in ESM_USAGES {
            let all = with_usages(files);
            let root = project(&tsconfig, &all, manifests);
            assert_eq!(
                reason_of(resolve_as(&root, &all, from, spec, form)),
                Some(expected),
                "{mode} {from} {spec}"
            );
        }
    }
}

fn assert_esm_target(
    options: &str,
    files: &[&str],
    manifests: &[(&str, &str)],
    spec: &str,
    expected: Option<&str>,
) {
    for mode in ESM_MODES {
        let tsconfig = tsconfig_for(mode, options);
        for (from, form) in ESM_USAGES {
            let all = with_usages(files);
            let root = project(&tsconfig, &all, manifests);
            assert_eq!(
                target(resolve_as(&root, &all, from, spec, form)).as_deref(),
                expected,
                "{mode} {from} {spec}"
            );
        }
    }
}

#[test]
fn esm_refusal_reasons_ac_1_dotted_relative_names_report_the_refusal_rule() {
    crate::test_process::run_test(None, || {
        for files in [
            &["src/user.service.ts"][..],
            &["src/user.service.tsx"][..],
            &["src/user.service.js"][..],
            &["user.service.ts"][..],
            &["src/user.service.ts", "src/user.service/index.ts"][..],
        ] {
            let spec = if files[0].starts_with("user.") {
                "../user.service"
            } else {
                "./user.service"
            };
            assert_esm_reason("", files, &[], spec, Reason::EsmExtensionRequired);
        }
        assert_esm_reason(
            "",
            &["src/v1.2/index.ts"],
            &[],
            "./v1.2",
            Reason::DirectoryImportNotAllowed,
        );
        assert_esm_reason(
            "",
            &["src/feat.v2/entry.ts"],
            &[("src/feat.v2/package.json", r#"{"main":"./entry.ts"}"#)],
            "./feat.v2",
            Reason::DirectoryImportNotAllowed,
        );
        assert_esm_reason(
            "",
            &["src/lib.js/index.ts"],
            &[],
            "./lib.js",
            Reason::DirectoryImportNotAllowed,
        );
        assert_esm_reason(
            "",
            &["src/comp.ts/index.ts"],
            &[],
            "./comp.ts",
            Reason::DirectoryImportNotAllowed,
        );
        assert_esm_reason("", &[], &[], "./user.missing", Reason::TargetNotIndexed);
    })
}

#[test]
fn esm_refusal_reasons_ac_1_controls_keep_todays_result() {
    crate::test_process::run_test(None, || {
        assert_esm_target(
            "",
            &["src/user.service.ts"],
            &[],
            "./user.service.js",
            Some("src/user.service.ts"),
        );
        assert_esm_reason("", &["src/x.ts"], &[], "./x", Reason::EsmExtensionRequired);
        assert_esm_reason(
            "",
            &["src/dir/index.ts"],
            &[],
            "./dir",
            Reason::DirectoryImportNotAllowed,
        );
        assert_esm_reason("", &[], &[], "./missing.js", Reason::TargetNotIndexed);
    })
}

const LIB_PATHS: &str = r#","baseUrl":".","paths":{"@lib/*":["lib/*"]}"#;

#[test]
fn esm_refusal_reasons_ac_2_paths_targets_report_the_refusal_rule() {
    crate::test_process::run_test(None, || {
        for (files, spec) in [
            (&["lib/bar.ts"][..], "@lib/bar"),
            (&["lib/user.service.ts"][..], "@lib/user.service"),
        ] {
            assert_esm_reason(LIB_PATHS, files, &[], spec, Reason::EsmExtensionRequired);
        }
        assert_esm_reason(
            LIB_PATHS,
            &["lib/foo/index.ts"],
            &[],
            "@lib/foo",
            Reason::DirectoryImportNotAllowed,
        );
        assert_esm_reason(
            r#","baseUrl":".","paths":{"@bar":["lib/bar"]}"#,
            &["lib/bar.ts"],
            &[],
            "@bar",
            Reason::EsmExtensionRequired,
        );
        let multi = r#","baseUrl":".","paths":{"@m/*":["lib/*","other/*"]}"#;
        assert_esm_reason(
            multi,
            &["other/bar.ts"],
            &[],
            "@m/bar",
            Reason::EsmExtensionRequired,
        );
        assert_esm_reason(
            multi,
            &["lib/bar/index.ts", "other/bar.ts"],
            &[],
            "@m/bar",
            Reason::DirectoryImportNotAllowed,
        );
        let catch_all = r#","baseUrl":".","paths":{"*":["src/*"]}"#;
        assert_esm_reason(
            catch_all,
            &["src/util.ts"],
            &[],
            "util",
            Reason::EsmExtensionRequired,
        );
        assert_esm_reason(
            catch_all,
            &[],
            &[],
            "react",
            Reason::BarePackageOutsideWorkspace,
        );
    })
}

#[test]
fn esm_refusal_reasons_ac_2_controls_keep_todays_result() {
    crate::test_process::run_test(None, || {
        assert_esm_target(
            LIB_PATHS,
            &["lib/bar.ts"],
            &[],
            "@lib/bar.js",
            Some("lib/bar.ts"),
        );
        assert_esm_reason(
            LIB_PATHS,
            &[],
            &[],
            "@lib/missing",
            Reason::BarePackageOutsideWorkspace,
        );
    })
}

const BASE_URL: &str = r#","baseUrl":".""#;

#[test]
fn esm_refusal_reasons_ac_3_base_url_targets_report_the_refusal_rule() {
    crate::test_process::run_test(None, || {
        for (files, spec) in [
            (&["lib/bar.ts"][..], "lib/bar"),
            (&["lib/user.service.ts"][..], "lib/user.service"),
        ] {
            assert_esm_reason(BASE_URL, files, &[], spec, Reason::EsmExtensionRequired);
        }
        assert_esm_reason(
            BASE_URL,
            &["lib/foo/index.ts"],
            &[],
            "lib/foo",
            Reason::DirectoryImportNotAllowed,
        );
    })
}

#[test]
fn esm_refusal_reasons_ac_3_controls_keep_todays_result() {
    crate::test_process::run_test(None, || {
        assert_esm_reason(
            BASE_URL,
            &[],
            &[],
            "lib/missing",
            Reason::BarePackageOutsideWorkspace,
        );
        assert_esm_target(
            BASE_URL,
            &["lib/bar.ts"],
            &[],
            "lib/bar.js",
            Some("lib/bar.ts"),
        );
    })
}

fn workspace_manifests() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "package.json",
            r#"{"type":"module","workspaces":["packages/*"]}"#,
        ),
        (
            "packages/pkg/package.json",
            r#"{"name":"@lib/pkg","type":"module","exports":"./src/index.ts"}"#,
        ),
        (
            "packages/other/package.json",
            r#"{"name":"@lib/other","type":"module","exports":{"./x":"./src/index.ts"}}"#,
        ),
        ("packages/dup1/package.json", r#"{"name":"@lib/dup"}"#),
        ("packages/dup2/package.json", r#"{"name":"@lib/dup"}"#),
    ]
}

const WORKSPACE_FILES: [&str; 8] = [
    "lib/pkg.ts",
    "lib/other.ts",
    "lib/dup.ts",
    "lib/bar.ts",
    "packages/pkg/src/index.ts",
    "packages/other/src/index.ts",
    "src/use.ts",
    "src/use.cts",
];

#[test]
fn esm_refusal_reasons_ac_4_later_package_steps_keep_their_answers() {
    crate::test_process::run_test(None, || {
        let manifests = workspace_manifests();
        let files = WORKSPACE_FILES;
        assert_esm_target(
            r##","baseUrl":".","paths":{"@lib/*":["lib/*"],"#int/*":["lib/*"]}"##,
            &files,
            &manifests,
            "@lib/pkg",
            Some("packages/pkg/src/index.ts"),
        );
        assert_esm_reason(
            r##","baseUrl":".","paths":{"@lib/*":["lib/*"],"#int/*":["lib/*"]}"##,
            &files,
            &manifests,
            "@lib/other",
            Reason::ExportsSubpathNotMatched,
        );
        assert_esm_reason(
            r##","baseUrl":".","paths":{"@lib/*":["lib/*"],"#int/*":["lib/*"]}"##,
            &files,
            &manifests,
            "@lib/dup",
            Reason::AmbiguousWorkspaceName,
        );
        assert_esm_reason(
            r##","baseUrl":".","paths":{"@lib/*":["lib/*"],"#int/*":["lib/*"]}"##,
            &files,
            &manifests,
            "#int/bar",
            Reason::ImportsSpecifierNotMatched,
        );
        assert_esm_reason(
            r##","baseUrl":".","paths":{"@lib/*":["lib/*"],"#int/*":["lib/*"]}"##,
            &files,
            &manifests,
            "@lib/bar",
            Reason::EsmExtensionRequired,
        );
    })
}

#[test]
fn esm_refusal_reasons_ac_5_other_modes_and_usages_keep_their_edges() {
    crate::test_process::run_test(None, || {
        let files = [
            "src/user.service.ts",
            "src/v1.2/index.ts",
            "lib/bar.ts",
            "lib/foo/index.ts",
            "src/use.ts",
            "src/use.cts",
        ];
        let rows = [
            ("./user.service", "src/user.service.ts"),
            ("./v1.2", "src/v1.2/index.ts"),
            ("@lib/bar", "lib/bar.ts"),
            ("@lib/foo", "lib/foo/index.ts"),
            ("lib/bar", "lib/bar.ts"),
        ];
        for mode in ["bundler", "node10"] {
            let root = project(&tsconfig_for(mode, LIB_PATHS), &files, &[]);
            for (spec, expected) in rows {
                assert_eq!(
                    target(resolve_as(&root, &files, "src/use.ts", spec, Form::Static)).as_deref(),
                    Some(expected),
                    "{mode} {spec}"
                );
            }
        }
        for mode in ESM_MODES {
            let root = project(&tsconfig_for(mode, LIB_PATHS), &files, &[]);
            for (spec, expected) in rows {
                for form in [Form::Require, Form::Static] {
                    assert_eq!(
                        target(resolve_as(&root, &files, "src/use.cts", spec, form)).as_deref(),
                        Some(expected),
                        "{mode} {form:?} {spec}"
                    );
                }
            }
        }
    })
}
