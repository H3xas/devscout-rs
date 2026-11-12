use super::*;

const MODES: [(&str, Usage); 8] = [
    ("bundler", Usage::Import),
    ("bundler", Usage::Require),
    ("node10", Usage::Import),
    ("node10", Usage::Require),
    ("node16", Usage::Import),
    ("node16", Usage::Require),
    ("nodenext", Usage::Import),
    ("nodenext", Usage::Require),
];

// An extensionless relative name is legal only outside ESM usage.
const NON_ESM: [(&str, Usage); 6] = [
    ("bundler", Usage::Import),
    ("bundler", Usage::Require),
    ("node10", Usage::Import),
    ("node10", Usage::Require),
    ("node16", Usage::Require),
    ("nodenext", Usage::Require),
];

fn answer(mode: &str, importer: &str, present: &[&str], spec: &str, usage: Usage) -> Resolution {
    let root = Temp::new();
    root.write(
        "tsconfig.json",
        &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
    );
    let mut files = vec![importer];
    files.extend_from_slice(present);
    resolve(&root, &files, spec, usage)
}

fn reach(mode: &str, importer: &str, present: &[&str], spec: &str, usage: Usage) -> Option<String> {
    target(answer(mode, importer, present, spec, usage))
}

fn misses(mode: &str, importer: &str, present: &[&str], spec: &str, usage: Usage) -> bool {
    matches!(
        answer(mode, importer, present, spec, usage),
        Resolution::Unresolved(Reason::TargetNotIndexed)
    )
}

