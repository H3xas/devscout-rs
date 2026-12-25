use super::*;

fn workspace(mode: &str, package: &str) -> Temp {
    let root = Temp::new();
    root.write(
        "tsconfig.json",
        &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
    );
    root.write("package.json", r#"{"workspaces":["packages/*"]}"#);
    root.write("packages/lib/package.json", package);
    root
}

fn unresolved(answer: Resolution, reason: Reason) -> bool {
    matches!(answer, Resolution::Unresolved(found) if found == reason)
}

#[test]
fn written_path_separators_ac_1_map_targets_change_backslash_before_the_join() {
    crate::test_process::run_test(None, || {
        for mode in ["bundler", "node16", "nodenext"] {
            let root = workspace(mode, r#"{"name":"lib","exports":{"./in":"./src\\x.ts"}}"#);
            assert_eq!(
                target(resolve(
                    &root,
                    &["app/main.ts", "packages/lib/src/x.ts"],
                    "lib/in",
                    Usage::Import
                ))
                .as_deref(),
                Some("packages/lib/src/x.ts"),
                "{mode}"
            );
            let root = workspace(mode, r#"{"name":"lib","exports":"./src\\index.ts"}"#);
            assert_eq!(
                target(resolve(
                    &root,
                    &["app/main.ts", "packages/lib/src/index.ts"],
                    "lib",
                    Usage::Import
                ))
                .as_deref(),
                Some("packages/lib/src/index.ts"),
                "{mode}"
            );
            let root = workspace(mode, r#"{"name":"lib","exports":{"./*":"./src\\*.ts"}}"#);
            let files = [
                "app/main.ts",
                "packages/lib/src/x.ts",
                "packages/lib/src/index.ts",
            ];
            for (spec, expected) in [
                ("lib/x", "packages/lib/src/x.ts"),
                ("lib/index", "packages/lib/src/index.ts"),
            ] {
                assert_eq!(
                    target(resolve(&root, &files, spec, Usage::Import)).as_deref(),
                    Some(expected),
                    "{mode} {spec}"
                );
            }
            let root = workspace(
                mode,
                r#"{"name":"lib","exports":{".":{"import":"./src\\x.ts","default":"./src/index.ts"}}}"#,
            );
            assert_eq!(
                target(resolve(
                    &root,
                    &[
                        "app/main.ts",
                        "packages/lib/src/x.ts",
                        "packages/lib/src/index.ts"
                    ],
                    "lib",
                    Usage::Import
                ))
                .as_deref(),
                Some("packages/lib/src/x.ts"),
                "{mode}"
            );
            let root = workspace(
                mode,
                r#"{"name":"lib","exports":{".":["./src\\..\\..\\q\\secret.ts","./src\\x.ts"]}}"#,
            );
            assert_eq!(
                target(resolve(
                    &root,
                    &[
                        "app/main.ts",
                        "packages/lib/src/x.ts",
                        "packages/q/secret.ts"
                    ],
                    "lib",
                    Usage::Import
                ))
                .as_deref(),
                Some("packages/lib/src/x.ts"),
                "{mode}"
            );
            let root = workspace(mode, r##"{"name":"lib","imports":{"#in":"./src\\x.ts"}}"##);
            assert_eq!(
                target(resolve(
                    &root,
                    &["packages/lib/src/use.ts", "packages/lib/src/x.ts"],
                    "#in",
                    Usage::Import
                ))
                .as_deref(),
                Some("packages/lib/src/x.ts"),
                "{mode}"
            );
        }
    })
}

#[test]
fn written_path_separators_ac_1_a_written_leading_dot_stays_without_an_edge() {
    crate::test_process::run_test(None, || {
        for mode in ["bundler", "node16", "nodenext"] {
            let root = workspace(mode, r#"{"name":"lib","exports":{"./a":".\\src\\x.ts"}}"#);
            assert!(unresolved(
                resolve(
                    &root,
                    &["app/main.ts", "packages/lib/src/x.ts"],
                    "lib/a",
                    Usage::Import
                ),
                Reason::TargetNotIndexed
            ));
        }
    })
}

#[test]
fn written_path_separators_ac_2_a_capture_backslash_changes_to_slash() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r#"{"name":"lib","exports":{"./*":"./src\\*.ts"}}"#,
        );
        assert_eq!(
            target(resolve(
                &root,
                &["app/main.ts", "packages/lib/src/x/y.ts"],
                r"lib/x\y",
                Usage::Import
            ))
            .as_deref(),
            Some("packages/lib/src/x/y.ts")
        );
    })
}

#[test]
fn written_path_separators_ac_3_relative_import_targets_use_the_package_directory() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r##"{"name":"lib","imports":{"#a":".\\src\\x.ts","#up":".\\..\\q\\secret.ts","#dd":"..\\q\\secret.ts"}}"##,
        );
        let files = [
            "packages/lib/src/use.ts",
            "packages/lib/src/x.ts",
            "packages/q/secret.ts",
        ];
        for spec in ["#a", "#up", "#dd"] {
            assert_eq!(
                target(resolve(&root, &files, spec, Usage::Import)).as_deref(),
                Some(if spec == "#a" {
                    "packages/lib/src/x.ts"
                } else {
                    "packages/q/secret.ts"
                }),
                "{spec}"
            );
        }
    })
}

