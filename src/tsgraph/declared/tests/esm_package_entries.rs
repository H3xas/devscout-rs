use super::*;

const ESM_MODES: [&str; 2] = ["node16", "nodenext"];

fn member(mode: &str, manifest: &str) -> Temp {
    let root = Temp::new();
    root.write(
        "tsconfig.json",
        &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
    );
    root.write(
        "package.json",
        r#"{"type":"module","workspaces":["packages/*"]}"#,
    );
    root.write("packages/pkg/package.json", manifest);
    root
}

fn unresolved(answer: Resolution, reason: Reason) -> bool {
    matches!(answer, Resolution::Unresolved(found) if found == reason)
}

fn esm_answer(manifest: &str, files: &[&str], spec: &str) -> Vec<(&'static str, Resolution)> {
    ESM_MODES
        .iter()
        .map(|mode| {
            let root = member(mode, manifest);
            (*mode, resolve(&root, files, spec, Usage::Import))
        })
        .collect()
}

fn assert_esm_target(manifest: &str, files: &[&str], spec: &str, expected: Option<&str>) {
    for (mode, answer) in esm_answer(manifest, files, spec) {
        assert_eq!(
            target(answer).as_deref(),
            expected,
            "{mode} {manifest} {spec}"
        );
    }
}

fn assert_esm_reason(manifest: &str, files: &[&str], spec: &str, reason: Reason) {
    for (mode, answer) in esm_answer(manifest, files, spec) {
        assert!(unresolved(answer, reason), "{mode} {manifest} {spec}");
    }
}