#[test]
fn extension_replacement_ac_1_relative_names_take_the_replacement_rows() {
    crate::test_process::run_test(None, || {
        let cases: &[(&str, &[&str], &str, &str)] = &[
            ("src/use.ts", &["src/comp.tsx"], "./comp.ts", "src/comp.tsx"),
            ("src/use.ts", &["src/comp.js"], "./comp.ts", "src/comp.js"),
            ("src/use.ts", &["src/comp.jsx"], "./comp.ts", "src/comp.jsx"),
            (
                "src/use.ts",
                &["src/comp.ts", "src/comp.tsx"],
                "./comp.ts",
                "src/comp.ts",
            ),
            (
                "src/use.ts",
                &["src/comp.tsx", "src/comp.js"],
                "./comp.ts",
                "src/comp.tsx",
            ),
            (
                "src/use.ts",
                &["src/comp.js", "src/comp.jsx"],
                "./comp.ts",
                "src/comp.js",
            ),
            ("src/use.ts", &["src/comp.ts"], "./comp.tsx", "src/comp.ts"),
            (
                "src/use.ts",
                &["src/comp.ts", "src/comp.jsx"],
                "./comp.tsx",
                "src/comp.ts",
            ),
            (
                "src/use.ts",
                &["src/comp.jsx", "src/comp.js"],
                "./comp.tsx",
                "src/comp.jsx",
            ),
            ("src/use.ts", &["src/comp.js"], "./comp.tsx", "src/comp.js"),
            (
                "src/use.ts",
                &["src/comp.mjs"],
                "./comp.mts",
                "src/comp.mjs",
            ),
            (
                "src/use.ts",
                &["src/comp.cjs"],
                "./comp.cts",
                "src/comp.cjs",
            ),
            (
                "src/use.ts",
                &["src/user.service.tsx"],
                "./user.service.ts",
                "src/user.service.tsx",
            ),
            (
                "src/nested/use.ts",
                &["src/comp.tsx"],
                "../comp.ts",
                "src/comp.tsx",
            ),
        ];
        for (mode, usage) in MODES {
            for (importer, present, spec, hit) in cases {
                assert_eq!(
                    reach(mode, importer, present, spec, usage).as_deref(),
                    Some(*hit),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn extension_replacement_ac_1_rows_are_the_typescript_order() {
    crate::test_process::run_test(None, || {
        let families: &[(&str, &[&str])] = &[
            (".ts", &[".ts", ".tsx", ".js", ".jsx"]),
            (".tsx", &[".tsx", ".ts", ".jsx", ".js"]),
            (".mts", &[".mts", ".mjs"]),
            (".cts", &[".cts", ".cjs"]),
        ];
        for (mode, usage) in MODES {
            for (written, row) in families {
                for suffix in *row {
                    let present = [format!("src/comp{suffix}")];
                    let present: Vec<&str> = present.iter().map(String::as_str).collect();
                    let expected = format!("src/comp{suffix}");
                    assert_eq!(
                        reach(
                            mode,
                            "src/use.ts",
                            &present,
                            &format!("./comp{written}"),
                            usage
                        )
                        .as_deref(),
                        Some(expected.as_str()),
                        "{mode} ./comp{written} beside {suffix}"
                    );
                }
            }
        }
    })
}

#[test]
fn extension_replacement_ac_2_families_stay_apart_and_a_declaration_gives_no_edge() {
    crate::test_process::run_test(None, || {
        let cases: &[(&[&str], &str)] = &[
            (
                &["src/comp.ts", "src/comp.tsx", "src/comp.js", "src/comp.cts"],
                "./comp.mts",
            ),
            (
                &["src/comp.ts", "src/comp.tsx", "src/comp.js", "src/comp.mts"],
                "./comp.cts",
            ),
            (
                &[
                    "src/comp.mts",
                    "src/comp.cts",
                    "src/comp.mjs",
                    "src/comp.cjs",
                ],
                "./comp.ts",
            ),
            (
                &[
                    "src/comp.mts",
                    "src/comp.cts",
                    "src/comp.mjs",
                    "src/comp.cjs",
                ],
                "./comp.tsx",
            ),
            (&["src/comp.d.ts"], "./comp.ts"),
            (&["src/comp.d.mts"], "./comp.mts"),
        ];
        for (mode, usage) in MODES {
            for (present, spec) in cases {
                assert!(
                    misses(mode, "src/use.ts", present, spec, usage),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn extension_replacement_ac_3_aliases_and_base_url_take_the_rows() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in MODES {
            let root = Temp::new();
            root.write(
            "tsconfig.json",
            &format!(
                r#"{{"compilerOptions":{{"moduleResolution":"{mode}","paths":{{"@app/*":["src/*"],"@exact":["src/comp.ts"],"@typed":["src/comp.mts"]}}}}}}"#
            ),
        );
            let files = ["src/use.ts", "src/comp.tsx"];
            assert_eq!(
                target(resolve(&root, &files, "@app/comp.ts", usage)).as_deref(),
                Some("src/comp.tsx"),
                "{mode}"
            );
            assert_eq!(
                target(resolve(&root, &files, "@exact", usage)).as_deref(),
                Some("src/comp.tsx"),
                "{mode}"
            );
            let js = ["src/use.ts", "src/comp.js"];
            assert_eq!(
                target(resolve(&root, &js, "@app/comp.ts", usage)).as_deref(),
                Some("src/comp.js"),
                "{mode}"
            );
            let typed = ["src/use.ts", "src/comp.mjs"];
            assert_eq!(
                target(resolve(&root, &typed, "@typed", usage)).as_deref(),
                Some("src/comp.mjs"),
                "{mode}"
            );

            let base = Temp::new();
            base.write(
                "tsconfig.json",
                &format!(
                    r#"{{"compilerOptions":{{"moduleResolution":"{mode}","baseUrl":"src"}}}}"#
                ),
            );
            assert_eq!(
                target(resolve(&base, &files, "comp.ts", usage)).as_deref(),
                Some("src/comp.tsx"),
                "{mode}"
            );
        }
    })
}

#[test]
fn extension_replacement_ac_3_workspace_subpaths_and_main_take_the_rows() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in MODES {
            let root = Temp::new();
            root.write(
                "tsconfig.json",
                &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
            );
            root.write(
                "package.json",
                r#"{"type":"module","workspaces":["packages/*"]}"#,
            );
            root.write(
                "packages/lib/package.json",
                r#"{"name":"lib","type":"module","main":"./src/index.ts"}"#,
            );
            let files = ["src/use.ts", "packages/lib/src/comp.tsx"];
            assert_eq!(
                target(resolve(&root, &files, "lib/src/comp.ts", usage)).as_deref(),
                Some("packages/lib/src/comp.tsx"),
                "{mode}"
            );
            let js = ["src/use.ts", "packages/lib/src/comp.js"];
            assert_eq!(
                target(resolve(&root, &js, "lib/src/comp.ts", usage)).as_deref(),
                Some("packages/lib/src/comp.js"),
                "{mode}"
            );
            let typed = ["src/use.ts", "packages/lib/src/comp.mjs"];
            assert_eq!(
                target(resolve(&root, &typed, "lib/src/comp.mts", usage)).as_deref(),
                Some("packages/lib/src/comp.mjs"),
                "{mode}"
            );

            let index = ["src/use.ts", "packages/lib/src/index.tsx"];
            assert_eq!(
                target(resolve(&root, &index, "lib", usage)).as_deref(),
                Some("packages/lib/src/index.tsx"),
                "{mode}"
            );
            let output = ["src/use.ts", "packages/lib/src/index.js"];
            assert_eq!(
                target(resolve(&root, &output, "lib", usage)).as_deref(),
                Some("packages/lib/src/index.js"),
                "{mode}"
            );
        }
    })
}

#[test]
fn extension_replacement_ac_3_a_subpath_directory_main_takes_the_rows() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in MODES {
            let root = Temp::new();
            root.write(
                "tsconfig.json",
                &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
            );
            root.write(
                "package.json",
                r#"{"type":"module","workspaces":["packages/*"]}"#,
            );
            root.write("packages/lib/package.json", r#"{"name":"lib"}"#);
            root.write(
                "packages/lib/src/dir/package.json",
                r#"{"main":"./impl.ts"}"#,
            );
            let files = ["src/use.ts", "packages/lib/src/dir/impl.tsx"];
            assert_eq!(
                target(resolve(&root, &files, "lib/src/dir", usage)).as_deref(),
                Some("packages/lib/src/dir/impl.tsx"),
                "{mode}"
            );
        }
    })
}

#[test]
fn extension_replacement_ac_3_node10_reads_a_main_beside_an_exports_map() {
    crate::test_process::run_test(None, || {
        let root = Temp::new();
        root.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"node10"}}"#,
        );
        root.write("package.json", r#"{"workspaces":["packages/*"]}"#);
        root.write(
            "packages/lib/package.json",
            r#"{"name":"lib","main":"./src/index.ts","exports":{".":"./src/other.ts"}}"#,
        );
        let files = ["src/use.ts", "packages/lib/src/index.tsx"];
        assert_eq!(
            target(resolve(&root, &files, "lib", Usage::Import)).as_deref(),
            Some("packages/lib/src/index.tsx")
        );
    })
}

#[test]
fn extension_replacement_ac_3_a_relative_specifier_reading_a_directory_main_takes_the_rows() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
            ("nodenext", Usage::Require),
        ] {
            let root = Temp::new();
            root.write(
                "tsconfig.json",
                &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
            );
            root.write("src/feat/package.json", r#"{"main":"./entry.ts"}"#);
            let files = ["src/use.ts", "src/feat/entry.tsx"];
            assert_eq!(
                target(resolve(&root, &files, "./feat", usage)).as_deref(),
                Some("src/feat/entry.tsx"),
                "{mode}"
            );
        }
    })
}

