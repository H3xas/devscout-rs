use super::*;
use crate::tsgraph::disclosure::REASONS;
use crate::tsgraph::package_path::{landing, Landing};
use std::fs;
use std::path::{Path, PathBuf};

const FILES: &[&str] = &[
    "src/use.ts",
    "secret.ts",
    "packages/lib/package.json",
    "packages/lib/x.ts",
    "packages/q/package.json",
    "packages/q/main.ts",
    "packages/q/secret.ts",
    "packages/q/sub.ts",
    "packages/q/sub/index.ts",
    "packages/q/deep/package.json",
    "packages/q/deep/entry/index.ts",
    "packages/q/deep/index.ts",
    "packages/q/decl/package.json",
    "packages/q/decl/only.d.ts",
    "packages/q/decl/index.ts",
    "packages/q/declmissing/package.json",
    "packages/q/declmissing/index.ts",
    "packages/rootmissing/package.json",
    "packages/rootmissing/index.ts",
    "packages/rootnested/package.json",
    "packages/rootnested/index.ts",
    "packages/rootnested/entry/package.json",
    "packages/rootnested/entry/index.ts",
    "packages/rootnested/entry/second.ts",
    "packages/rootnestedco/package.json",
    "packages/rootnestedco/index.ts",
    "packages/rootnestedco/entry/package.json",
    "packages/rootnestedco/entry/second.ts",
    "packages/rootnesteddecl/package.json",
    "packages/rootnesteddecl/index.ts",
    "packages/rootnesteddecl/entry/package.json",
    "packages/rootnesteddecl/entry/index.ts",
    "packages/rootnesteddecl/entry/only.d.ts",
    "packages/rootnesteddir/package.json",
    "packages/rootnesteddir/index.ts",
    "packages/rootnesteddir/entry/sub/index.ts",
    "packages/qx/package.json",
    "packages/qx/hidden.ts",
    "packages/odd-dir/package.json",
    "packages/odd-dir/z.ts",
    "packages/plain/package.json",
    "packages/plain/p.ts",
    "packages/plain/index.ts",
];

