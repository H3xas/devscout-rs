use super::*;

fn project(mode: &str, manifest: &str) -> Temp {
    let root = Temp::new();
    root.write(
        "tsconfig.json",
        &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
    );
    root.write("package.json", manifest);
    root
}

const DIRECTORY_SPECS: [(&str, &str); 7] = [
    ("src/utils/a.ts", "."),
    ("src/utils/a.ts", "./"),
    ("src/utils/inner/b.ts", ".."),
    ("src/utils/inner/b.ts", "../"),
    ("src/utils/inner/b.ts", "../."),
    ("src/utils/inner/b.ts", "./.."),
    ("src/utils/inner/b.ts", "../../utils/."),
];

const UTILS: [&str; 4] = [
    "src/utils/a.ts",
    "src/utils/inner/b.ts",
    "src/utils.ts",
    "src/utils/index.ts",
];

const FEAT: [&str; 4] = [
    "src/feat/x.ts",
    "src/feat.ts",
    "src/feat/entry.ts",
    "src/feat/index.ts",
];

const COMMONJS_SCOPES: [(&str, &str); 4] = [
    ("bundler", r#"{"type":"module"}"#),
    ("node10", r#"{"type":"module"}"#),
    ("node16", r#"{"type":"commonjs"}"#),
    ("nodenext", "{}"),
];

const ESM_USAGES: [(&str, Form); 2] = [("module", Form::Static), ("commonjs", Form::Dynamic)];

#[test]
fn dot_directories_ac_1_directory_specifiers_reach_the_index_beside_a_same_named_file() {
    crate::test_process::run_test(None, || {
        for (mode, manifest) in COMMONJS_SCOPES {
            let root = project(mode, manifest);
            for (from, spec) in DIRECTORY_SPECS {
                for form in [Form::Static, Form::Require] {
                    assert_eq!(
                        target(resolve_as(&root, &UTILS, from, spec, form)).as_deref(),
                        Some("src/utils/index.ts"),
                        "{mode} {form:?} {from} {spec}"
                    );
                }
            }
        }
    })
}

#[test]
fn dot_directories_ac_1_directory_main_wins_beside_a_same_named_file() {
    crate::test_process::run_test(None, || {
        for (mode, manifest) in COMMONJS_SCOPES {
            let root = project(mode, manifest);
            root.write("src/feat/package.json", r#"{"main":"./entry.ts"}"#);
            for form in [Form::Static, Form::Require] {
                assert_eq!(
                    target(resolve_as(&root, &FEAT, "src/feat/x.ts", ".", form)).as_deref(),
                    Some("src/feat/entry.ts"),
                    "{mode} {form:?}"
                );
            }
        }
    })
}

#[test]
fn dot_directories_ac_1_empty_directory_main_is_absent() {
    crate::test_process::run_test(None, || {
        let bare = ["src/feat/x.ts", "src/feat.ts"];
        for (mode, manifest) in COMMONJS_SCOPES {
            let root = project(mode, manifest);
            root.write("src/feat/package.json", r#"{"main":""}"#);
            for spec in [".", "./"] {
                for form in [Form::Static, Form::Require] {
                    assert_eq!(
                        target(resolve_as(&root, &FEAT, "src/feat/x.ts", spec, form)).as_deref(),
                        Some("src/feat/index.ts"),
                        "{mode} {form:?} {spec}"
                    );
                    assert!(
                        matches!(
                            resolve_as(&root, &bare, "src/feat/x.ts", spec, form),
                            Resolution::Unresolved(Reason::TargetNotIndexed)
                        ),
                        "{mode} {form:?} {spec}"
                    );
                }
            }
        }
    })
}

#[test]
fn dot_directories_ac_1_directory_without_an_entry_gives_no_edge() {
    crate::test_process::run_test(None, || {
        let files = ["src/utils/a.ts", "src/utils/inner/b.ts", "src/utils.ts"];
        for (mode, manifest) in COMMONJS_SCOPES {
            let root = project(mode, manifest);
            for (from, spec) in DIRECTORY_SPECS {
                for form in [Form::Static, Form::Require] {
                    assert!(
                        matches!(
                            resolve_as(&root, &files, from, spec, form),
                            Resolution::Unresolved(Reason::TargetNotIndexed)
                        ),
                        "{mode} {form:?} {from} {spec}"
                    );
                }
            }
        }
    })
}

#[test]
fn dot_directories_ac_1_named_sibling_keeps_its_file() {
    crate::test_process::run_test(None, || {
        let files = ["src/a.ts", "src/utils.ts", "src/utils/index.ts"];
        for (mode, manifest) in COMMONJS_SCOPES {
            let root = project(mode, manifest);
            for form in [Form::Static, Form::Require] {
                assert_eq!(
                    target(resolve_as(&root, &files, "src/a.ts", "./utils", form)).as_deref(),
                    Some("src/utils.ts"),
                    "{mode} {form:?}"
                );
            }
        }
    })
}

#[test]
fn dot_directories_ac_1_parent_of_a_top_level_folder_is_the_root() {
    crate::test_process::run_test(None, || {
        let files = ["src/a.ts", "index.ts"];
        for (mode, manifest) in COMMONJS_SCOPES {
            let root = project(mode, manifest);
            for spec in ["..", "../", "./.."] {
                assert_eq!(
                    target(resolve_as(&root, &files, "src/a.ts", spec, Form::Static)).as_deref(),
                    Some("index.ts"),
                    "{mode} {spec}"
                );
            }
            assert!(
                matches!(
                    resolve_as(&root, &files, "src/a.ts", "../..", Form::Static),
                    Resolution::Unresolved(Reason::TargetNotIndexed)
                ),
                "{mode}"
            );
        }
    })
}

#[test]
fn dot_directories_ac_2_esm_directory_specifiers_report_a_directory_import() {
    crate::test_process::run_test(None, || {
        for mode in ["node16", "nodenext"] {
            for (package_type, form) in ESM_USAGES {
                let root = project(mode, &format!(r#"{{"type":"{package_type}"}}"#));
                for (from, spec) in DIRECTORY_SPECS {
                    assert!(
                        matches!(
                            resolve_as(&root, &UTILS, from, spec, form),
                            Resolution::Unresolved(Reason::DirectoryImportNotAllowed)
                        ),
                        "{mode} {form:?} {from} {spec}"
                    );
                }
            }
        }
    })
}

#[test]
fn dot_directories_ac_2_esm_directory_main_reports_a_directory_import() {
    crate::test_process::run_test(None, || {
        for mode in ["node16", "nodenext"] {
            for (package_type, form) in ESM_USAGES {
                let root = project(mode, "{}");
                root.write(
                    "src/feat/package.json",
                    &format!(r#"{{"type":"{package_type}","main":"./entry.ts"}}"#),
                );
                assert!(
                    matches!(
                        resolve_as(&root, &FEAT, "src/feat/x.ts", ".", form),
                        Resolution::Unresolved(Reason::DirectoryImportNotAllowed)
                    ),
                    "{mode} {form:?}"
                );
            }
        }
    })
}

#[test]
fn dot_directories_ac_2_esm_sibling_file_does_not_ask_for_an_extension() {
    crate::test_process::run_test(None, || {
        let files = ["src/utils/a.ts", "src/utils/inner/b.ts", "src/utils.ts"];
        for mode in ["node16", "nodenext"] {
            for (package_type, form) in ESM_USAGES {
                let root = project(mode, &format!(r#"{{"type":"{package_type}"}}"#));
                for (from, spec) in DIRECTORY_SPECS {
                    assert!(
                        matches!(
                            resolve_as(&root, &files, from, spec, form),
                            Resolution::Unresolved(Reason::TargetNotIndexed)
                        ),
                        "{mode} {form:?} {from} {spec}"
                    );
                }
            }
        }
    })
}

#[test]
fn dot_directories_ac_2_esm_empty_directory_main_finds_no_target() {
    crate::test_process::run_test(None, || {
        let files = ["src/feat/x.ts", "src/feat.ts"];
        for mode in ["node16", "nodenext"] {
            for (package_type, form) in ESM_USAGES {
                let root = project(mode, "{}");
                root.write(
                    "src/feat/package.json",
                    &format!(r#"{{"type":"{package_type}","main":""}}"#),
                );
                assert!(
                    matches!(
                        resolve_as(&root, &files, "src/feat/x.ts", ".", form),
                        Resolution::Unresolved(Reason::TargetNotIndexed)
                    ),
                    "{mode} {form:?}"
                );
            }
        }
    })
}