#[test]
fn extension_replacement_ac_4_package_map_targets_keep_the_written_name() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("bundler", Usage::Require),
            ("node16", Usage::Import),
            ("node16", Usage::Require),
            ("nodenext", Usage::Import),
            ("nodenext", Usage::Require),
        ] {
            let root = Temp::new();
            root.write(
                "tsconfig.json",
                &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
            );
            root.write(
                "package.json",
                r#"{"type":"module","workspaces":["packages/*"]}"#,
            );
            root.write(
            "packages/lib/package.json",
            r#"{"name":"lib","type":"module","exports":{".":"./src/index.ts","./*":"./src/*"}}"#,
        );
            let files = [
                "src/use.ts",
                "packages/lib/src/index.tsx",
                "packages/lib/src/comp.tsx",
            ];
            assert!(
                matches!(
                    resolve(&root, &files, "lib", usage),
                    Resolution::Unresolved(Reason::TargetNotIndexed)
                ),
                "{mode} lib"
            );
            assert!(
                matches!(
                    resolve(&root, &files, "lib/comp.ts", usage),
                    Resolution::Unresolved(Reason::TargetNotIndexed)
                ),
                "{mode} lib/comp.ts"
            );

            let root = Temp::new();
            root.write(
                "tsconfig.json",
                &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
            );
            root.write(
            "package.json",
            r##"{"name":"self","type":"module","exports":"./src/comp.ts","imports":{"#own":"./src/comp.ts"}}"##,
        );
            for present in ["src/comp.tsx", "src/comp.js"] {
                let files = ["src/use.ts", present];
                for spec in ["self", "#own"] {
                    assert!(
                        matches!(
                            resolve(&root, &files, spec, usage),
                            Resolution::Unresolved(Reason::TargetNotIndexed)
                        ),
                        "{mode} {present} {spec}"
                    );
                }
            }
        }
    })
}

