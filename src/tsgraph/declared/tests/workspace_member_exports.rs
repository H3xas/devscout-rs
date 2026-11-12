use super::*;
use std::path::Path;

const EXPECTED: &str =
    include_str!("../../../../fixtures/module-resolution-member-exports/expected.tsv");

fn source_files(root: &Path, dir: &Path, files: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            source_files(root, &path, files);
        } else if path.extension().is_some_and(|extension| extension == "ts") {
            files.push(
                path.strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned(),
            );
        }
    }
}

fn check_rows(select: impl Fn(&str) -> bool) -> usize {
    let mut checked = 0;
    for row in EXPECTED.lines().skip(1) {
        let parts: Vec<_> = row.split('\t').collect();
        let [case, from, _, spec, expected] = parts[..] else {
            panic!("invalid row: {row}");
        };
        if !select(case) {
            continue;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/module-resolution-member-exports")
            .join(case);
        let mut files = Vec::new();
        source_files(&root, &root, &mut files);
        let (alias, config) = read_ts_resolution(&root, files.iter().map(String::as_str));
        let file_set = files.iter().map(String::as_str).collect();
        let resolver = Resolver {
            files: &file_set,
            alias: &alias,
            config: &config,
        };
        let usage = resolver.static_usage(from);
        let answer = resolver.resolve(from, spec, usage);
        match answer {
            Resolution::LegacyExternal => panic!("legacy fallback: {row}"),
            Resolution::Resolved(target) => assert_eq!(target, expected, "{row}"),
            Resolution::Unresolved(reason) => {
                assert_eq!(format!("unresolved:{}", reason.as_str()), expected, "{row}");
            }
        }
        checked += 1;
    }
    checked
}

#[test]
fn workspace_member_exports_ac_1_recorded_rooted_remainders() {
    crate::test_process::run_test(None, || {
        assert_eq!(check_rows(|case| case.starts_with("rooted-")), 9);
        for name in ["@probe/lib", "lib"] {
            for mode in ["bundler", "node16", "nodenext"] {
                let root = segments_workspace(
                    mode,
                    &format!(r#"{{"name":"{name}","exports":{{"./*":"./src/*.ts"}}}}"#),
                );
                let files = ["app/main.ts", "packages/lib/src/x.ts", "packages/lib/x.ts"];
                for rest in ["/x", "//../x"] {
                    for (usage_name, usage) in
                        [("import", Usage::Import), ("require", Usage::Require)]
                    {
                        assert!(
                            matches!(
                                resolve(&root, &files, &format!("{name}/{rest}"), usage),
                                Resolution::Unresolved(Reason::ExportsSubpathNotMatched)
                            ),
                            "{name}/{rest} {mode} {usage_name}"
                        );
                    }
                }
            }
        }
    })
}

#[test]
fn workspace_member_exports_ac_2_roots_and_backslashes() {
    crate::test_process::run_test(None, || {
        assert_eq!(check_rows(|case| case.contains("exports-backslash")), 42);
        for name in ["@probe/lib", "lib"] {
            for mode in ["bundler", "node16", "nodenext"] {
                let root = segments_workspace(
                    mode,
                    &format!(
                        r#"{{"name":"{name}","exports":{{".":"./src/index.ts","./*":"./src/*.ts"}}}}"#
                    ),
                );
                let files = [
                    "app/main.ts",
                    "packages/lib/src/index.ts",
                    "packages/lib/src/x.ts",
                    "packages/lib/src/a/b.ts",
                    "packages/lib/x.ts",
                ];
                for (rest, expected) in [
                    ("", Some("packages/lib/src/index.ts")),
                    ("x", Some("packages/lib/src/x.ts")),
                    (r"\x", None),
                    (r"a\b", Some("packages/lib/src/a/b.ts")),
                    ("a///../x", None),
                    ("a//../x", None),
                ] {
                    for (usage_name, usage) in
                        [("import", Usage::Import), ("require", Usage::Require)]
                    {
                        assert_eq!(
                            target(resolve(&root, &files, &format!("{name}/{rest}"), usage))
                                .as_deref(),
                            expected,
                            "{name}/{rest} {mode} {usage_name}"
                        );
                    }
                }
            }
        }
    })
}

#[test]
fn workspace_member_exports_ac_3_self_imports_and_captures() {
    crate::test_process::run_test(None, || {
        assert_eq!(
            check_rows(|case| case.starts_with("workspace-capture")
                || case.starts_with("self-")
                || case.starts_with("imports-capture")),
            18
        );
        for name in ["@probe/lib", "lib"] {
            for mode in ["bundler", "node16", "nodenext"] {
                let root = segments_workspace(
                    mode,
                    &format!(r#"{{"name":"{name}","exports":{{"./a/*":"./src/*.ts"}}}}"#),
                );
                let files = ["app/main.ts", "packages/lib/src/x.ts", "packages/lib/x.ts"];
                for (rest, expected) in [("a///../x", Some("packages/lib/x.ts")), ("a//../x", None)]
                {
                    for (usage_name, usage) in
                        [("import", Usage::Import), ("require", Usage::Require)]
                    {
                        assert_eq!(
                            target(resolve(&root, &files, &format!("{name}/{rest}"), usage))
                                .as_deref(),
                            expected,
                            "{name}/{rest} {mode} {usage_name}"
                        );
                    }
                }
            }
        }
    })
}

#[test]
fn workspace_member_exports_ac_4_no_exports_and_node10_controls() {
    crate::test_process::run_test(None, || {
        assert_eq!(
            check_rows(|case| case.contains("no-exports") || case.ends_with("-node10")),
            56
        );
    })
}