#[test]
fn written_path_separators_ac_3_dot_targets_probe_a_directory_index() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r##"{"name":"lib","imports":{"#dot":".","#dotdot":".."}}"##,
        );
        root.write("packages/lib/index.ts", "export const value = 1;\n");
        root.write("packages/index.ts", "export const value = 1;\n");
        let files = [
            "packages/lib/src/use.ts",
            "packages/lib/index.ts",
            "packages/index.ts",
        ];
        assert_eq!(
            target(resolve(&root, &files, "#dot", Usage::Import)).as_deref(),
            Some("packages/lib/index.ts")
        );
        assert_eq!(
            target(resolve(&root, &files, "#dotdot", Usage::Import)).as_deref(),
            Some("packages/index.ts")
        );
    })
}

#[test]
fn written_path_separators_ac_4_main_reads_backslash_as_slash() {
    crate::test_process::run_test(None, || {
        for mode in ["bundler", "node16", "nodenext", "node10"] {
            let root = workspace(mode, r#"{"name":"lib","main":"src\\index.ts"}"#);
            assert_eq!(
                target(resolve(
                    &root,
                    &["app/main.ts", "packages/lib/src/index.ts"],
                    "lib",
                    Usage::Import
                ))
                .as_deref(),
                Some("packages/lib/src/index.ts"),
                "{mode}"
            );
        }
        let root = workspace("bundler", r#"{"name":"lib","main":"src\\index.ts"}"#);
        assert_eq!(
            target(resolve(
                &root,
                &["app/main.ts", "packages/lib/src/index.ts"],
                "../packages/lib",
                Usage::Import
            ))
            .as_deref(),
            Some("packages/lib/src/index.ts")
        );
    })
}

#[test]
fn written_path_separators_ac_3_esm_relative_import_targets_need_the_extension() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "nodenext",
            r##"{"name":"lib","type":"module","imports":{"#nx":".\\src\\x"}}"##,
        );
        assert!(unresolved(
            resolve(
                &root,
                &["packages/lib/src/use.ts", "packages/lib/src/x.ts"],
                "#nx",
                Usage::Import
            ),
            Reason::EsmExtensionRequired
        ));
        let root = workspace(
            "bundler",
            r##"{"name":"lib","imports":{"#nx":".\\src\\x"}}"##,
        );
        assert_eq!(
            target(resolve(
                &root,
                &["packages/lib/src/use.ts", "packages/lib/src/x.ts"],
                "#nx",
                Usage::Import
            ))
            .as_deref(),
            Some("packages/lib/src/x.ts")
        );
    })
}

#[test]
fn written_path_separators_ac_3_forward_and_rooted_targets_leave_no_edge() {
    crate::test_process::run_test(None, || {
        let root = workspace(
            "bundler",
            r##"{"name":"lib","imports":{"#fw":"../q/secret.ts","#r":"\\src\\x.ts"}}"##,
        );
        let files = [
            "packages/lib/src/use.ts",
            "packages/lib/src/x.ts",
            "packages/q/secret.ts",
        ];
        for spec in ["#fw", "#r"] {
            assert!(unresolved(
                resolve(&root, &files, spec, Usage::Import),
                Reason::TargetNotIndexed
            ));
        }
    })
}

fn asked(
    root: &Temp,
    files: &[&str],
    spec: &str,
    usage: fn(&Resolver, &str) -> Usage,
) -> Option<String> {
    let (alias, config) = read_ts_resolution(&root.0, files.iter().copied());
    let file_set: HashSet<&str> = files.iter().copied().collect();
    let resolver = Resolver {
        files: &file_set,
        alias: &alias,
        config: &config,
    };
    target(resolver.resolve(files[0], spec, usage(&resolver, files[0])))
}