#[test]
fn extension_replacement_ac_5_other_names_keep_their_candidates() {
    crate::test_process::run_test(None, || {
        let cases: &[(&[&str], &str, &str)] = &[
            (&["src/comp.ts"], "./comp.js", "src/comp.ts"),
            (&["src/comp.tsx"], "./comp.jsx", "src/comp.tsx"),
            (&["src/comp.mts"], "./comp.mjs", "src/comp.mts"),
            (&["src/comp.cts"], "./comp.cjs", "src/comp.cts"),
        ];
        for (mode, usage) in MODES {
            assert!(misses(
                mode,
                "src/use.ts",
                &["src/a.custom"],
                "./a.custom",
                usage
            ));
            for (present, spec, hit) in cases {
                assert_eq!(
                    reach(mode, "src/use.ts", present, spec, usage).as_deref(),
                    Some(*hit),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn extension_replacement_ac_5_an_upper_case_extension_is_not_a_typescript_name() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in MODES {
            assert!(
                misses(mode, "src/use.ts", &["src/comp.tsx"], "./comp.TS", usage),
                "{mode}"
            );
        }
    })
}

#[test]
fn extension_replacement_ac_5_extensionless_names_keep_their_candidates() {
    crate::test_process::run_test(None, || {
        let cases: &[(&[&str], &str, &str)] = &[
            (&["src/comp.ts"], "./comp", "src/comp.ts"),
            (
                &["src/user.service.ts"],
                "./user.service",
                "src/user.service.ts",
            ),
        ];
        for (mode, usage) in NON_ESM {
            for (present, spec, hit) in cases {
                assert_eq!(
                    reach(mode, "src/use.ts", present, spec, usage).as_deref(),
                    Some(*hit),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn extension_replacement_ac_5_esm_keeps_its_extension_and_directory_rules() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [("node16", Usage::Import), ("nodenext", Usage::Import)] {
            assert!(matches!(
                answer(mode, "src/use.ts", &["src/comp.ts"], "./comp", usage),
                Resolution::Unresolved(Reason::EsmExtensionRequired)
            ));
            assert!(matches!(
                answer(
                    mode,
                    "src/use.ts",
                    &["src/comp.ts/index.ts"],
                    "./comp.ts",
                    usage
                ),
                Resolution::Unresolved(Reason::DirectoryImportNotAllowed)
            ));
        }
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
            ("nodenext", Usage::Require),
        ] {
            assert_eq!(
                reach(
                    mode,
                    "src/use.ts",
                    &["src/comp.ts/index.ts"],
                    "./comp.ts",
                    usage
                )
                .as_deref(),
                Some("src/comp.ts/index.ts"),
                "{mode}"
            );
        }
        for (mode, usage) in MODES {
            assert!(
                misses(
                    mode,
                    "src/use.ts",
                    &["src/comp.d.ts", "src/comp.ts"],
                    "./comp.d.ts",
                    usage
                ),
                "{mode}"
            );
        }
    })
}

#[test]
fn extension_replacement_ac_5_undeclared_and_classic_scopes_keep_the_legacy_resolver() {
    crate::test_process::run_test(None, || {
        for tsconfig in [
            r#"{"compilerOptions":{}}"#,
            r#"{"compilerOptions":{"moduleResolution":"classic"}}"#,
        ] {
            let root = Temp::new();
            root.write("tsconfig.json", tsconfig);
            let files = ["src/use.ts", "src/comp.tsx"];
            assert!(matches!(
                resolve(&root, &files, "./comp.ts", Usage::Import),
                Resolution::LegacyExternal
            ));
        }
    })
}
