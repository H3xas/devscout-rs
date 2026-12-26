//! Which paths a change to can invalidate an index.
//!
//! Two shapes qualify, and both are defined by reusing the rules the
//! consumers already obey rather than by a second copy of their rules:
//!
//! - an **indexed path**: inside the record's scope, with no [`SKIP_DIRS`]
//!   component below the scope directory, and a filename accepted by the map
//!   walk;
//! - a **configuration input**: a `.csproj`, `Directory.Build.props` or
//!   `Cargo.toml` that `project::discover` or `rsgraph::crates::discover`
//!   reads, or a `tsconfig.json` or `tsconfig.base.json` that TypeScript
//!   resolution reads from above the scope.
//!
//! A query also watches each input the record names, and, when the published
//! `map` read package files, every `package.json` and `pnpm-workspace.yaml`
//! that walk reaches ([`is_watched`]).
//!
//! Whether a path that passes the shape test is really a regular file (the walk
//! skips symlinks) is a candidate-evaluation question, not this predicate's: the
//! shape alone selects candidates, and the digest comparison then decides.

use std::collections::BTreeMap;

use crate::tsgraph::PACKAGE_WALK_SKIP;
use crate::walk::{is_map_file, SKIP_DIRS};

/// Whether `rel` (a `/`-joined repo-relative path) falls under one of `scope`'s
/// directories. `"."` covers everything; otherwise `dir` itself or anything
/// under `dir/`.
#[must_use]
pub fn is_within_scope(rel: &str, scope: &[String]) -> bool {
    crate::repo_path::RepoPath::from_key(rel)
        .is_ok_and(|path| scope.iter().any(|dir| path.in_scope(dir)))
}

/// The directory part of a `/`-joined relative path, `""` at the repo root.
fn dir_of(rel: &str) -> &str {
    match rel.rfind('/') {
        Some(i) => &rel[..i],
        None => "",
    }
}

/// The last segment of a `/`-joined relative path.
fn name_of(rel: &str) -> &str {
    match rel.rfind('/') {
        Some(i) => &rel[i + 1..],
        None => rel,
    }
}

/// Whether any directory component of `dir` is a [`SKIP_DIRS`] name -- the
/// walk never descends into one, so nothing under it is indexed or read.
fn has_skipped_component(dir: &str) -> bool {
    dir.split('/').any(|part| SKIP_DIRS.contains(&part))
}

/// Whether `rel` is a source file `map` would index inside `scope`.
#[must_use]
pub fn is_indexed_path(rel: &str, scope: &[String]) -> bool {
    let Ok(path) = crate::repo_path::RepoPath::from_key(rel) else {
        return false;
    };
    let mut parts: Vec<_> = path.components().collect();
    parts.pop();
    let is_walked = |dir: &String| {
        // The walk enters a scope directory whatever its name is.
        let named = dir.split('/').filter(|part| *part != ".").count();
        path.in_scope(dir)
            && !parts
                .iter()
                .skip(named)
                .any(|part| SKIP_DIRS.iter().any(|skip| part == &skip.as_bytes()))
    };
    scope.iter().any(is_walked) && is_map_file(&path)
}

/// The directories strictly between a scope directory and the repo root.
///
/// `/`-joined relative paths, `""` for the root itself, matching
/// `project::ancestors_up_to`'s walk from a scope directory's parent upward.
#[must_use]
pub fn ancestor_dirs_of_scope(scope: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for d in scope {
        if d == "." {
            // `ancestors_up_to(root, root)` is empty: a root scope has nothing
            // above it inside the repo.
            continue;
        }
        let mut cur = d.as_str();
        while let Some(i) = cur.rfind('/') {
            let parent = &cur[..i];
            out.push(parent.to_string());
            cur = parent;
        }
        out.push(String::new());
    }
    out.sort();
    out.dedup();
    out
}

/// Whether `rel` is a configuration input model discovery or TypeScript
/// resolution reads.
///
/// `Cargo.toml` only ever counts inside `scope` (`rsgraph::crates::discover`
/// scans scope, never its ancestors); `.csproj`, `Directory.Build.props` and
/// `tsconfig.json` also count as direct children of an ancestor directory of a
/// scope directory, which is where `project::discover`'s non-recursive ancestor
/// scan and the TypeScript owner walk look. `tsconfig.base.json` counts at the
/// repository root, the one place the resolver looks for it by name.
#[must_use]
pub fn is_config_input(rel: &str, scope: &[String]) -> bool {
    let name = name_of(rel);
    let dir = dir_of(rel);
    let in_scope = is_within_scope(rel, scope) && !has_skipped_component(dir);
    if name == "Cargo.toml" {
        return in_scope;
    }
    if name == "tsconfig.base.json" && dir.is_empty() {
        return true;
    }
    if !(name.ends_with(".csproj")
        || matches!(name, "Directory.Build.props" | "Directory.Build.targets")
        || name == "tsconfig.json")
    {
        return false;
    }
    in_scope || ancestor_dirs_of_scope(scope).iter().any(|a| a == dir)
}

