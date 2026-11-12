use super::*;

fn with_unsupported_exact_entry(mode: &str, check: impl FnOnce(Resolver<'_>)) {
    let root = Temp::new();
    root.write(
        "tsconfig.json",
        &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
    );
    root.write(
        "package.json",
        r#"{"name":"self","type":"module","exports":"./pkg/x.json"}"#,
    );
    let files = ["pkg/use.ts", "pkg/x.json"];
    let (alias, config) = read_ts_resolution(&root.0, files.iter().copied());
    let file_set = files.into_iter().collect();
    check(Resolver {
        files: &file_set,
        alias: &alias,
        config: &config,
    });
}

#[test]
fn unsupported_exact_name_ac_1_walk_rejects_unsupported_entry() {
    crate::test_process::run_test(None, || {
        with_unsupported_exact_entry("bundler", |resolver| {
            let answer = resolver.resolve("pkg/use.ts", "self", Usage::Import);
            assert!(matches!(
                &answer,
                Resolution::Unresolved(Reason::TargetNotIndexed)
            ));
            assert_eq!(target(answer), None);
        });
    })
}

#[test]
fn unsupported_exact_name_ac_2_strict_probe_rejects_unsupported_entry() {
    crate::test_process::run_test(None, || {
        with_unsupported_exact_entry("node16", |resolver| {
            assert_eq!(resolver.probe_file("pkg/x.json", true, Rows::Stem), None);
            let answer = resolver.resolve("pkg/use.ts", "./x.json", Usage::Import);
            assert!(matches!(
                &answer,
                Resolution::Unresolved(Reason::TargetNotIndexed)
            ));
            assert_eq!(target(answer), None);
            let files = HashSet::from(["pkg/x.json", "pkg/x.json.ts"]);
            let resolver = Resolver {
                files: &files,
                ..resolver
            };
            assert_eq!(resolver.probe_file("pkg/x.json", true, Rows::Stem), None);
        });
    })
}

#[test]
fn unsupported_exact_name_ac_3_fallback_probe_rejects_unsupported_entry() {
    crate::test_process::run_test(None, || {
        with_unsupported_exact_entry("bundler", |resolver| {
            assert_eq!(resolver.probe_file("pkg/x.json", false, Rows::Stem), None);
            let answer = resolver.resolve("pkg/use.ts", "./x.json", Usage::Import);
            assert!(matches!(
                &answer,
                Resolution::Unresolved(Reason::TargetNotIndexed)
            ));
            assert_eq!(target(answer), None);
        });
    })
}
