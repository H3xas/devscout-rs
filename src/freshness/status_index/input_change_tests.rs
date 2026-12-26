//! Input changes invalidate a pair without writing the user's index.

use super::attribute_tests::{captured, Tree};
use super::fixtures::*;
use super::test_support::Source;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::symlink;

#[test]
fn attribute_inputs_ac_4_missing_candidate_appears() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("missing");
        tree.warm();
        write(&tree.root, "sub/.gitattributes", "* text\n");
        tree.agrees(&[], Some(Source::Captured));
    })
}

#[test]
fn attribute_inputs_ac_4_recorded_file_removed() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("removed");
        write(&tree.root, ".git/info/attributes", "* text\n");
        tree.warm();
        fs::remove_file(tree.root.join(".git/info/attributes")).unwrap();
        tree.agrees(&[], Some(Source::Captured));
    })
}

fn filter(tree: &Tree) {
    write(&tree.root, ".gitattributes", "* filter=up\n");
    git(&tree.root, &["add", ".gitattributes"]);
    git(&tree.root, &["commit", "-q", "-m", "filter"]);
    touch_ago(
        &tree.root,
        &["f.txt", "sub/g.txt", ".gitattributes", ".git/config"],
        40,
    );
}

/// Attributes that no configuration names yet, and the text of a configuration
/// file that names them.
fn late_attributes(tree: &Tree) -> String {
    let path = tree.root.join(".git/late.attributes");
    fs::write(&path, "* text\n").unwrap();
    touch_ago(
        &tree.root,
        &["f.txt", "sub/g.txt", ".gitattributes", ".git/config"],
        40,
    );
    format!("[core]\nattributesFile = {}\n", path.display())
}

#[test]
fn attribute_inputs_ac_4_include_target_appears() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("include");
        let late = late_attributes(&tree);
        git(&tree.root, &["config", "include.path", "missing.cfg"]);
        settle(&tree.root);
        tree.warm();
        write(&tree.root, ".git/missing.cfg", &late);
        let answer = tree.agrees(&[], Some(Source::Captured));
        assert!(answer.paths.contains("sub/g.txt"));
    })
}

#[test]
fn attribute_inputs_ac_4_link_target_changes() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("link");
        let first = tree.home.join("first");
        let second = tree.home.join("second");
        fs::write(&first, "* -text\n").unwrap();
        fs::write(&second, "* text\n").unwrap();
        let link = tree.root.join(".git/info/attributes");
        symlink(&first, &link).unwrap();
        tree.warm();
        fs::remove_file(&link).unwrap();
        symlink(&second, &link).unwrap();
        tree.agrees(&[], Some(Source::Captured));
        fs::write(&second, "* -text\n").unwrap();
        tree.agrees(&[], Some(Source::Captured));
    })
}

#[test]
fn attribute_inputs_ac_4_branch_change_with_onbranch_include() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("branch");
        let late = late_attributes(&tree);
        write(&tree.root, ".git/branch.cfg", &late);
        git(
            &tree.root,
            &["config", "includeIf.onbranch:other.path", "branch.cfg"],
        );
        settle(&tree.root);
        tree.warm();
        git(&tree.root, &["branch", "other"]);
        git(&tree.root, &["symbolic-ref", "HEAD", "refs/heads/other"]);
        let answer = tree.agrees(&[], Some(Source::Captured));
        assert!(answer.paths.contains("sub/g.txt"));
    })
}

