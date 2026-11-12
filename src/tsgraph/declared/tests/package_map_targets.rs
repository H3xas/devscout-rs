use super::*;

fn unresolved(answer: Resolution, reason: Reason) -> bool {
    matches!(answer, Resolution::Unresolved(found) if found == reason)
}

fn workspace(mode: &str, member: &str) -> Temp {
    let root = Temp::new();
    root.write(
        "tsconfig.json",
        &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
    );
    root.write(
        "package.json",
        r#"{"type":"module","workspaces":["packages/*"]}"#,
    );
    root.write("packages/lib/package.json", member);
    root
}

#[test]
fn package_map_targets_ac_1_extensionless_exports_leave_no_edge() {
    crate::test_process::run_test(None, || {
        for mode in ["bundler", "node16", "nodenext"] {
            let root = workspace(
                mode,
                r#"{"name":"lib","type":"module","exports":{".":"./src/index","./deep":"./src/deep/index"}}"#,
            );
            let files = [
                "app/main.ts",
                "packages/lib/src/index.ts",
                "packages/lib/src/deep/index.ts",
            ];
            for spec in ["lib", "lib/deep"] {
                assert!(
                    unresolved(
                        resolve(&root, &files, spec, Usage::Import),
                        Reason::TargetNotIndexed
                    ),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn package_map_targets_ac_1_extensionless_commonjs_exports_leave_no_edge() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "node16",
            r#"{"name":"lib","exports":{".":"./src/index","./deep":"./src/deep/index"}}"#,
        );
        root.write("package.json", r#"{"workspaces":["packages/*"]}"#);
        let files = [
            "app/main.ts",
            "packages/lib/src/index.ts",
            "packages/lib/src/deep/index.ts",
        ];
        for spec in ["lib", "lib/deep"] {
            assert!(
                unresolved(
                    resolve(&root, &files, spec, Usage::Require),
                    Reason::TargetNotIndexed
                ),
                "{spec}"
            );
        }
    })
}

#[test]
fn package_map_targets_ac_1_extensionless_self_name_and_imports_leave_no_edge() {
    crate::test_process::run_test(None, || {
        let root = Temp::new();
        root.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"bundler"}}"#,
        );
        root.write(
        "package.json",
        r##"{"name":"self","type":"module","exports":"./src/index","imports":{"#lib":"./src/lib"}}"##,
    );
        let files = ["src/use.ts", "src/index.ts", "src/lib.ts"];
        for spec in ["self", "#lib"] {
            assert!(
                unresolved(
                    resolve(&root, &files, spec, Usage::Import),
                    Reason::TargetNotIndexed
                ),
                "{spec}"
            );
        }
        root.write(
            "package.json",
            r##"{"name":"self","imports":{"#lib":"./src/lib"}}"##,
        );
        assert!(unresolved(
            resolve(&root, &files, "#lib", Usage::Require),
            Reason::TargetNotIndexed
        ));
    })
}