fn workspace(mode: &str) -> Temp {
    let root = Temp::new();
    root.write(
        "tsconfig.json",
        &format!(r#"{{"compilerOptions":{{"moduleResolution":"{mode}"}}}}"#),
    );
    root.write("package.json", r#"{"workspaces":["packages/*"]}"#);
    root.write("packages/lib/package.json", r#"{"name":"@probe/lib"}"#);
    root.write("packages/lib/x.ts", "");
    root.write(
        "packages/q/package.json",
        r#"{"name":"@probe/q","main":"./main.ts"}"#,
    );
    root.write("packages/q/main.ts", "");
    root.write("packages/q/secret.ts", "");
    root.write("packages/q/sub.ts", "");
    root.write("packages/q/sub/index.ts", "");
    root.write("packages/q/deep/package.json", r#"{"main":"./entry"}"#);
    root.write("packages/q/deep/entry/index.ts", "");
    root.write("packages/q/deep/index.ts", "");
    root.write("packages/q/decl/package.json", r#"{"main":"./only.d.ts"}"#);
    root.write("packages/q/decl/only.d.ts", "");
    root.write("packages/q/decl/index.ts", "");
    root.write(
        "packages/q/declmissing/package.json",
        r#"{"main":"./absent.d.ts"}"#,
    );
    root.write("packages/q/declmissing/index.ts", "");
    root.write(
        "packages/rootmissing/package.json",
        r#"{"name":"rootmissing","main":"./absent"}"#,
    );
    root.write("packages/rootmissing/index.ts", "");
    root.write(
        "packages/rootnested/package.json",
        r#"{"name":"rootnested","main":"./entry"}"#,
    );
    root.write("packages/rootnested/index.ts", "");
    root.write(
        "packages/rootnested/entry/package.json",
        r#"{"main":"./second"}"#,
    );
    root.write("packages/rootnested/entry/index.ts", "");
    root.write("packages/rootnested/entry/second.ts", "");
    root.write(
        "packages/rootnestedco/package.json",
        r#"{"name":"rootnestedco","main":"./entry"}"#,
    );
    root.write("packages/rootnestedco/index.ts", "");
    root.write(
        "packages/rootnestedco/entry/package.json",
        r#"{"main":"./second"}"#,
    );
    root.write("packages/rootnestedco/entry/second.ts", "");
    root.write(
        "packages/rootnesteddecl/package.json",
        r#"{"name":"rootnesteddecl","main":"./entry"}"#,
    );
    root.write("packages/rootnesteddecl/index.ts", "");
    root.write(
        "packages/rootnesteddecl/entry/package.json",
        r#"{"main":"./only.d.ts"}"#,
    );
    root.write("packages/rootnesteddecl/entry/index.ts", "");
    root.write("packages/rootnesteddecl/entry/only.d.ts", "");
    root.write(
        "packages/rootnesteddir/package.json",
        r#"{"name":"rootnesteddir","main":"./entry"}"#,
    );
    root.write("packages/rootnesteddir/index.ts", "");
    root.write("packages/rootnesteddir/entry/sub/index.ts", "");
    root.write(
        "packages/qx/package.json",
        r#"{"name":"@probe/qx","exports":{".":"./hidden.ts"}}"#,
    );
    root.write("packages/qx/hidden.ts", "");
    root.write("packages/odd-dir/package.json", r#"{"name":"@probe/odd"}"#);
    root.write("packages/odd-dir/z.ts", "");
    root.write("packages/plain/package.json", r#"{"name":"plain"}"#);
    root.write("packages/plain/p.ts", "");
    root.write("packages/plain/index.ts", "");
    root.write("secret.ts", "");
    root
}

fn resolved(root: &Temp, spec: &str, usage: Usage) -> Option<String> {
    target(resolve(root, FILES, spec, usage))
}

#[test]
fn no_exports_subpaths_ac_1_landing_reads_the_path_under_node_modules() {
    let named = |name: &str, rest: &str, _dir_mark: bool| match landing(name, rest) {
        Landing::Named {
            name: found,
            rest: found_rest,
            dir_mark: found_mark,
        } => (found, found_rest, found_mark),
        _ => panic!("{name} {rest}: not a landing"),
    };
    assert!(matches!(landing("@probe/lib", "x"), Landing::Written));
    assert!(matches!(landing("@probe/lib", "."), Landing::Written));
    assert_eq!(
        named("@probe/lib", "../q/secret", false),
        ("@probe/q".into(), "secret".into(), false)
    );
    assert_eq!(
        named("@probe/lib", "../q/", true),
        ("@probe/q".into(), String::new(), true)
    );
    assert_eq!(
        named("@probe/lib", ".\\..\\q\\secret", false),
        ("@probe/q".into(), "secret".into(), false)
    );
    assert_eq!(
        named("@probe/lib", "../q/.", false),
        ("@probe/q".into(), String::new(), false)
    );
    assert_eq!(
        named("plain", "..", false),
        (String::new(), String::new(), false)
    );
    assert_eq!(
        named("@probe/lib", "..", false),
        ("@probe".into(), String::new(), false)
    );
    assert!(matches!(landing("@probe/lib", "../../.."), Landing::Above));
}

#[test]
fn no_exports_subpaths_ac_1_same_and_another_member() {
    let root = workspace("bundler");
    assert_eq!(
        resolved(&root, "@probe/lib/../lib/x", Usage::Import).as_deref(),
        Some("packages/lib/x.ts")
    );
    assert_eq!(
        resolved(&root, "@probe/lib/src/../x", Usage::Import).as_deref(),
        Some("packages/lib/x.ts")
    );
    assert_eq!(
        resolved(&root, "@probe/lib/../q/secret", Usage::Import).as_deref(),
        Some("packages/q/secret.ts")
    );
    assert_eq!(
        resolved(&root, "@probe/lib/../odd/z", Usage::Import).as_deref(),
        Some("packages/odd-dir/z.ts")
    );
    assert_eq!(
        resolved(&root, "@probe/odd/../lib/x", Usage::Import).as_deref(),
        Some("packages/lib/x.ts")
    );
}

#[test]
fn no_exports_subpaths_ac_1_no_member_and_empty_name() {
    let root = workspace("bundler");
    for spec in [
        "@probe/lib/../../secret",
        "plain/../secret",
        "@probe/lib/..",
        "plain/..",
    ] {
        assert!(
            matches!(
                resolve(&root, FILES, spec, Usage::Import),
                Resolution::Unresolved(Reason::BarePackageOutsideWorkspace)
            ),
            "{spec}"
        );
    }
}

#[test]
fn no_exports_subpaths_ac_1_climb_above_node_modules() {
    let root = workspace("bundler");
    for spec in [
        "@probe/lib/../../../secret",
        "@probe/lib/../../../../secret",
    ] {
        assert!(
            matches!(
                resolve(&root, FILES, spec, Usage::Import),
                Resolution::Unresolved(Reason::SubpathAboveNodeModules)
            ),
            "{spec}"
        );
    }
}

#[test]
fn no_exports_subpaths_ac_1_backslash_dot_and_empty_segments() {
    let root = workspace("bundler");
    for spec in [
        "@probe/lib/..\\q\\secret",
        "@probe/lib/./../q/secret",
        "@probe/lib//../q/secret",
    ] {
        assert_eq!(
            resolved(&root, spec, Usage::Import).as_deref(),
            Some("packages/q/secret.ts"),
            "{spec}"
        );
    }
    assert_eq!(
        resolved(&root, "@probe/lib/sub\\..\\x", Usage::Import).as_deref(),
        Some("packages/lib/x.ts")
    );
}

#[test]
fn no_exports_subpaths_ac_1_landed_trailing_separator_reads_a_directory() {
    let root = workspace("bundler");
    for spec in ["@probe/lib/../q/sub/", "@probe/lib/../q/sub\\"] {
        assert_eq!(
            resolved(&root, spec, Usage::Import).as_deref(),
            Some("packages/q/sub/index.ts"),
            "{spec}"
        );
    }
    assert_eq!(
        resolved(&root, "@probe/lib/../q/sub", Usage::Import).as_deref(),
        Some("packages/q/sub.ts")
    );
    assert_eq!(
        resolved(&root, "@probe/lib/../q/sub/x/..", Usage::Import).as_deref(),
        Some("packages/q/sub.ts")
    );
}

#[test]
fn no_exports_subpaths_ac_1_landed_empty_rest_is_the_root_lookup() {
    let root = workspace("bundler");
    for spec in ["@probe/lib/../q", "@probe/lib/../q/", "@probe/lib/../q/."] {
        assert_eq!(
            resolved(&root, spec, Usage::Import).as_deref(),
            Some("packages/q/main.ts"),
            "{spec}"
        );
    }
}

#[test]
fn no_exports_subpaths_ac_1_landed_directory_follows_a_nested_main() {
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
}

#[test]
fn no_exports_subpaths_ac_1_landed_declaration_main_gives_no_edge() {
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
}

#[test]
fn no_exports_subpaths_ac_1_landed_missing_declaration_main_reads_the_index() {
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
}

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

#[test]
fn no_exports_subpaths_ac_1_landed_path_reads_a_directory() {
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
}

#[test]
fn no_exports_subpaths_ac_1_written_subpath_keeps_todays_lookup() {
    let root = workspace("bundler");
    assert_eq!(
        resolved(&root, "@probe/q/sub/", Usage::Import).as_deref(),
        Some("packages/q/sub.ts")
    );
    assert_eq!(
        resolved(&root, "@probe/q/sub/.", Usage::Import).as_deref(),
        Some("packages/q/sub.ts")
    );
}

#[test]
fn no_exports_subpaths_ac_1_landed_member_exports_map_is_not_read() {
    let root = workspace("bundler");
    assert_eq!(
        resolved(&root, "@probe/lib/../qx/hidden", Usage::Import).as_deref(),
        Some("packages/qx/hidden.ts")
    );
}

#[test]
fn no_exports_subpaths_ac_1_duplicate_landing_name_is_ambiguous() {
    let root = workspace("bundler");
    root.write("packages/dup-a/package.json", r#"{"name":"@probe/dup"}"#);
    root.write("packages/dup-a/d.ts", "");
    root.write("packages/dup-b/package.json", r#"{"name":"@probe/dup"}"#);
    root.write("packages/dup-b/d.ts", "");
    let files = [
        "src/use.ts",
        "packages/lib/package.json",
        "packages/lib/x.ts",
        "packages/dup-a/package.json",
        "packages/dup-a/d.ts",
        "packages/dup-b/package.json",
        "packages/dup-b/d.ts",
    ];
    assert!(matches!(
        resolve(&root, &files, "@probe/lib/../dup/d", Usage::Import),
        Resolution::Unresolved(Reason::AmbiguousWorkspaceName)
    ));
}

#[test]
fn no_exports_subpaths_ac_2_each_subpath_join_takes_the_rule() {
    for (mode, usage) in [
        ("bundler", Usage::Import),
        ("bundler", Usage::Require),
        ("node10", Usage::Import),
        ("node16", Usage::Require),
    ] {
        let root = workspace(mode);
        assert_eq!(
            resolved(&root, "@probe/lib/../q/secret", usage).as_deref(),
            Some("packages/q/secret.ts"),
            "{mode}"
        );
        assert_eq!(
            resolved(&root, "@probe/lib/../q", usage).as_deref(),
            Some("packages/q/main.ts"),
            "{mode}"
        );
    }
}

#[test]
fn no_exports_subpaths_ac_2_node10_reads_no_map_of_a_landed_member() {
    let root = workspace("node10");
    assert_eq!(
        resolved(&root, "@probe/qx/..\\q\\secret", Usage::Import).as_deref(),
        Some("packages/q/secret.ts")
    );
}

#[test]
fn no_exports_subpaths_ac_2_esm_usage_keeps_the_extension_rules() {
    for mode in ["node16", "nodenext"] {
        let root = workspace(mode);
        assert_eq!(
            resolved(&root, "@probe/lib/../q/secret.js", Usage::Import).as_deref(),
            Some("packages/q/secret.ts"),
            "{mode}"
        );
        assert!(matches!(
            resolve(&root, FILES, "@probe/lib/../q/secret", Usage::Import),
            Resolution::Unresolved(Reason::EsmExtensionRequired)
        ));
        assert_eq!(
            resolved(&root, "@probe/lib/../q", Usage::Import).as_deref(),
            Some("packages/q/main.ts"),
            "{mode}"
        );
        assert_eq!(
            resolved(&root, "@probe/lib/../q/", Usage::Import).as_deref(),
            Some("packages/q/main.ts"),
            "{mode}"
        );
    }
}

#[test]
fn no_exports_subpaths_ac_2_landed_member_out_dir_maps_to_source() {
    let root = workspace("bundler");
    root.write(
        "packages/q/tsconfig.json",
        r#"{"compilerOptions":{"outDir":"dist","rootDir":"src"}}"#,
    );
    root.write("packages/q/src/secret.ts", "");
    let files = [
        "src/use.ts",
        "packages/lib/package.json",
        "packages/lib/x.ts",
        "packages/q/package.json",
        "packages/q/main.ts",
        "packages/q/tsconfig.json",
        "packages/q/src/secret.ts",
    ];
    assert_eq!(
        target(resolve(
            &root,
            &files,
            "@probe/lib/../q/dist/secret.js",
            Usage::Import
        ))
        .as_deref(),
        Some("packages/q/src/secret.ts")
    );
}

#[test]
fn no_exports_subpaths_ac_2_trailing_separator_directory_in_each_usage() {
    for (mode, usage) in [
        ("bundler", Usage::Import),
        ("node10", Usage::Import),
        ("node16", Usage::Require),
    ] {
        let root = workspace(mode);
        assert_eq!(
            resolved(&root, "@probe/lib/../q/sub/", usage).as_deref(),
            Some("packages/q/sub/index.ts"),
            "{mode}"
        );
    }
    for mode in ["node16", "nodenext"] {
        let root = workspace(mode);
        assert_eq!(
            resolved(&root, "@probe/lib/../q/sub/index.js", Usage::Import).as_deref(),
            Some("packages/q/sub/index.ts"),
            "{mode}"
        );
    }
}

#[test]
fn no_exports_subpaths_ac_4_the_reason_token_keeps_its_place() {
    assert_eq!(
        Reason::SubpathAboveNodeModules.as_str(),
        "subpath-above-node-modules"
    );
    let tokens: Vec<&str> = REASONS.iter().map(|reason| reason.as_str()).collect();
    assert_eq!(
        tokens,
        vec![
            "bare-package-outside-workspace",
            "esm-extension-required",
            "directory-import-not-allowed",
            "exports-subpath-not-matched",
            "imports-specifier-not-matched",
            "no-matching-condition",
            "build-output-without-source-mapping",
            "declaration-only-target",
            "target-not-indexed",
            "ambiguous-workspace-name",
            "configuration-refused",
            "subpath-above-node-modules",
        ]
    );
}

#[test]
fn no_exports_subpaths_ac_4_each_reason_has_a_docs_row() {
    let docs = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/reference/typescript-modules.md"
    ))
    .unwrap();
    for reason in REASONS {
        let row = format!("| `{}` |", reason.as_str());
        assert!(docs.contains(&row), "missing docs row: {row}");
    }
}

#[test]
fn no_exports_subpaths_ac_5_the_landing_uses_the_same_nearest_workspace() {
    let root = workspace("bundler");
    root.write("nested/package.json", r#"{"workspaces":["members/*"]}"#);
    root.write("nested/members/inner/package.json", r#"{"name":"inner"}"#);
    root.write("nested/members/inner/i.ts", "");
    root.write("nested/src/use.ts", "");
    let files = [
        "nested/src/use.ts",
        "nested/package.json",
        "nested/members/inner/package.json",
        "nested/members/inner/i.ts",
        "package.json",
        "packages/lib/package.json",
        "packages/lib/x.ts",
        "packages/q/package.json",
        "packages/q/main.ts",
    ];
    assert_eq!(
        resolved(&root, "@probe/lib/../q/main", Usage::Import).as_deref(),
        Some("packages/q/main.ts")
    );
    assert!(matches!(
        resolve(&root, &files, "inner/../q/main", Usage::Import),
        Resolution::Unresolved(Reason::BarePackageOutsideWorkspace)
    ));
}

#[test]
fn no_exports_subpaths_ac_5_a_landed_member_without_package_facts_is_refused() {
    let root = workspace("bundler");
    root.write(
        "packages/broken/package.json",
        r#"{"name":"@probe/broken","exports":}"#,
    );
    let files = [
        "src/use.ts",
        "packages/lib/package.json",
        "packages/lib/x.ts",
        "packages/broken/package.json",
    ];
    assert!(matches!(
        resolve(&root, &files, "@probe/lib/../broken/y", Usage::Import),
        Resolution::Unresolved(Reason::BarePackageOutsideWorkspace)
            | Resolution::Unresolved(Reason::ConfigurationRefused)
    ));
}

fn fixture_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/module-resolution-no-exports")
}

fn indexed_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if !["node_modules", ".git", ".scout"].contains(&name.as_str()) {
                indexed_files(root, &path, out);
            }
            continue;
        }
        let indexed = [".ts", ".tsx", ".js", ".jsx", ".mts", ".cts", ".mjs", ".cjs"]
            .iter()
            .any(|extension| name.ends_with(extension));
        let declaration = [".d.ts", ".d.mts", ".d.cts"]
            .iter()
            .any(|suffix| name.ends_with(suffix));
        if indexed && !declaration {
            out.push(
                path.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
}

fn resolve_in_case(case: &str, from: &str, spec: &str) -> Resolution {
    let root = fixture_root().join(case);
    let mut files = Vec::new();
    indexed_files(&root, &root, &mut files);
    files.sort();
    let (alias, config) =
        crate::tsgraph::read_ts_resolution(&root, files.iter().map(String::as_str));
    let set: HashSet<&str> = files.iter().map(String::as_str).collect();
    let resolver = Resolver {
        files: &set,
        alias: &alias,
        config: &config,
    };
    resolver.resolve(from, spec, resolver.static_usage(from))
}

fn describe(result: &Resolution) -> String {
    match result {
        Resolution::Resolved(target) => target.clone(),
        Resolution::Unresolved(reason) => format!("unresolved:{}", reason.as_str()),
        Resolution::LegacyExternal => "legacy-external".to_string(),
    }
}

#[test]
fn no_exports_subpaths_ac_8_backslash_rows_match_at_the_resolver() {
    let root = fixture_root();
    let mut checked = 0;
    for table in ["expected.tsv", "controls.tsv"] {
        let text = fs::read_to_string(root.join(table)).unwrap();
        for row in text.lines().skip(1) {
            let parts: Vec<&str> = row.split('\t').collect();
            let (case, file, line, spec, answer) = match parts.len() {
                5 => (parts[0], parts[1], parts[2], parts[3], parts[4]),
                6 => (parts[0], parts[1], parts[2], parts[3], parts[5]),
                _ => panic!("{row}"),
            };
            if !spec.contains('\\') {
                continue;
            }
            checked += 1;
            let source = fs::read_to_string(root.join(case).join(file)).unwrap();
            let written = source
                .lines()
                .nth(line.parse::<usize>().unwrap() - 1)
                .unwrap();
            assert!(
                written.contains(&spec.replace('\\', "\\\\")),
                "{row}: the source line does not write the specifier"
            );
            let expected = if answer.starts_with("unresolved:") {
                answer.to_string()
            } else if REASONS.iter().any(|reason| reason.as_str() == answer) {
                format!("unresolved:{answer}")
            } else {
                answer.to_string()
            };
            assert_eq!(
                describe(&resolve_in_case(case, file, spec)),
                expected,
                "{row}"
            );
        }
    }
    assert!(checked > 0, "the fixture holds rows with a backslash");
}
