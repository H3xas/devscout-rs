use super::*;

const MODES: [&str; 4] = ["bundler", "node16", "nodenext", "node10"];

fn workspace(mode: &str) -> Temp {
    let root = Temp::new();
    root.write(
        "tsconfig.json",
        &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
    );
    root.write("package.json", r#"{"workspaces":["packages/*"]}"#);
    root
}

fn answered(root: &Temp, files: &[&str], spec: &str) -> Option<String> {
    target(resolve(root, files, spec, Usage::Require))
}

fn legacy(root: &Temp, files: &[&str], from: &str, spec: &str) -> Option<String> {
    let (alias, _config) = crate::tsgraph::read_ts_resolution(&root.0, files.iter().copied());
    let file_set: HashSet<&str> = files.iter().copied().collect();
    crate::tsgraph::resolve_specifier(from, spec, &file_set, &alias)
}

#[test]
fn escaped_string_values_ac_5_a_relative_specifier_reads_a_backslash_as_slash() {
    crate::test_process::run_test(None, || {
        for mode in MODES {
            let root = workspace(mode);
            for spec in ["./k\\l", ".\\k\\l"] {
                assert_eq!(
                    answered(&root, &["app/sub/use.ts", "app/sub/k/l.ts"], spec).as_deref(),
                    Some("app/sub/k/l.ts"),
                    "{mode} {spec}"
                );
            }
            assert_eq!(
                answered(&root, &["app/sub/use.ts", "app/k/l.ts"], "..\\k\\l").as_deref(),
                Some("app/k/l.ts"),
                "{mode}"
            );
            assert_eq!(
                answered(&root, &["app/sub/use.ts", "app/k.ts"], "..\\k").as_deref(),
                Some("app/k.ts"),
                "{mode}"
            );
        }
    })
}

#[test]
fn escaped_string_values_ac_5_a_base_url_specifier_reads_a_backslash_as_slash() {
    crate::test_process::run_test(None, || {
        for mode in MODES {
            let root = workspace(mode);
            root.write(
                "tsconfig.json",
                &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}","baseUrl":"."}}}}"#),
            );
            assert_eq!(
                answered(&root, &["app/use.ts", "k/l.ts"], "k\\l").as_deref(),
                Some("k/l.ts"),
                "{mode}"
            );
        }
    })
}

#[test]
fn escaped_string_values_ac_5_a_no_exports_subpath_reads_a_backslash_as_slash() {
    crate::test_process::run_test(None, || {
        for mode in MODES {
            let root = workspace(mode);
            root.write("packages/nox/package.json", r#"{"name":"@probe/nox"}"#);
            assert_eq!(
                answered(
                    &root,
                    &["app/use.ts", "packages/nox/src/x.ts"],
                    "@probe/nox/src\\x"
                )
                .as_deref(),
                Some("packages/nox/src/x.ts"),
                "{mode}"
            );
        }
    })
}

#[test]
fn escaped_string_values_ac_5_the_esm_subpath_join_reads_a_backslash_as_slash() {
    crate::test_process::run_test(None, || {
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            root.write(
                "packages/nox/package.json",
                r#"{"name":"@probe/nox","type":"module"}"#,
            );
            let files = ["app/use.ts", "packages/nox/src/x.ts"];
            for spec in ["@probe/nox/src\\x.ts", "@probe/nox/src/x.ts"] {
                assert_eq!(
                    target(resolve(&root, &files, spec, Usage::Import)).as_deref(),
                    Some("packages/nox/src/x.ts"),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn escaped_string_values_ac_5_the_legacy_relative_join_reads_a_backslash_as_slash() {
    crate::test_process::run_test(None, || {
        let root = workspace("node10");
        for spec in ["./k\\l", ".\\k\\l"] {
            assert_eq!(
                legacy(
                    &root,
                    &["app/sub/use.ts", "app/sub/k/l.ts"],
                    "app/sub/use.ts",
                    spec
                )
                .as_deref(),
                Some("app/sub/k/l.ts"),
                "{spec}"
            );
        }
        assert_eq!(
            legacy(
                &root,
                &["app/sub/use.ts", "app/k/l.ts"],
                "app/sub/use.ts",
                "..\\k\\l"
            )
            .as_deref(),
            Some("app/k/l.ts")
        );
        assert_eq!(
            legacy(
                &root,
                &["app/sub/use.ts", "app/k.ts"],
                "app/sub/use.ts",
                "..\\k"
            )
            .as_deref(),
            Some("app/k.ts")
        );
    })
}

#[test]
fn escaped_string_values_ac_5_the_legacy_base_url_join_reads_a_backslash_as_slash() {
    crate::test_process::run_test(None, || {
        let root = Temp::new();
        root.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"node10","baseUrl":"."}}"#,
        );
        assert_eq!(
            legacy(&root, &["app/use.ts", "k/l.ts"], "app/use.ts", "k\\l").as_deref(),
            Some("k/l.ts")
        );
    })
}

#[cfg(unix)]
fn native_relative_files() -> [String; 2] {
    [
        b"app/dir-\xff\\literal/use.ts".as_slice(),
        b"app/dir-\xff\\literal/k/l.ts",
    ]
    .map(|bytes| crate::repo_path::RepoPath::from_bytes(bytes).unwrap().key())
}

// The relative lookup preserves the raw-byte Unix parent directory.
#[cfg(unix)]
#[test]
fn non_utf8_paths_ac_3_legacy_relative_specifiers_preserve_native_parent() {
    crate::test_process::run_test(None, || {
        let root = workspace("node10");
        let keys = native_relative_files();
        let files = keys.each_ref().map(String::as_str);
        for spec in [r"./k\l", r".\k\l", "./k/l"] {
            assert_eq!(
                legacy(&root, &files, &keys[0], spec),
                Some(keys[1].clone()),
                "{spec}"
            );
        }
    })
}

// The declaring file and target share a raw-byte Unix parent.
#[cfg(unix)]
#[test]
fn non_utf8_paths_ac_3_declared_relative_specifiers_preserve_native_parent() {
    crate::test_process::run_test(None, || {
        let keys = native_relative_files();
        let files = keys.each_ref().map(String::as_str);
        for mode in MODES {
            let root = workspace(mode);
            for spec in [r"./k\l", r".\k\l", "./k/l"] {
                assert_eq!(
                    answered(&root, &files, spec),
                    Some(keys[1].clone()),
                    "{mode} {spec}"
                );
            }
        }
    })
}