#[test]
fn package_map_targets_ac_1_dotted_targets_leave_no_edge() {
    crate::test_process::run_test(None, || {
        for (mode, package_type, usage) in [
            ("bundler", "module", Usage::Import),
            ("node16", "commonjs", Usage::Require),
            ("nodenext", "module", Usage::Import),
        ] {
            let root = workspace(
                mode,
                r#"{"name":"lib","type":"module","exports":{"./svc":"./src/svc.service","./deep":"./src/util.service/index"}}"#,
            );
            root.write(
                "package.json",
                &format!(r#"{{"type":"{package_type}","workspaces":["packages/*"]}}"#),
            );
            let files = [
                "app/main.ts",
                "packages/lib/src/svc.service.ts",
                "packages/lib/src/util.service/index.ts",
            ];
            for spec in ["lib/svc", "lib/deep"] {
                assert!(
                    unresolved(
                        resolve(&root, &files, spec, usage),
                        Reason::TargetNotIndexed
                    ),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn package_map_targets_ac_1_wildcard_and_directory_targets_leave_no_edge() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","exports":{"./src/*":"./src/*","./dir":"./src/util"}}"#,
        );
        let files = [
            "app/main.ts",
            "packages/lib/src/x.ts",
            "packages/lib/src/util/index.ts",
        ];
        for spec in ["lib/src/x", "lib/dir"] {
            assert!(
                unresolved(
                    resolve(&root, &files, spec, Usage::Import),
                    Reason::TargetNotIndexed
                ),
                "{spec}"
            );
        }
    })
}

#[test]
fn package_map_targets_ac_1_outdir_targets_leave_no_edge() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","exports":{"./index":"./dist/index","./svc":"./dist/svc.service"}}"#,
        );
        root.write(
            "packages/lib/tsconfig.json",
            r#"{"compilerOptions":{"outDir":"dist","rootDir":"src"}}"#,
        );
        let files = [
            "app/main.ts",
            "packages/lib/src/index.ts",
            "packages/lib/src/svc.service.ts",
        ];
        for spec in ["lib/index", "lib/svc"] {
            assert!(
                unresolved(
                    resolve(&root, &files, spec, Usage::Import),
                    Reason::TargetNotIndexed
                ),
                "{spec}"
            );
        }
    })
}

#[test]
fn package_map_targets_ac_1_sole_rejected_target_sets_the_reason() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "node16",
            r#"{"name":"lib","type":"module","exports":{".":"./src/index","./absent":"./src/absent"}}"#,
        );
        let files = ["app/main.ts", "packages/lib/src/index.ts"];
        for spec in ["lib", "lib/absent"] {
            assert!(
                unresolved(
                    resolve(&root, &files, spec, Usage::Import),
                    Reason::TargetNotIndexed
                ),
                "{spec}"
            );
        }
    })
}

#[test]
fn package_map_targets_ac_1_unsupported_suffixes_get_no_appended_extension() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","exports":{"./dot":"./src/x.","./upper":"./src/y.TS"}}"#,
        );
        let files = [
            "app/main.ts",
            "packages/lib/src/x..ts",
            "packages/lib/src/y.TS.ts",
        ];
        for spec in ["lib/dot", "lib/upper"] {
            assert!(
                unresolved(
                    resolve(&root, &files, spec, Usage::Import),
                    Reason::TargetNotIndexed
                ),
                "{spec}"
            );
        }
    })
}

#[test]
fn package_map_targets_ac_2_typescript_targets_resolve_by_written_path() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","exports":{"./a":"./src/a.ts","./b":"./src/b.tsx","./c":"./src/c.mts","./d":"./src/d.cts"}}"#,
        );
        let files = [
            "app/main.ts",
            "packages/lib/src/a.ts",
            "packages/lib/src/b.tsx",
            "packages/lib/src/c.mts",
            "packages/lib/src/d.cts",
        ];
        for (spec, hit) in [
            ("lib/a", "packages/lib/src/a.ts"),
            ("lib/b", "packages/lib/src/b.tsx"),
            ("lib/c", "packages/lib/src/c.mts"),
            ("lib/d", "packages/lib/src/d.cts"),
        ] {
            assert_eq!(
                target(resolve(&root, &files, spec, Usage::Import)).as_deref(),
                Some(hit),
                "{spec}"
            );
        }
    })
}

#[test]
fn package_map_targets_ac_2_javascript_targets_keep_substitution_and_fallback() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","exports":{"./a":"./src/a.js","./b":"./src/b.jsx","./c":"./src/c.mjs","./d":"./src/d.cjs","./e":"./lib/e.js"}}"#,
        );
        let files = [
            "app/main.ts",
            "packages/lib/src/a.ts",
            "packages/lib/src/b.tsx",
            "packages/lib/src/c.mts",
            "packages/lib/src/d.cts",
            "packages/lib/lib/e.js",
        ];
        for (spec, hit) in [
            ("lib/a", "packages/lib/src/a.ts"),
            ("lib/b", "packages/lib/src/b.tsx"),
            ("lib/c", "packages/lib/src/c.mts"),
            ("lib/d", "packages/lib/src/d.cts"),
            ("lib/e", "packages/lib/lib/e.js"),
        ] {
            assert_eq!(
                target(resolve(&root, &files, spec, Usage::Import)).as_deref(),
                Some(hit),
                "{spec}"
            );
        }
    })
}

#[test]
fn package_map_targets_ac_2_wildcards_keep_their_written_extension() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","exports":{"./js/*":"./src/*.js","./byspec/*":"./src/*"}}"#,
        );
        let files = [
            "app/main.ts",
            "packages/lib/src/a.ts",
            "packages/lib/src/b.ts",
        ];
        assert_eq!(
            target(resolve(&root, &files, "lib/js/a", Usage::Import)).as_deref(),
            Some("packages/lib/src/a.ts")
        );
        assert_eq!(
            target(resolve(&root, &files, "lib/byspec/b.ts", Usage::Import)).as_deref(),
            Some("packages/lib/src/b.ts")
        );
        assert!(unresolved(
            resolve(&root, &files, "lib/byspec/a", Usage::Import),
            Reason::TargetNotIndexed
        ));
    })
}

#[test]
fn package_map_targets_ac_2_explicit_outdir_target_maps_to_source() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","exports":{".":"./dist/index.js"}}"#,
        );
        root.write(
            "packages/lib/tsconfig.json",
            r#"{"compilerOptions":{"outDir":"dist","rootDir":"src"}}"#,
        );
        let files = ["app/main.ts", "packages/lib/src/index.ts"];
        assert_eq!(
            target(resolve(&root, &files, "lib", Usage::Import)).as_deref(),
            Some("packages/lib/src/index.ts")
        );
    })
}

#[test]
fn package_map_targets_ac_2_missing_explicit_target_is_not_replaced_by_a_sibling() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","exports":{".":"./src/name.ts"}}"#,
        );
        let files = ["app/main.ts", "packages/lib/src/name.tsx"];
        assert!(unresolved(
            resolve(&root, &files, "lib", Usage::Import),
            Reason::TargetNotIndexed
        ));
    })
}

#[test]
fn package_map_targets_ac_2_pass_precedence_is_retained() {
    crate::test_process::run_test(None, || {
        let root = Temp::new();
        root.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"bundler"}}"#,
        );
        root.write(
            "package.json",
            r#"{"type":"module","workspaces":["packages/*"]}"#,
        );
        root.write(
            "packages/lib/package.json",
            r#"{"name":"lib","type":"module","exports":{".":{"import":"./dist/index.js"}}}"#,
        );
        root.write(
            "packages/lib/tsconfig.json",
            r#"{"compilerOptions":{"outDir":"dist","rootDir":"src"}}"#,
        );
        let files = [
            "app/main.ts",
            "packages/lib/dist/index.ts",
            "packages/lib/src/index.ts",
        ];
        assert_eq!(
            target(resolve(&root, &files, "lib", Usage::Import)).as_deref(),
            Some("packages/lib/dist/index.ts")
        );
        let own = Temp::new();
        own.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"bundler"}}"#,
        );
        own.write(
        "package.json",
        r##"{"name":"self","type":"module","exports":"./src/index.ts","imports":{"#x":{"import":"./lib/x.js","default":"./src/x.ts"}}}"##,
    );
        let files = ["src/use.ts", "src/index.ts", "lib/x.js", "src/x.ts"];
        assert_eq!(
            target(resolve(&own, &files, "#x", Usage::Import)).as_deref(),
            Some("lib/x.js")
        );
    })
}

#[test]
fn package_map_targets_ac_3_a_rejected_target_lets_a_later_extended_target_resolve() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","exports":{".":{"import":"./src/missing","default":"./src/index.js"}}}"#,
        );
        let files = ["app/main.ts", "packages/lib/src/index.ts"];
        assert_eq!(
            target(resolve(&root, &files, "lib", Usage::Import)).as_deref(),
            Some("packages/lib/src/index.ts")
        );
    })
}

#[test]
fn package_map_targets_ac_3_a_map_miss_does_not_fall_back_to_package_main() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","main":"./src/main.ts","exports":{".":"./src/absent"}}"#,
        );
        let files = ["app/main.ts", "packages/lib/src/main.ts"];
        assert!(unresolved(
            resolve(&root, &files, "lib", Usage::Import),
            Reason::TargetNotIndexed
        ));
    })
}

#[test]
fn package_map_targets_ac_3_node10_keeps_main_probing() {
    crate::test_process::run_test(None, || {
        let root = Temp::new();
        root.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"node10"}}"#,
        );
        root.write("package.json", r#"{"workspaces":["packages/*"]}"#);
        root.write(
            "packages/lib/package.json",
            r#"{"name":"lib","main":"./lib/config.prod","exports":{".":"./src/absent"}}"#,
        );
        let files = ["app/main.ts", "packages/lib/lib/config.prod.ts"];
        assert_eq!(
            target(resolve(&root, &files, "lib", Usage::Import)).as_deref(),
            Some("packages/lib/lib/config.prod.ts")
        );
    })
}

#[test]
fn package_map_targets_ac_3_relative_and_alias_probes_append_extensions() {
    crate::test_process::run_test(None, || {
        let root = Temp::new();
        root.write(
        "tsconfig.json",
        r#"{"compilerOptions":{"moduleResolution":"bundler","baseUrl":".","paths":{"@lib/*":["lib/*"]}}}"#,
    );
        let files = ["src/use.ts", "src/user.service.ts", "lib/conf.prod.ts"];
        assert_eq!(
            target(resolve(&root, &files, "./user.service", Usage::Import)).as_deref(),
            Some("src/user.service.ts")
        );
        assert_eq!(
            target(resolve(&root, &files, "@lib/conf.prod", Usage::Import)).as_deref(),
            Some("lib/conf.prod.ts")
        );
    })
}

#[test]
fn package_map_targets_ac_3_declaration_and_segment_stops_keep_their_place() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "node16",
            r#"{"name":"lib","type":"module","exports":{".":{"import":"./types.d.ts","default":"./src/index.ts"},"./up":"./../q/secret.ts","./ok":"./src/index.ts"}}"#,
        );
        let files = [
            "app/main.ts",
            "packages/lib/types.d.ts",
            "packages/lib/src/index.ts",
            "packages/q/secret.ts",
        ];
        assert!(unresolved(
            resolve(&root, &files, "lib", Usage::Import),
            Reason::DeclarationOnlyTarget
        ));
        assert!(unresolved(
            resolve(&root, &files, "lib/up", Usage::Import),
            Reason::TargetNotIndexed
        ));
        assert_eq!(
            target(resolve(&root, &files, "lib/ok", Usage::Import)).as_deref(),
            Some("packages/lib/src/index.ts")
        );
    })
}