#[test]
fn attribute_inputs_ac_6_recorded_environment_values() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("environment");
        let record = captured(&tree);
        for name in [
            "HOME",
            "XDG_CONFIG_HOME",
            "GIT_CONFIG_GLOBAL",
            "GIT_CONFIG_SYSTEM",
            "GIT_CONFIG_NOSYSTEM",
            "GIT_ATTR_NOSYSTEM",
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_PARAMETERS",
            "GIT_CONFIG",
        ] {
            assert!(
                !record.matches(&tree.root, &|key| {
                    if key == name {
                        Some(OsString::from("different"))
                    } else if key == "HOME" {
                        Some(tree.home.as_os_str().to_os_string())
                    } else if key == "XDG_CONFIG_HOME" {
                        Some(tree.xdg.as_os_str().to_os_string())
                    } else {
                        std::env::var_os(key)
                    }
                }),
                "{name}"
            );
        }
        #[cfg(target_os = "macos")]
        assert!(!record.matches(&tree.root, &|key| {
            if key == "DEVELOPER_DIR" {
                Some(OsString::from("different"))
            } else {
                std::env::var_os(key)
            }
        }));
    })
}

#[test]
fn attribute_inputs_ac_6_home_and_count_children() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("env-child");
        tree.warm();
        tree.agrees(
            &[("HOME", tree.xdg.as_os_str().to_os_string())],
            Some(Source::Captured),
        );
        tree.agrees(
            &[
                ("GIT_CONFIG_COUNT", "1".into()),
                ("GIT_CONFIG_KEY_0", "core.eol".into()),
                ("GIT_CONFIG_VALUE_0", "crlf".into()),
            ],
            Some(Source::Captured),
        );
        tree.agrees(
            &[
                ("GIT_CONFIG_COUNT", "1".into()),
                ("GIT_CONFIG_KEY_0", "core.eol".into()),
                ("GIT_CONFIG_VALUE_0", "lf".into()),
            ],
            Some(Source::Captured),
        );
        tree.agrees(
            &[
                ("GIT_CONFIG_COUNT", "1".into()),
                ("GIT_CONFIG_KEY_0", "core.autocrlf".into()),
                ("GIT_CONFIG_VALUE_0", "false".into()),
            ],
            Some(Source::Captured),
        );
    })
}

#[test]
fn attribute_inputs_ac_6_path_finds_same_git() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("same-git");
        tree.warm();
        let empty = scratch("empty-path");
        let path = std::env::join_paths(
            std::iter::once(empty.as_path().to_path_buf())
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        tree.agrees(&[("PATH", path)], Some(Source::Pair));
    })
}

#[test]
fn attribute_inputs_ac_6_path_finds_other_git() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("other-git");
        tree.warm();
        let real = super::inputs::executable(&|key| std::env::var_os(key)).unwrap();
        let dir = scratch("git-path");
        symlink(real, dir.join("git")).unwrap();
        let path = std::env::join_paths(
            std::iter::once(dir.as_path().to_path_buf())
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        tree.agrees(&[("PATH", path)], Some(Source::Captured));
    })
}

#[test]
fn attribute_inputs_ac_8_racy_input_counts_as_changed() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("racy");
        tree.warm();
        let path = the_copy(&tree.root);
        let bytes = fs::read(&path).unwrap();
        let (body, index) = super::pair::decode(&bytes).unwrap();
        let mut record = super::inputs::Record::decode(body).unwrap();
        use std::os::unix::fs::MetadataExt;
        let input = fs::metadata(tree.root.join(".git/config")).unwrap();
        record.time = (input.mtime(), input.mtime_nsec());
        fs::write(&path, super::pair::encode(&record.encode(), index)).unwrap();
        tree.agrees(&[], Some(Source::Captured));
    })
}

#[test]
fn attribute_inputs_ac_8_same_second_counts_as_changed() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("racy-second");
        tree.warm();
        let path = the_copy(&tree.root);
        let bytes = fs::read(&path).unwrap();
        let (body, index) = super::pair::decode(&bytes).unwrap();
        let mut record = super::inputs::Record::decode(body).unwrap();
        use std::os::unix::fs::MetadataExt;
        let input = fs::metadata(tree.root.join(".git/config")).unwrap();
        record.time = (input.mtime(), 999_999_999);
        fs::write(&path, super::pair::encode(&record.encode(), index)).unwrap();
        tree.agrees(&[], Some(Source::Captured));
        tree.agrees(&[], Some(Source::Pair));
    })
}

