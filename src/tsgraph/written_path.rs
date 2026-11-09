//! The join TypeScript makes for path text that a package manifest or a
//! tsconfig file writes.
//!
//! TypeScript's `combinePaths` changes every `\` in such text to `/` before
//! the join. `join_rel` keeps its own reading, because it also joins names
//! that come from the file system, such as the workspace and package
//! directory walks and the build-output stems. Those names keep one reading
//! on every host.

use super::declared::entry_main;
use super::join_rel;
use super::packages::Package;

/// Changes each `\` in `written` to `/` and then joins the result with
/// `base`, as TypeScript does for a target, a field or an `extends` value.
pub(super) fn join_written(base: &str, written: &str) -> Option<String> {
    join_rel(base, &written.replace('\\', "/"))
}

/// The `main` of `package`, joined to `dir`, and whether its text ends in a
/// separator. TypeScript reads such a main as the directory it names, so a
/// same-named sibling file never answers it.
pub(super) fn main_target(package: &Package, dir: &str) -> Option<(String, bool)> {
    let main = entry_main(package)?;
    let target = join_written(dir, main)?;
    let dir_mark = main.ends_with('/') || main.ends_with('\\');
    Some((target, dir_mark))
}

/// The target text a `paths` entry produces for `capture`, before the join.
///
/// TypeScript's `tryLoadModuleUsingPaths` puts the capture into the first `*`
/// of a target and leaves the target as written in the other three shapes: no
/// `*`, an exact key, or an empty capture. The substitution is a
/// `String.prototype.replace` call, so a capture can hold its replacement
/// patterns.
pub(super) fn substitute_capture(written: &str, capture: &str) -> String {
    if capture.is_empty() {
        return written.to_string();
    }
    let Some(star) = written.find('*') else {
        return written.to_string();
    };
    let (before, after) = (&written[..star], &written[star + 1..]);
    format!(
        "{before}{}{after}",
        expand_replacement(capture, before, after)
    )
}

