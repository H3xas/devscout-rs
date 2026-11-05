//! The join TypeScript makes for path text that a package manifest or a
//! tsconfig file writes.
//!
//! TypeScript's `combinePaths` changes every `\` in such text to `/` before
//! the join. `join_rel` keeps its own reading, because it also joins names
//! that come from the file system, such as the workspace and package
//! directory walks and the build-output stems. Those names keep one reading
//! on every host.

use super::join_rel;

/// Changes each `\` in `written` to `/` and then joins the result with
/// `base`, as TypeScript does for a target, a field or an `extends` value.
pub(super) fn join_written(base: &str, written: &str) -> Option<String> {
    join_rel(base, &written.replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tsgraph::{alias_targets, read_ts_path_aliases, read_tsconfig_chain};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "devscout-written-path-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, name: &str, content: &str) {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn written_path_separators_ac_1_helper_changes_each_written_backslash() {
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
    }

    #[test]
    fn written_path_separators_ac_5_paths_target_changes_after_the_capture() {
        let temp = Temp::new();
        temp.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":".","paths":{"@alias/*":["packages\\lib\\src\\*"]}}}"#,
        );
        let aliases = read_ts_path_aliases(&temp.0);
        assert_eq!(
            alias_targets("@alias/x", &aliases.aliases),
            vec![Some("packages/lib/src/x".to_string())]
        );

        temp.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":".","paths":{"@s/*":["packages/lib/src/*\\index.ts"]}}}"#,
        );
        let aliases = read_ts_path_aliases(&temp.0);
        assert_eq!(
            alias_targets("@s/deep", &aliases.aliases),
            vec![Some("packages/lib/src/deep/index.ts".to_string())]
        );
    }

    #[test]
    fn written_path_separators_ac_9_paths_target_without_a_star_keeps_the_capture_join() {
        let temp = Temp::new();
        temp.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":".","paths":{"@wild/*":["packages/lib/src"]}}}"#,
        );
        let aliases = read_ts_path_aliases(&temp.0);
        assert_eq!(
            alias_targets("@wild/x", &aliases.aliases),
            vec![Some("packages/lib/src/x".to_string())]
        );
    }

    #[test]
    fn written_path_separators_ac_5_base_url_changes_before_the_join() {
        let temp = Temp::new();
        temp.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":".\\packages"}}"#,
        );
        assert_eq!(
            read_ts_path_aliases(&temp.0).base_url_dir.as_deref(),
            Some("packages")
        );
    }

    #[test]
    fn written_path_separators_ac_6_extends_alias_chain_reads_backslash_as_slash() {
        let temp = Temp::new();
        temp.write("tsconfig.json", r#"{"extends":".\\cfg\\base.json"}"#);
        temp.write(
            "cfg/base.json",
            r#"{"compilerOptions":{"baseUrl":".","paths":{"@alias/*":["packages/lib/src/*"]}}}"#,
        );
        assert_eq!(read_tsconfig_chain(&temp.0, "tsconfig.json").len(), 2);
        let aliases = read_ts_path_aliases(&temp.0);
        assert_eq!(
            alias_targets("@alias/x", &aliases.aliases),
            vec![Some("cfg/packages/lib/src/x".to_string())]
        );
    }
}