#[test]
fn attribute_inputs_ac_9_earlier_kept_copy_is_not_read() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("earlier");
        tree.warm();
        let pair = the_copy(&tree.root);
        let earlier = pair.with_extension("kept");
        let bytes = fs::read(&pair).unwrap();
        fs::write(&earlier, super::pair::decode(&bytes).unwrap().1).unwrap();
        fs::remove_file(pair).unwrap();
        write(&tree.root, ".gitattributes", "* text\n");
        tree.agrees(&[], Some(Source::Captured));
        assert!(!earlier.exists());
    })
}

#[test]
fn attribute_inputs_ac_4_linked_worktree_origins() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("linked-origin");
        let linked = scratch("linked-parent").join("tree");
        git(
            &tree.root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "linked",
                linked.to_str().unwrap(),
            ],
        );
        let tree = Tree {
            root: linked,
            home: tree.home,
            xdg: tree.xdg,
        };
        let first = tree.run(false, &[]);
        assert!(first.private);
        assert_eq!(first.source, Some(Source::Captured));
        assert_eq!(first.paths, tree.run(true, &[]).paths);
    })
}

#[test]
fn attribute_inputs_ac_6_each_environment_change_selects_real_index() {
    crate::test_process::run_test(None, || {
        for (name, value) in [
            ("XDG_CONFIG_HOME", "xdg"),
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_SYSTEM", "/dev/null"),
            ("GIT_CONFIG_NOSYSTEM", "0"),
            ("GIT_ATTR_NOSYSTEM", "1"),
            ("GIT_CONFIG", "/dev/null"),
            ("GIT_CONFIG_PARAMETERS", "'core.eol=crlf'"),
        ] {
            let tree = Tree::new(name);
            tree.warm();
            let value = if name == "XDG_CONFIG_HOME" {
                tree.home.as_os_str().to_os_string()
            } else {
                value.into()
            };
            tree.agrees(&[(name, value)], Some(Source::Captured));
        }
    })
}

#[test]
fn attribute_inputs_ac_6_relative_home_include_appears() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("relative-home");
        filter(&tree);
        fs::create_dir_all(tree.root.join(".git/relative-home")).unwrap();
        let env = [("HOME", OsString::from(".git/relative-home"))];
        tree.agrees(&env, Some(Source::Captured));
        tree.agrees(&env, Some(Source::Pair));
        write(
            &tree.root,
            ".git/relative-home/.gitconfig",
            "[filter \"up\"]\nclean = tr a-z A-Z\n",
        );
        let answer = tree.agrees(&env, Some(Source::Captured));
        assert!(answer.paths.contains("sub/g.txt"));
    })
}

#[test]
fn attribute_inputs_ac_6_relative_xdg_attributes_appear() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("relative-xdg");
        fs::create_dir_all(tree.root.join(".git/relative-xdg/git")).unwrap();
        let env = [("XDG_CONFIG_HOME", OsString::from(".git/relative-xdg"))];
        tree.agrees(&env, Some(Source::Captured));
        tree.agrees(&env, Some(Source::Pair));
        write(&tree.root, ".git/relative-xdg/git/attributes", "* text\n");
        let answer = tree.agrees(&env, Some(Source::Captured));
        assert!(answer.paths.contains("sub/g.txt"));
    })
}

#[test]
fn attribute_inputs_ac_6_empty_home_records_root_defaults() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("empty-home");
        let env = [
            ("HOME", OsString::new()),
            ("XDG_CONFIG_HOME", OsString::new()),
        ];
        tree.agrees(&env, Some(Source::Captured));
        let bytes = fs::read(the_copy(&tree.root)).unwrap();
        let body = std::str::from_utf8(super::pair::decode(&bytes).unwrap().0).unwrap();
        for path in [
            "/.gitconfig",
            "/.config/git/config",
            "/.config/git/attributes",
        ] {
            assert!(
                body.contains(&format!("file {} ", super::pair::hex(path.as_bytes()))),
                "{path}"
            );
        }
    })
}