#[test]
fn esm_package_entries_ac_3_module_main_without_an_extension_needs_one() {
    crate::test_process::run_test(None, || {
        for main in ["./src/user.service", "src/user.service"] {
            assert_esm_reason(
                &format!(r#"{{"name":"pkg","type":"module","main":"{main}"}}"#),
                &["src/use.ts", "packages/pkg/src/user.service.ts"],
                "pkg",
                Reason::EsmExtensionRequired,
            );
        }
    })
}

#[test]
fn esm_package_entries_ac_3_extensionless_module_main_falls_back_to_the_root_index() {
    crate::test_process::run_test(None, || {
        for main in ["./src/entry", "src/entry"] {
            assert_esm_target(
                &format!(r#"{{"name":"pkg","type":"module","main":"{main}"}}"#),
                &[
                    "src/use.ts",
                    "packages/pkg/src/entry.ts",
                    "packages/pkg/index.ts",
                ],
                "pkg",
                Some("packages/pkg/index.ts"),
            );
        }
    })
}

#[test]
fn esm_package_entries_ac_3_module_main_naming_a_directory_is_a_directory_import() {
    crate::test_process::run_test(None, || {
        let manifest = r#"{"name":"pkg","type":"module","main":"./lib"}"#;
        assert_esm_reason(
            manifest,
            &["src/use.ts", "packages/pkg/lib/index.ts"],
            "pkg",
            Reason::DirectoryImportNotAllowed,
        );
        assert_esm_target(
            manifest,
            &[
                "src/use.ts",
                "packages/pkg/lib/index.ts",
                "packages/pkg/index.ts",
            ],
            "pkg",
            Some("packages/pkg/index.ts"),
        );
    })
}

#[test]
fn esm_package_entries_ac_3_missing_main_falls_back_to_the_root_index() {
    crate::test_process::run_test(None, || {
        for manifest in [
            r#"{"name":"pkg","type":"module","main":"./dist/index.js"}"#,
            r#"{"name":"pkg","main":"./dist/index.js"}"#,
        ] {
            assert_esm_target(
                manifest,
                &["src/use.ts", "packages/pkg/index.ts"],
                "pkg",
                Some("packages/pkg/index.ts"),
            );
        }
    })
}

#[test]
fn esm_package_entries_ac_3_empty_or_absent_main_reads_the_root_index() {
    crate::test_process::run_test(None, || {
        for manifest in [
            r#"{"name":"pkg","type":"module","main":""}"#,
            r#"{"name":"pkg","type":"module"}"#,
            r#"{"name":"pkg","main":""}"#,
            r#"{"name":"pkg"}"#,
        ] {
            for index in [
                "packages/pkg/index.ts",
                "packages/pkg/index.tsx",
                "packages/pkg/index.js",
            ] {
                assert_esm_target(manifest, &["src/use.ts", index], "pkg", Some(index));
            }
            assert_esm_reason(
                manifest,
                &["src/use.ts", "packages/pkg/src/index.ts"],
                "pkg",
                Reason::TargetNotIndexed,
            );
        }
    })
}

#[test]
fn esm_package_entries_ac_3_module_main_naming_a_held_declaration_stops() {
    crate::test_process::run_test(None, || {
        assert_esm_reason(
            r#"{"name":"pkg","type":"module","main":"./types.d.ts"}"#,
            &[
                "src/use.ts",
                "packages/pkg/types.d.ts",
                "packages/pkg/index.ts",
            ],
            "pkg",
            Reason::DeclarationOnlyTarget,
        );
    })
}

#[test]
fn esm_package_entries_ac_3_written_main_extensions_keep_their_source() {
    crate::test_process::run_test(None, || {
        for (main, source) in [
            ("./src/entry.ts", "src/entry.ts"),
            ("./src/entry.js", "src/entry.ts"),
            ("./src/entry.mjs", "src/entry.mts"),
            ("./src/entry.cjs", "src/entry.cts"),
            ("./src/view.jsx", "src/view.tsx"),
            ("./src/user.service.js", "src/user.service.ts"),
            ("src/entry.js", "src/entry.ts"),
        ] {
            let source = format!("packages/pkg/{source}");
            assert_esm_target(
                &format!(r#"{{"name":"pkg","type":"module","main":"{main}"}}"#),
                &["src/use.ts", &source, "packages/pkg/index.ts"],
                "pkg",
                Some(&source),
            );
        }
    })
}

// A written TypeScript extension that misses still takes the replacement row
// of its JavaScript twin, as TypeScript does for every entry outside a map.
#[test]
fn esm_package_entries_ac_3_written_typescript_main_takes_its_replacement_row() {
    crate::test_process::run_test(None, || {
        for manifest in [
            r#"{"name":"pkg","type":"module","main":"./src/entry.ts"}"#,
            r#"{"name":"pkg","main":"./src/entry.ts"}"#,
        ] {
            assert_esm_target(
                manifest,
                &["src/use.ts", "packages/pkg/src/entry.tsx"],
                "pkg",
                Some("packages/pkg/src/entry.tsx"),
            );
        }
        assert_esm_target(
            r#"{"name":"pkg","type":"module","main":"./src/entry.mts"}"#,
            &["src/use.ts", "packages/pkg/src/entry.mjs"],
            "pkg",
            Some("packages/pkg/src/entry.mjs"),
        );
        for mode in ESM_MODES {
            let root = member(mode, r#"{"name":"pkg","type":"module"}"#);
            root.write(
                "packages/pkg/nest/package.json",
                r#"{"type":"module","main":"./impl.ts"}"#,
            );
            let files = [
                "src/use.ts",
                "packages/pkg/src/helper.tsx",
                "packages/pkg/nest/impl.tsx",
            ];
            for (spec, expected) in [
                ("pkg/src/helper.ts", "packages/pkg/src/helper.tsx"),
                ("pkg/nest", "packages/pkg/nest/impl.tsx"),
            ] {
                assert_eq!(
                    target(resolve(&root, &files, spec, Usage::Import)).as_deref(),
                    Some(expected),
                    "{mode} {spec}"
                );
            }
        }
    })
}

// A `main` is path text, so a written backslash reads as a slash under ESM
// usage too, at the root and in a nested manifest.
#[test]
fn esm_package_entries_ac_3_backslash_main_reads_as_a_slash() {
    crate::test_process::run_test(None, || {
        for manifest in [
            r#"{"name":"pkg","type":"module","main":".\\src\\entry.js"}"#,
            r#"{"name":"pkg","main":".\\src\\entry.js"}"#,
        ] {
            assert_esm_target(
                manifest,
                &["src/use.ts", "packages/pkg/src/entry.ts"],
                "pkg",
                Some("packages/pkg/src/entry.ts"),
            );
        }
        for nested in [
            r#"{"type":"module","main":".\\impl.js"}"#,
            r#"{"main":".\\impl.js"}"#,
        ] {
            for mode in ESM_MODES {
                let root = member(mode, r#"{"name":"pkg","type":"module"}"#);
                root.write("packages/pkg/nest/package.json", nested);
                let files = ["src/use.ts", "packages/pkg/nest/impl.ts"];
                assert_eq!(
                    target(resolve(&root, &files, "pkg/nest", Usage::Import)).as_deref(),
                    Some("packages/pkg/nest/impl.ts"),
                    "{mode} {nested}"
                );
            }
        }
    })
}

#[test]
fn esm_package_entries_ac_3_commonjs_package_main_keeps_its_lookup() {
    crate::test_process::run_test(None, || {
        assert_esm_target(
            r#"{"name":"pkg","main":"./src/user.service"}"#,
            &["src/use.ts", "packages/pkg/src/user.service.ts"],
            "pkg",
            Some("packages/pkg/src/user.service.ts"),
        );
        assert_esm_target(
            r#"{"name":"pkg","main":"./lib"}"#,
            &[
                "src/use.ts",
                "packages/pkg/lib/index.ts",
                "packages/pkg/index.ts",
            ],
            "pkg",
            Some("packages/pkg/lib/index.ts"),
        );
    })
}

#[test]
fn esm_package_entries_ac_3_module_main_build_mapping_needs_a_written_extension() {
    crate::test_process::run_test(None, || {
        for (main, expected) in [
            ("./dist/index.js", Some("packages/pkg/src/index.ts")),
            ("./dist/index", None),
        ] {
            for mode in ESM_MODES {
                let root = member(
                    mode,
                    &format!(r#"{{"name":"pkg","type":"module","main":"{main}"}}"#),
                );
                root.write(
                    "packages/pkg/tsconfig.json",
                    r#"{"compilerOptions":{"outDir":"dist","rootDir":"src"}}"#,
                );
                let files = ["src/use.ts", "packages/pkg/src/index.ts"];
                assert_eq!(
                    target(resolve(&root, &files, "pkg", Usage::Import)).as_deref(),
                    expected,
                    "{mode} {main}"
                );
            }
        }
    })
}

const SUBPATH_MANIFESTS: [&str; 2] = [r#"{"name":"pkg"}"#, r#"{"name":"pkg","type":"module"}"#];

const SUBPATH_FILES: [&str; 5] = [
    "src/use.ts",
    "packages/pkg/src/helper.ts",
    "packages/pkg/src/user.service.ts",
    "packages/pkg/src/dir/index.ts",
    "packages/pkg/src/view.tsx",
];

#[test]
fn esm_package_entries_ac_4_extensionless_subpaths_give_no_edge() {
    crate::test_process::run_test(None, || {
        for manifest in SUBPATH_MANIFESTS {
            for (spec, reason) in [
                ("pkg/src/helper", Reason::EsmExtensionRequired),
                ("pkg/src/user.service", Reason::EsmExtensionRequired),
                ("pkg/src/dir", Reason::DirectoryImportNotAllowed),
                ("pkg/src/dir/", Reason::DirectoryImportNotAllowed),
                ("pkg/src/helper.js/", Reason::EsmExtensionRequired),
                ("pkg/src/missing", Reason::TargetNotIndexed),
            ] {
                assert_esm_reason(manifest, &SUBPATH_FILES, spec, reason);
            }
        }
    })
}

#[test]
fn esm_package_entries_ac_4_written_subpath_extensions_reach_their_source() {
    crate::test_process::run_test(None, || {
        for manifest in SUBPATH_MANIFESTS {
            for (spec, source) in [
                ("pkg/src/helper.js", "packages/pkg/src/helper.ts"),
                ("pkg/src/helper.ts", "packages/pkg/src/helper.ts"),
                ("pkg/src/view.jsx", "packages/pkg/src/view.tsx"),
                ("pkg/src/dir/index.js", "packages/pkg/src/dir/index.ts"),
            ] {
                assert_esm_target(manifest, &SUBPATH_FILES, spec, Some(source));
            }
        }
    })
}

fn host(mode: &str) -> Temp {
    let root = member(mode, r#"{"name":"pkg","type":"module"}"#);
    for (dir, manifest) in [
        ("cjsext", r#"{"main":"./impl.js"}"#),
        ("cjsbare", r#"{"main":"./impl"}"#),
        ("modext", r#"{"type":"module","main":"./impl.js"}"#),
        ("modbare", r#"{"type":"module","main":"./impl"}"#),
        ("nomain", "{}"),
        ("emptymain", r#"{"main":""}"#),
        ("modemptymain", r#"{"type":"module","main":""}"#),
        ("cjsfail", r#"{"main":"./dist/index.js"}"#),
    ] {
        root.write(&format!("packages/pkg/{dir}/package.json"), manifest);
    }
    root
}

const HOST_FILES: [&str; 13] = [
    "src/use.ts",
    "packages/pkg/cjsext/impl.ts",
    "packages/pkg/cjsext/index.ts",
    "packages/pkg/cjsbare/impl.ts",
    "packages/pkg/cjsbare/index.ts",
    "packages/pkg/modext/impl.ts",
    "packages/pkg/modext/index.ts",
    "packages/pkg/modbare/impl.ts",
    "packages/pkg/modbare/index.ts",
    "packages/pkg/nomain/index.ts",
    "packages/pkg/emptymain/index.ts",
    "packages/pkg/modemptymain/index.ts",
    "packages/pkg/cjsfail/index.ts",
];

#[test]
fn esm_package_entries_ac_4_subpath_directory_follows_its_own_main() {
    crate::test_process::run_test(None, || {
        for mode in ESM_MODES {
            let root = host(mode);
            for (spec, expected) in [
                ("pkg/cjsext", Some("packages/pkg/cjsext/impl.ts")),
                ("pkg/cjsbare", Some("packages/pkg/cjsbare/impl.ts")),
                ("pkg/modext", Some("packages/pkg/modext/impl.ts")),
                ("pkg/modbare", None),
            ] {
                assert_eq!(
                    target(resolve(&root, &HOST_FILES, spec, Usage::Import)).as_deref(),
                    expected,
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn esm_package_entries_ac_4_subpath_directory_without_a_main_target_is_a_directory_import() {
    crate::test_process::run_test(None, || {
        for mode in ESM_MODES {
            let root = host(mode);
            for spec in [
                "pkg/nomain",
                "pkg/emptymain",
                "pkg/modemptymain",
                "pkg/cjsfail",
            ] {
                assert!(
                    unresolved(
                        resolve(&root, &HOST_FILES, spec, Usage::Import),
                        Reason::DirectoryImportNotAllowed
                    ),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn esm_package_entries_ac_5_commonjs_usage_bundler_and_node10_keep_their_targets() {
    crate::test_process::run_test(None, || {
        let cases: [(&str, &[&str], &str, &str); 5] = [
            (
                r#"{"name":"pkg","type":"module","main":"./src/user.service"}"#,
                &["packages/pkg/src/user.service.ts"],
                "pkg",
                "packages/pkg/src/user.service.ts",
            ),
            (
                r#"{"name":"pkg","type":"module","main":"./src/entry"}"#,
                &["packages/pkg/src/entry.ts", "packages/pkg/index.ts"],
                "pkg",
                "packages/pkg/src/entry.ts",
            ),
            (
                r#"{"name":"pkg","type":"module","main":"./lib"}"#,
                &["packages/pkg/lib/index.ts", "packages/pkg/index.ts"],
                "pkg",
                "packages/pkg/lib/index.ts",
            ),
            (
                r#"{"name":"pkg","type":"module"}"#,
                &["packages/pkg/src/helper.ts"],
                "pkg/src/helper",
                "packages/pkg/src/helper.ts",
            ),
            (
                r#"{"name":"pkg","type":"module"}"#,
                &["packages/pkg/src/dir/index.ts"],
                "pkg/src/dir",
                "packages/pkg/src/dir/index.ts",
            ),
        ];
        let usages = [
            ("node16", "src/use.ts", Form::Require),
            ("node16", "src/use.cts", Form::Static),
            ("nodenext", "src/use.ts", Form::Require),
            ("nodenext", "src/use.cts", Form::Static),
            ("bundler", "src/use.ts", Form::Static),
            ("bundler", "src/use.ts", Form::Require),
            ("node10", "src/use.ts", Form::Static),
            ("node10", "src/use.ts", Form::Require),
        ];
        for (manifest, members, spec, expected) in cases {
            for (mode, from, form) in usages {
                let root = member(mode, manifest);
                let files: Vec<&str> = std::iter::once(from)
                    .chain(members.iter().copied())
                    .collect();
                assert_eq!(
                    target(resolve_as(&root, &files, from, spec, form)).as_deref(),
                    Some(expected),
                    "{mode} {from} {form:?} {manifest} {spec}"
                );
            }
        }
    })
}
