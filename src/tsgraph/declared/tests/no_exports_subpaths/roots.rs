use super::*;

#[test]
fn no_exports_subpaths_ac_1_landed_missing_main_reads_the_member_index() {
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
}

#[test]
fn no_exports_subpaths_ac_1_landed_root_reads_the_entry_directory_index() {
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
}

#[test]
fn no_exports_subpaths_ac_1_landed_root_without_main_has_no_esm_index() {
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
}