/// The TypeScript configuration inputs [`is_config_input`] accepts outside
/// `scope`.
///
/// They are each ancestor directory's `tsconfig.json` and the root
/// `tsconfig.base.json`. `map` records the bytes of each one present, because
/// a query watches them whether or not a resolution read them.
#[must_use]
pub fn ts_config_paths_outside_scope(scope: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for dir in ancestor_dirs_of_scope(scope) {
        if dir.is_empty() {
            out.push("tsconfig.json".to_string());
            out.push("tsconfig.base.json".to_string());
        } else {
            out.push(format!("{dir}/tsconfig.json"));
        }
    }
    out
}

/// Whether `rel` is a file the package and workspace walks read: a
/// `package.json` or `pnpm-workspace.yaml` under no `.git`, `node_modules` or
/// `target` directory.
#[must_use]
pub fn is_package_input(rel: &str) -> bool {
    matches!(name_of(rel), "package.json" | "pnpm-workspace.yaml")
        && !dir_of(rel)
            .split('/')
            .any(|part| PACKAGE_WALK_SKIP.contains(&part))
}

/// Whether the recorded inputs come from a `map` that read package files. Such
/// a read always records the root `package.json`, found or missing.
fn reads_packages<'a>(mut keys: impl Iterator<Item = &'a String>) -> bool {
    keys.any(|rel| rel == "package.json")
}

/// Whether a changed `rel` can invalidate an index that recorded
/// `config_inputs`: a relevant path, an input the record names, or a package
/// file when the recorded `map` read package files.
#[must_use]
pub fn is_watched(rel: &str, scope: &[String], config_inputs: &BTreeMap<String, String>) -> bool {
    is_relevant(rel, scope)
        || config_inputs.contains_key(rel)
        || (is_package_input(rel) && reads_packages(config_inputs.keys()))
}

/// Whether an unsupported native configuration shape prevents certification.
/// Source candidates use exact keys through [`is_watched`] instead.
#[must_use]
pub fn is_watched_non_utf8(
    lossy: &str,
    scope: &[String],
    config_inputs: &BTreeMap<String, String>,
) -> bool {
    is_config_input(lossy, scope)
        || (is_package_input(lossy) && reads_packages(config_inputs.keys()))
}

/// Whether a changed `rel` can invalidate the index -- an indexed path or a
/// configuration input.
#[must_use]
pub fn is_relevant(rel: &str, scope: &[String]) -> bool {
    is_indexed_path(rel, scope) || is_config_input(rel, scope)
}

/// Whether a `git status` record whose path is not UTF-8 has a relevant shape.
///
/// The shape test reads only ASCII parts and the scope prefix, and a
/// replacement character never equals an ASCII byte, so the lossy text matches
/// every shape the path's own bytes match. A real name that holds U+FFFD can
/// only make an irrelevant path read as relevant, which costs an `unknown`
/// answer, never a wrong `fresh`.
#[must_use]
pub fn is_relevant_non_utf8(lossy: &str, scope: &[String]) -> bool {
    is_relevant(lossy, scope)
}

/// The pathspecs a `git status` read needs beyond [`super::status::scope_pathspecs`].
///
/// They cover every configuration input the relevance predicate accepts from
/// the ancestor scan: each ancestor directory's `Directory.Build.props`,
/// `*.csproj` and `tsconfig.json`, and the root `tsconfig.base.json`.
#[must_use]
pub fn config_pathspecs(scope: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for dir in ancestor_dirs_of_scope(scope) {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        out.push(format!(":(literal){prefix}Directory.Build.props"));
        out.push(format!(":(literal){prefix}Directory.Build.targets"));
        out.push(format!(":(glob){prefix}*.csproj"));
        out.push(format!(":(literal){prefix}tsconfig.json"));
        if dir.is_empty() {
            out.push(":(literal)tsconfig.base.json".to_string());
        }
    }
    out
}

