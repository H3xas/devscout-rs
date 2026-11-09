use super::*;

#[test]
fn no_exports_subpaths_ac_1_landed_directory_follows_a_nested_main() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
        ] {
            let root = workspace(mode);
            assert_eq!(
                resolved(&root, "@probe/lib/../q/deep/", usage).as_deref(),
                Some("packages/q/deep/entry/index.ts"),
                "{mode}"
            );
        }
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            assert_eq!(
                resolved(&root, "@probe/lib/../q/deep/", Usage::Import).as_deref(),
                Some("packages/q/deep/entry/index.ts"),
                "{mode}"
            );
        }
    })
}

#[test]
fn no_exports_subpaths_ac_2_module_type_nested_keeps_a_directory_main_marker() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
        ] {
            let root = workspace(mode);
            for spec in ["@probe/lib/../q/modmark", "@probe/lib/../q/modmark/"] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/q/modmark/index.ts"),
                    "{mode} {spec}"
                );
            }
            for spec in ["@probe/lib/../q/modplain", "@probe/lib/../q/modplain/"] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/q/modplain/entry.ts"),
                    "{mode} {spec}"
                );
            }
        }
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            for spec in ["@probe/lib/../q/modmark", "@probe/lib/../q/modmark/"] {
                assert!(
                    matches!(
                        resolve(&root, FILES, spec, Usage::Import),
                        Resolution::Unresolved(Reason::DirectoryImportNotAllowed)
                    ),
                    "{mode} {spec}"
                );
            }
            for spec in ["@probe/lib/../q/modplain", "@probe/lib/../q/modplain/"] {
                assert_eq!(
                    resolved(&root, spec, Usage::Import).as_deref(),
                    Some("packages/q/modplain/entry.ts"),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn no_exports_subpaths_ac_2_nested_directory_keeps_a_directory_main_marker() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
        ] {
            let root = workspace(mode);
            for spec in ["@probe/lib/../q/declmark", "@probe/lib/../q/declmark/"] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/q/declmark/entry/index.ts"),
                    "{mode} {spec}"
                );
            }
            for spec in [
                "@probe/lib/../q/declmarknoidx",
                "@probe/lib/../q/declmarknoidx/",
            ] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/q/declmarknoidx/index.ts"),
                    "{mode} {spec}"
                );
            }
        }
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            for spec in ["@probe/lib/../q/declmark", "@probe/lib/../q/declmark/"] {
                assert_eq!(
                    resolved(&root, spec, Usage::Import).as_deref(),
                    Some("packages/q/declmark/entry/index.ts"),
                    "{mode} {spec}"
                );
            }
            for spec in [
                "@probe/lib/../q/declmarknoidx",
                "@probe/lib/../q/declmarknoidx/",
            ] {
                assert!(
                    matches!(
                        resolve(&root, FILES, spec, Usage::Import),
                        Resolution::Unresolved(Reason::DirectoryImportNotAllowed)
                    ),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn no_exports_subpaths_ac_1_landed_declaration_main_gives_no_edge() {
    crate::test_process::run_test(None, || {
        for (mode, usage, reason) in [
            ("bundler", Usage::Import, Reason::DeclarationOnlyTarget),
            ("node10", Usage::Import, Reason::DeclarationOnlyTarget),
            ("node16", Usage::Require, Reason::DeclarationOnlyTarget),
            ("node16", Usage::Import, Reason::DirectoryImportNotAllowed),
            ("nodenext", Usage::Import, Reason::DirectoryImportNotAllowed),
        ] {
            let root = workspace(mode);
            assert!(
                matches!(
                    resolve(&root, FILES, "@probe/lib/../q/decl/", usage),
                    Resolution::Unresolved(found) if found == reason
                ),
                "{mode} {reason:?}"
            );
        }
    })
}

#[test]
fn no_exports_subpaths_ac_1_landed_missing_declaration_main_reads_the_index() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
        ] {
            let root = workspace(mode);
            for spec in [
                "@probe/lib/../q/declmissing/",
                "@probe/lib/../q/declmissing",
            ] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/q/declmissing/index.ts"),
                    "{mode} {spec}"
                );
            }
        }
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            for spec in [
                "@probe/lib/../q/declmissing/",
                "@probe/lib/../q/declmissing",
            ] {
                assert!(
                    matches!(
                        resolve(&root, FILES, spec, Usage::Import),
                        Resolution::Unresolved(Reason::DirectoryImportNotAllowed)
                    ),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn no_exports_subpaths_ac_1_landed_path_reads_a_directory() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
        ] {
            let root = workspace(mode);
            assert_eq!(
                resolved(&root, "@probe/lib/../q/deep", usage).as_deref(),
                Some("packages/q/deep/entry/index.ts"),
                "{mode}"
            );
            assert_eq!(
                resolved(&root, "@probe/lib/../../plain", usage).as_deref(),
                Some("packages/plain/index.ts"),
                "{mode}"
            );
            assert!(
                matches!(
                    resolve(&root, FILES, "@probe/lib/../q/decl", usage),
                    Resolution::Unresolved(Reason::DeclarationOnlyTarget)
                ),
                "{mode}"
            );
        }
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            assert_eq!(
                resolved(&root, "@probe/lib/../q/deep", Usage::Import).as_deref(),
                Some("packages/q/deep/entry/index.ts"),
                "{mode}"
            );
            assert!(
                matches!(
                    resolve(&root, FILES, "@probe/lib/../q/decl", Usage::Import),
                    Resolution::Unresolved(Reason::DirectoryImportNotAllowed)
                ),
                "{mode}"
            );
            assert!(
                matches!(
                    resolve(&root, FILES, "@probe/lib/../../plain", Usage::Import),
                    Resolution::Unresolved(Reason::TargetNotIndexed)
                ),
                "{mode}"
            );
        }
    })
}