// `$$`, `$&`, `` $` `` and `$'` are the patterns a replacement string can
// carry for a one-character match with no capture groups. Every other `$`
// stays as written, including the named and digit forms, because the pattern
// has no group for them to name.
fn expand_replacement(capture: &str, before: &str, after: &str) -> String {
    let mut out = String::with_capacity(capture.len());
    let mut chars = capture.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '$' {
            out.push(ch);
            continue;
        }
        match chars.peek() {
            Some('$') => {
                chars.next();
                out.push('$');
            }
            Some('&') => {
                chars.next();
                out.push('*');
            }
            Some('`') => {
                chars.next();
                out.push_str(before);
            }
            Some('\'') => {
                chars.next();
                out.push_str(after);
            }
            _ => out.push('$'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tsgraph::{alias_targets, read_ts_path_aliases, read_tsconfig_chain, InputReader};
    use std::fs;

    struct Temp(crate::test_process::TestPath);

    impl Temp {
        fn new() -> Self {
            let path = crate::test_process::fresh_dir("devscout-written-path");
            Self(path)
        }

        fn write(&self, name: &str, content: &str) {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }

    #[test]
    fn written_path_separators_ac_1_helper_changes_each_written_backslash() {
        crate::test_process::run_test(None, || {
            assert_eq!(
                join_written("p", r".\src\x.ts").as_deref(),
                Some("p/src/x.ts")
            );
            assert_eq!(
                join_written("p", r".\src\\x.ts").as_deref(),
                Some("p/src/x.ts")
            );
            assert_eq!(
                join_written("p", r".\src\deep\y.ts").as_deref(),
                Some("p/src/deep/y.ts")
            );
            assert_eq!(
                join_written("p", "./src/deep/y.ts").as_deref(),
                Some("p/src/deep/y.ts")
            );
            assert_eq!(join_written("", r"..\x.ts"), None);
        })
    }

    #[test]
    fn written_path_separators_ac_5_paths_target_changes_after_the_capture() {
        crate::test_process::run_test(None, || {
            let temp = Temp::new();
            temp.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":".","paths":{"@alias/*":["packages\\lib\\src\\*"]}}}"#,
        );
            let aliases = read_ts_path_aliases(&InputReader::new(&temp.0));
            assert_eq!(
                alias_targets("@alias/x", &aliases.aliases),
                vec![Some("packages/lib/src/x".to_string())]
            );

            temp.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":".","paths":{"@s/*":["packages/lib/src/*\\index.ts"]}}}"#,
        );
            let aliases = read_ts_path_aliases(&InputReader::new(&temp.0));
            assert_eq!(
                alias_targets("@s/deep", &aliases.aliases),
                vec![Some("packages/lib/src/deep/index.ts".to_string())]
            );
        })
    }

    fn targets(paths: &str, spec: &str) -> Vec<Option<String>> {
        let temp = Temp::new();
        temp.write(
            "tsconfig.json",
            &format!(r#"{{"compilerOptions":{{"baseUrl":".","paths":{paths}}}}}"#),
        );
        let aliases = read_ts_path_aliases(&InputReader::new(&temp.0));
        alias_targets(spec, &aliases.aliases)
    }

    fn one(paths: &str, spec: &str) -> Option<String> {
        targets(paths, spec).into_iter().next().flatten()
    }

    #[test]
    fn written_path_separators_ac_13_a_capture_goes_into_the_first_star() {
        crate::test_process::run_test(None, || {
            for target in [r"src/pre*", r"src\\pre*"] {
                assert_eq!(
                    one(&format!(r#"{{"@x/*":["{target}"]}}"#), "@x/foo").as_deref(),
                    Some("src/prefoo")
                );
            }
            for target in [r"src/pre*suf", r"src\\pre*suf"] {
                assert_eq!(
                    one(&format!(r#"{{"@x/*":["{target}"]}}"#), "@x/foo").as_deref(),
                    Some("src/prefoosuf")
                );
            }
        })
    }

    #[test]
    fn written_path_separators_ac_13_an_exact_key_keeps_its_star() {
        crate::test_process::run_test(None, || {
            for target in [r"src/*", r"src\\*"] {
                assert_eq!(
                    one(&format!(r#"{{"@x":["{target}"]}}"#), "@x").as_deref(),
                    Some("src/*")
                );
            }
        })
    }

    #[test]
    fn written_path_separators_ac_13_a_target_without_a_star_drops_the_capture() {
        crate::test_process::run_test(None, || {
            for target in [r"src/impl", r"src\\impl"] {
                assert_eq!(
                    one(&format!(r#"{{"@x/*":["{target}"]}}"#), "@x/foo").as_deref(),
                    Some("src/impl")
                );
            }
            for target in [r"src/lib.ts", r"src\\lib.ts"] {
                assert_eq!(
                    one(&format!(r#"{{"@x/*":["{target}"]}}"#), "@x/foo").as_deref(),
                    Some("src/lib.ts")
                );
            }
        })
    }

    #[test]
    fn written_path_separators_ac_13_an_empty_capture_keeps_its_star() {
        crate::test_process::run_test(None, || {
            for target in [r"src/*", r"src\\*"] {
                assert_eq!(
                    one(&format!(r#"{{"@x/*":["{target}"]}}"#), "@x/").as_deref(),
                    Some("src/*")
                );
            }
        })
    }

    #[test]
    fn written_path_separators_ac_14_a_capture_reads_the_replace_patterns() {
        crate::test_process::run_test(None, || {
            let cases = [
                (r#"{"@x/*":["src/*"]}"#, "@x/a$&b", "src/a*b"),
                (r#"{"@x/*":["src\\*"]}"#, "@x/a$&b", "src/a*b"),
                (r#"{"@x/*":["src/*"]}"#, "@x/a$$b", "src/a$b"),
                (r#"{"@x/*":["lib/*"]}"#, r"@x/m$`n", "lib/mlib/n"),
                (r#"{"@x/*":["lib\\*"]}"#, r"@x/m$`n", "lib/mlib/n"),
                (r#"{"@x/*":["src/pre*-x"]}"#, "@x/a$'", "src/prea-x-x"),
                (r#"{"@x/*":["src\\pre*\\x"]}"#, "@x/a$'", "src/prea/x/x"),
                (r#"{"@x/*":["src/*"]}"#, "@x/a$1b", "src/a$1b"),
                (r#"{"@x/*":["src/*"]}"#, "@x/a$<n>b", "src/a$<n>b"),
                (r#"{"@x/*":["src/*"]}"#, "@x/a$", "src/a$"),
            ];
            for (paths, spec, expected) in cases {
                assert_eq!(one(paths, spec).as_deref(), Some(expected), "{spec}");
            }
        })
    }

    #[test]
    fn written_path_separators_ac_15_each_array_target_takes_its_own_shape() {
        crate::test_process::run_test(None, || {
            for (paths, spec) in [
                (r#"{"@x/*":["src/missing/*","src/impl","src/*"]}"#, "@x/foo"),
                (
                    r#"{"@x/*":["src\\missing\\*","src\\impl","src\\*"]}"#,
                    "@x/foo",
                ),
            ] {
                assert_eq!(
                    targets(paths, spec),
                    vec![
                        Some("src/missing/foo".to_string()),
                        Some("src/impl".to_string()),
                        Some("src/foo".to_string()),
                    ]
                );
            }
        })
    }

    #[test]
    fn written_path_separators_ac_5_base_url_changes_before_the_join() {
        crate::test_process::run_test(None, || {
            let temp = Temp::new();
            temp.write(
                "tsconfig.json",
                r#"{"compilerOptions":{"baseUrl":".\\packages"}}"#,
            );
            assert_eq!(
                read_ts_path_aliases(&InputReader::new(&temp.0))
                    .base_url_dir
                    .as_deref(),
                Some("packages")
            );
        })
    }

    #[test]
    fn written_path_separators_ac_6_extends_alias_chain_reads_backslash_as_slash() {
        crate::test_process::run_test(None, || {
            let temp = Temp::new();
            temp.write("tsconfig.json", r#"{"extends":".\\cfg\\base.json"}"#);
            temp.write(
            "cfg/base.json",
            r#"{"compilerOptions":{"baseUrl":".","paths":{"@alias/*":["packages/lib/src/*"]}}}"#,
        );
            assert_eq!(
                read_tsconfig_chain(&InputReader::new(&temp.0), "tsconfig.json").len(),
                2
            );
            let aliases = read_ts_path_aliases(&InputReader::new(&temp.0));
            assert_eq!(
                alias_targets("@alias/x", &aliases.aliases),
                vec![Some("cfg/packages/lib/src/x".to_string())]
            );
        })
    }

    #[test]
    fn written_path_separators_ac_13_a_capture_cannot_climb_above_the_root() {
        crate::test_process::run_test(None, || {
            for target in [r"src/*", r"src\\*"] {
                assert_eq!(
                    one(&format!(r#"{{"@x/*":["{target}"]}}"#), "@x/../../x"),
                    None
                );
            }
        })
    }
}
