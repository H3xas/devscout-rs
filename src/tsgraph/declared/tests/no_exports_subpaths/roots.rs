use super::*;

#[test]
fn no_exports_subpaths_ac_1_module_type_root_keeps_a_directory_main_marker() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
        ] {
            let root = workspace(mode);
            for spec in ["@probe/lib/../../modmark", "@probe/lib/../../modmark/"] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/modmark/index.ts"),
                    "{mode} {spec}"
                );
            }
            for spec in ["@probe/lib/../../modplain", "@probe/lib/../../modplain/"] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/modplain/entry.ts"),
                    "{mode} {spec}"
                );
            }
        }
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            for spec in ["@probe/lib/../../modmark", "@probe/lib/../../modmark/"] {
                assert!(
                    matches!(
                        resolve(&root, FILES, spec, Usage::Import),
                        Resolution::Unresolved(Reason::DirectoryImportNotAllowed)
                    ),
                    "{mode} {spec}"
                );
            }
            for spec in ["@probe/lib/../../modplain", "@probe/lib/../../modplain/"] {
                assert_eq!(
                    resolved(&root, spec, Usage::Import).as_deref(),
                    Some("packages/modplain/entry.ts"),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn no_exports_subpaths_ac_1_landed_missing_main_reads_the_member_index() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
        ] {
            let root = workspace(mode);
            for spec in [
                "@probe/lib/../../rootmissing",
                "@probe/lib/../../rootmissing/",
            ] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/rootmissing/index.ts"),
                    "{mode} {spec}"
                );
            }
        }
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            for spec in [
                "@probe/lib/../../rootmissing",
                "@probe/lib/../../rootmissing/",
            ] {
                assert!(
                    matches!(
                        resolve(&root, FILES, spec, Usage::Import),
                        Resolution::Unresolved(Reason::TargetNotIndexed)
                    ),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn no_exports_subpaths_ac_1_landed_root_keeps_a_directory_main_marker() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
        ] {
            let root = workspace(mode);
            for spec in ["@probe/lib/../../slashmain", "@probe/lib/../../slashmain/"] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/slashmain/entry/index.ts"),
                    "{mode} {spec}"
                );
            }
            for spec in [
                "@probe/lib/../../slashmainnoidx",
                "@probe/lib/../../slashmainnoidx/",
            ] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/slashmainnoidx/index.ts"),
                    "{mode} {spec}"
                );
            }
            for spec in [
                "@probe/lib/../../backslashmain",
                "@probe/lib/../../backslashmain/",
            ] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/backslashmain/entry/index.ts"),
                    "{mode} {spec}"
                );
            }
            for spec in [
                "@probe/lib/../../slashdotmain",
                "@probe/lib/../../slashdotmain/",
            ] {
                assert_eq!(
                    resolved(&root, spec, usage).as_deref(),
                    Some("packages/slashdotmain/entry.ts"),
                    "{mode} {spec}"
                );
            }
        }
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            for spec in ["@probe/lib/../../slashmain", "@probe/lib/../../slashmain/"] {
                assert_eq!(
                    resolved(&root, spec, Usage::Import).as_deref(),
                    Some("packages/slashmain/entry/index.ts"),
                    "{mode} {spec}"
                );
            }
            for spec in [
                "@probe/lib/../../slashmainnoidx",
                "@probe/lib/../../slashmainnoidx/",
            ] {
                assert!(
                    matches!(
                        resolve(&root, FILES, spec, Usage::Import),
                        Resolution::Unresolved(Reason::TargetNotIndexed)
                    ),
                    "{mode} {spec}"
                );
            }
            for spec in [
                "@probe/lib/../../backslashmain",
                "@probe/lib/../../backslashmain/",
            ] {
                assert_eq!(
                    resolved(&root, spec, Usage::Import).as_deref(),
                    Some("packages/backslashmain/entry/index.ts"),
                    "{mode} {spec}"
                );
            }
            for spec in [
                "@probe/lib/../../slashdotmain",
                "@probe/lib/../../slashdotmain/",
            ] {
                assert_eq!(
                    resolved(&root, spec, Usage::Import).as_deref(),
                    Some("packages/slashdotmain/entry.ts"),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn no_exports_subpaths_ac_1_landed_root_reads_the_entry_directory_index() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
        ] {
            let root = workspace(mode);
            for (member, target) in [
                ("rootnested", "packages/rootnested/entry/index.ts"),
                ("rootnesteddecl", "packages/rootnesteddecl/entry/index.ts"),
                ("rootnestedco", "packages/rootnestedco/index.ts"),
                ("rootnesteddir", "packages/rootnesteddir/index.ts"),
            ] {
                for spec in [
                    format!("@probe/lib/../../{member}"),
                    format!("@probe/lib/../../{member}/"),
                ] {
                    assert_eq!(
                        resolved(&root, &spec, usage).as_deref(),
                        Some(target),
                        "{mode} {spec}"
                    );
                }
            }
        }
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            for (member, target) in [
                ("rootnested", "packages/rootnested/entry/index.ts"),
                ("rootnesteddecl", "packages/rootnesteddecl/entry/index.ts"),
            ] {
                for spec in [
                    format!("@probe/lib/../../{member}"),
                    format!("@probe/lib/../../{member}/"),
                ] {
                    assert_eq!(
                        resolved(&root, &spec, Usage::Import).as_deref(),
                        Some(target),
                        "{mode} {spec}"
                    );
                }
            }
            for spec in [
                "@probe/lib/../../rootnestedco",
                "@probe/lib/../../rootnestedco/",
            ] {
                assert!(
                    matches!(
                        resolve(&root, FILES, spec, Usage::Import),
                        Resolution::Unresolved(Reason::TargetNotIndexed)
                    ),
                    "{mode} {spec}"
                );
            }
        }
    })
}

#[test]
fn no_exports_subpaths_ac_1_landed_root_without_main_has_no_esm_index() {
    crate::test_process::run_test(None, || {
        for (mode, usage) in [
            ("bundler", Usage::Import),
            ("node10", Usage::Import),
            ("node16", Usage::Require),
        ] {
            let root = workspace(mode);
            assert_eq!(
                resolved(&root, "@probe/lib/../../plain/", usage).as_deref(),
                Some("packages/plain/index.ts"),
                "{mode}"
            );
        }
        for mode in ["node16", "nodenext"] {
            let root = workspace(mode);
            assert!(
                matches!(
                    resolve(&root, FILES, "@probe/lib/../../plain/", Usage::Import),
                    Resolution::Unresolved(Reason::TargetNotIndexed)
                ),
                "{mode}"
            );
        }
    })
}