/// The pathspecs that cover what [`is_watched`] adds for recorded `keys`.
///
/// Each recorded input outside the scope gets its literal path, and every
/// package file gets a pattern when the recorded `map` read package files. A
/// scope pathspec already covers an input inside it.
#[must_use]
pub fn input_pathspecs<'a>(
    scope: &[String],
    keys: impl IntoIterator<Item = &'a String>,
) -> Vec<String> {
    let keys: Vec<&String> = keys.into_iter().collect();
    let whole_repo = scope.iter().any(|d| d == ".");
    let mut out: Vec<String> = keys
        .iter()
        .filter(|rel| !is_within_scope(rel, scope))
        .map(|rel| format!(":(literal){rel}"))
        .collect();
    if !whole_repo && reads_packages(keys.iter().copied()) {
        out.push(":(glob)**/package.json".to_string());
        out.push(":(glob)**/pnpm-workspace.yaml".to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn indexed_paths_follow_scope_skip_dirs_and_extensions() {
        crate::test_process::run_test(None, || {
            let s = scope(&["src"]);
            assert!(is_indexed_path("src/a.cs", &s));
            assert!(is_indexed_path("src/deep/a.ts", &s));
            assert!(!is_indexed_path("other/a.cs", &s), "outside the scope");
            assert!(
                !is_indexed_path("src/notes.txt", &s),
                "not a source extension"
            );
            assert!(
                !is_indexed_path("src/bin/a.cs", &s),
                "a skipped directory is never indexed"
            );
            for named in [&["src/bin"][..], &["src", "src/bin"]] {
                let named = scope(named);
                assert!(is_indexed_path("src/bin/a.cs", &named), "a scope");
                assert!(is_indexed_path("src/bin/deep/a.cs", &named));
                assert!(!is_indexed_path("src/bin/obj/a.cs", &named));
                assert!(!is_indexed_path("src/obj/a.cs", &named));
            }
            assert!(is_indexed_path("anything/a.cs", &scope(&["."])));
        })
    }

    #[test]
    fn angular_templates_ac_8_a_template_path_is_indexed() {
        crate::test_process::run_test(None, || {
            assert!(is_indexed_path(
                "src/app/card.component.html",
                &scope(&["src"])
            ));
            assert!(!is_indexed_path(
                "src/app/card.component.htm",
                &scope(&["src"])
            ));
        })
    }

    #[test]
    fn a_file_with_no_extension_is_never_indexed() {
        crate::test_process::run_test(None, || {
            // `walk::extension_of` reads the whole name for a leading-dot file, so
            // `.gitignore` is not a `.gitignore` extension and never matches.
            assert!(!is_indexed_path(".gitignore", &scope(&["."])));
        })
    }

    #[test]
    fn config_inputs_cover_scope_and_ancestors() {
        crate::test_process::run_test(None, || {
            let s = scope(&["src"]);
            assert!(is_config_input("src/App.csproj", &s));
            assert!(is_config_input("App.csproj", &s), "root is an ancestor dir");
            assert!(is_config_input("Directory.Build.props", &s));
            assert!(
                !is_config_input("vendor/App.csproj", &s),
                "a sibling directory is neither in scope nor an ancestor"
            );
            assert!(
                !is_config_input("vendor/nested/App.csproj", &s),
                "the ancestor scan is non-recursive: only a direct child counts"
            );
            assert!(
                !is_config_input("src/App.props", &s),
                "only that exact props file"
            );
        })
    }

    #[test]
    fn cargo_manifests_count_in_scope_only() {
        crate::test_process::run_test(None, || {
            let s = scope(&["src"]);
            assert!(is_config_input("src/Cargo.toml", &s));
            assert!(is_config_input("src/member/Cargo.toml", &s));
            assert!(
                !is_config_input("Cargo.toml", &s),
                "crate discovery never scans ancestors"
            );
        })
    }

    #[test]
    fn a_root_scope_covers_the_whole_repo_with_no_ancestor_specs() {
        crate::test_process::run_test(None, || {
            let s = scope(&["."]);
            assert!(is_config_input("Cargo.toml", &s));
            assert!(is_config_input("deep/App.csproj", &s));
            assert!(config_pathspecs(&s).is_empty());
        })
    }

    #[test]
    fn non_utf8_status_ac_2_the_shape_is_judged_on_the_lossy_text() {
        crate::test_process::run_test(None, || {
            let s = scope(&["src"]);
            let lossy = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();

            for bytes in [&b"src/caf\xe9.cs"[..], b"src/caf\xe9/A.cs"] {
                assert!(
                    is_relevant_non_utf8(&lossy(bytes), &s),
                    "an indexed path: {:?}",
                    lossy(bytes)
                );
            }
            for bytes in [
                &b"src/caf\xe9.csproj"[..],
                b"src/caf\xe9/Cargo.toml",
                b"caf\xe9.csproj",
            ] {
                assert!(
                    is_relevant_non_utf8(&lossy(bytes), &s),
                    "a configuration input: {:?}",
                    lossy(bytes)
                );
            }
            for bytes in [
                &b"docs/caf\xe9.cs"[..],
                b"src/caf\xe9.txt",
                b"src/obj/caf\xe9.cs",
            ] {
                assert!(
                    !is_relevant_non_utf8(&lossy(bytes), &s),
                    "outside the shapes: {:?}",
                    lossy(bytes)
                );
            }
        })
    }

    #[test]
    fn config_pathspecs_name_each_ancestor_directory() {
        crate::test_process::run_test(None, || {
            let specs = config_pathspecs(&scope(&["a/b"]));
            assert!(specs.contains(&":(literal)a/Directory.Build.props".to_string()));
            assert!(specs.contains(&":(glob)a/*.csproj".to_string()));
            assert!(specs.contains(&":(literal)Directory.Build.props".to_string()));
            assert!(specs.contains(&":(glob)*.csproj".to_string()));
        })
    }

    fn inputs(keys: &[&str]) -> BTreeMap<String, String> {
        keys.iter()
            .map(|k| ((*k).to_string(), "ab".to_string()))
            .collect()
    }

    #[test]
    fn ts_config_inputs_ac_4_tsconfig_files_count_in_scope_and_above_it() {
        crate::test_process::run_test(None, || {
            let s = scope(&["apps/web"]);
            assert!(is_config_input("apps/web/tsconfig.json", &s));
            assert!(is_config_input("apps/web/deep/tsconfig.json", &s));
            assert!(is_config_input("apps/tsconfig.json", &s));
            assert!(is_config_input("tsconfig.json", &s));
            assert!(is_config_input("tsconfig.base.json", &s));
            assert!(
                !is_config_input("apps/tsconfig.base.json", &s),
                "the resolver reads that name only at the root"
            );
            assert!(!is_config_input("libs/tsconfig.json", &s), "a sibling");
            assert!(!is_config_input(
                "apps/web/node_modules/x/tsconfig.json",
                &s
            ));
            assert_eq!(
                ts_config_paths_outside_scope(&s),
                ["tsconfig.json", "tsconfig.base.json", "apps/tsconfig.json"]
            );
            assert!(ts_config_paths_outside_scope(&scope(&["."])).is_empty());
            let specs = config_pathspecs(&s);
            for spec in [
                ":(literal)apps/tsconfig.json",
                ":(literal)tsconfig.json",
                ":(literal)tsconfig.base.json",
            ] {
                assert!(specs.contains(&spec.to_string()), "{spec}: {specs:?}");
            }
            assert!(!specs.contains(&":(literal)apps/tsconfig.base.json".to_string()));
        })
    }

    #[test]
    fn ts_config_inputs_ac_4_package_files_are_watched_only_after_a_package_read() {
        crate::test_process::run_test(None, || {
            let s = scope(&["apps/web"]);
            let read = inputs(&["package.json", "config/base.json"]);
            let no_read = inputs(&["config/base.json"]);
            assert!(
                is_watched("config/base.json", &s, &no_read),
                "a recorded input"
            );
            assert!(!is_watched("config/other.json", &s, &read));
            for rel in ["packages/lib/package.json", "pnpm-workspace.yaml"] {
                assert!(is_watched(rel, &s, &read), "{rel}");
                assert!(!is_watched(rel, &s, &no_read), "{rel}");
                assert!(is_watched_non_utf8(rel, &s, &read), "{rel}");
                assert!(!is_watched_non_utf8(rel, &s, &no_read), "{rel}");
            }
            for rel in [
                "node_modules/x/package.json",
                "packages/lib/target/package.json",
                "packages/lib/package.jsonc",
            ] {
                assert!(!is_package_input(rel), "{rel}");
                assert!(!is_watched(rel, &s, &read), "{rel}");
            }
        })
    }

    #[test]
    fn ts_config_inputs_ac_4_recorded_inputs_outside_the_scope_get_pathspecs() {
        crate::test_process::run_test(None, || {
            let s = scope(&["apps/web"]);
            let keys = inputs(&["apps/web/base.json", "config/base.json", "package.json"]);
            assert_eq!(
                input_pathspecs(&s, keys.keys()),
                [
                    ":(literal)config/base.json",
                    ":(literal)package.json",
                    ":(glob)**/package.json",
                    ":(glob)**/pnpm-workspace.yaml",
                ]
            );
            assert_eq!(
                input_pathspecs(&s, inputs(&["config/base.json"]).keys()),
                [":(literal)config/base.json"]
            );
            assert!(
                input_pathspecs(&scope(&["."]), keys.keys()).is_empty(),
                "the root scope pathspec covers every file"
            );
        })
    }
}