fn conditions_root(extra: &str) -> Temp {
    let root = Temp::new();
    let options = if extra.is_empty() {
        r#""moduleResolution":"bundler""#.to_string()
    } else {
        format!(r#"{extra},"moduleResolution":"bundler""#)
    };
    root.write(
        "tsconfig.json",
        &format!(r#"{{"compilerOptions":{{{options}}}}}"#),
    );
    root.write(
        "package.json",
        r##"{"name":"probe","imports":{"#x":{"import":"./src/esm.ts","require":"./src/cjs.ts"}}}"##,
    );
    root.write("src/esm.ts", "export const value = 1;\n");
    root.write("src/cjs.ts", "export const value = 1;\n");
    root
}

#[test]
fn written_path_separators_ac_16_static_sites_follow_the_bundler_module_kind() {
    crate::test_process::run_test(None, || {
        let cases = [
            ("", "src/cjs.ts"),
            (r#""target":"es5""#, "src/cjs.ts"),
            (r#""target":"es2015""#, "src/esm.ts"),
            (r#""target":"ES2020""#, "src/esm.ts"),
            (r#""target":"es2030""#, "src/cjs.ts"),
            (r#""target":5"#, "src/cjs.ts"),
            (r#""module":"commonjs","target":"esnext""#, "src/cjs.ts"),
            (r#""module":"esnext""#, "src/esm.ts"),
            (r#""module":"amd""#, "src/esm.ts"),
            (r#""module":"node16""#, "src/esm.ts"),
            (r#""module":"preserve""#, "src/esm.ts"),
        ];
        for (extra, expected) in cases {
            let root = conditions_root(extra);
            let files = ["app/use.ts", "src/esm.ts", "src/cjs.ts"];
            assert_eq!(
                asked(&root, &files, "#x", |r, f| r.static_usage(f)).as_deref(),
                Some(expected),
                "{extra}"
            );
        }
    })
}

#[test]
fn written_path_separators_ac_16_a_file_format_overrides_the_module_kind() {
    crate::test_process::run_test(None, || {
        let root = conditions_root(r#""module":"esnext""#);
        let cts = ["app/use.cts", "src/esm.ts", "src/cjs.ts"];
        assert_eq!(
            asked(&root, &cts, "#x", |r, f| r.static_usage(f)).as_deref(),
            Some("src/cjs.ts")
        );
        let mts = ["app/use.mts", "src/esm.ts", "src/cjs.ts"];
        assert_eq!(
            asked(&root, &mts, "#x", |r, f| r.static_usage(f)).as_deref(),
            Some("src/esm.ts")
        );
    })
}

#[test]
fn written_path_separators_ac_16_an_import_call_reads_the_emit_format() {
    crate::test_process::run_test(None, || {
        let cases = [
            ("", "src/cjs.ts"),
            (r#""target":"es5""#, "src/cjs.ts"),
            (r#""target":"esnext""#, "src/esm.ts"),
            (r#""module":"commonjs""#, "src/cjs.ts"),
            (r#""module":"esnext""#, "src/esm.ts"),
            (r#""module":"amd""#, "src/cjs.ts"),
            (r#""module":"nodenext""#, "src/esm.ts"),
            (r#""module":"preserve""#, "src/esm.ts"),
            (r#""module":"node16""#, "src/esm.ts"),
        ];
        for (extra, expected) in cases {
            let root = conditions_root(extra);
            let files = ["app/use.ts", "src/esm.ts", "src/cjs.ts"];
            assert_eq!(
                asked(&root, &files, "#x", |r, f| r.dynamic_usage(f)).as_deref(),
                Some(expected),
                "{extra}"
            );
        }
        let root = conditions_root(r#""module":"esnext""#);
        let cts = ["app/use.cts", "src/esm.ts", "src/cjs.ts"];
        assert_eq!(
            asked(&root, &cts, "#x", |r, f| r.dynamic_usage(f)).as_deref(),
            Some("src/cjs.ts")
        );
        let mts = ["app/use.mts", "src/esm.ts", "src/cjs.ts"];
        let root = conditions_root(r#""module":"amd""#);
        assert_eq!(
            asked(&root, &mts, "#x", |r, f| r.dynamic_usage(f)).as_deref(),
            Some("src/esm.ts")
        );
    })
}
