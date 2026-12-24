//! Isolated status reads keep the operator's configuration out of the fixtures.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::Stdio;

use super::fixtures::*;
use super::test_support::{force, take_source, Source, Step};
use super::{read, Outcome};
use crate::freshness::status::shared_status_paths;

const CHILD: &str = "freshness::status_index::attribute_tests::attribute_inputs_child_read";
const MARK: &str = "ATTRIBUTE_RESULT:";

pub(super) struct Tree {
    pub(super) root: crate::test_process::TestPath,
    pub(super) home: crate::test_process::TestPath,
    pub(super) xdg: crate::test_process::TestPath,
}

impl Tree {
    pub(super) fn new(label: &str) -> Self {
        let root = scratch(label);
        let home = scratch("attribute-home");
        let xdg = home.join(".config");
        fs::create_dir_all(xdg.join("git")).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        git(&root, &["config", "core.eol", "lf"]);
        write(&root, "f.txt", "a\r\nb\r\n");
        write(&root, "sub/g.txt", "c\r\nd\r\n");
        write(&root, ".gitattributes", "# none\n");
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "initial"]);
        fs::create_dir(root.join(".git/scout")).unwrap();
        touch(
            &root,
            &["f.txt", "sub/g.txt", ".gitattributes", ".git/config"],
        );
        Self { root, home, xdg }
    }

    pub(super) fn command(
        &self,
        shared: bool,
        env: &[(&str, OsString)],
    ) -> crate::test_process::TestCommand {
        let mut command = crate::test_process::clean_command(std::env::current_exe().unwrap());
        command
            .args([CHILD, "--exact", "--nocapture", "--test-threads=1"])
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", &self.home)
            .env("TMPDIR", &self.home)
            .env("XDG_CONFIG_HOME", &self.xdg)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("SCOUT_REGISTRY", self.home.join("registry.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .env("SCOUT_ATTRIBUTE_ROOT", &self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if shared {
            command.env(
                "GIT_INDEX_FILE",
                crate::repo::git_dir_for(&self.root).unwrap().join("index"),
            );
        }
        for (key, value) in env {
            command.env(key, value);
        }
        command
    }

    pub(super) fn run(&self, shared: bool, env: &[(&str, OsString)]) -> Answer {
        let out = self.command(shared, env).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        let line = text
            .lines()
            .find_map(|l| l.split_once(MARK).map(|(_, r)| r))
            .expect(&text);
        serde_json::from_str(line).unwrap()
    }

    pub(super) fn agrees(&self, env: &[(&str, OsString)], source: Option<Source>) -> Answer {
        let real = real_index_state(&self.root);
        let listing = git_dir_listing(&self.root);
        let config = fs::read(self.root.join(".git/config")).unwrap();
        let private = self.run(false, env);
        let shared = self.run(true, env);
        assert!(private.private, "{private:?}");
        assert_eq!(private.paths, shared.paths);
        assert_eq!(private.source, source, "{private:?}");
        assert_eq!(real_index_state(&self.root), real);
        assert_eq!(git_dir_listing(&self.root), listing);
        assert_eq!(fs::read(self.root.join(".git/config")).unwrap(), config);
        private
    }

    pub(super) fn warm(&self) {
        self.agrees(&[], Some(Source::Captured));
        assert_eq!(copies(&self.root).len(), 1);
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Answer {
    pub(super) private: bool,
    pub(super) source: Option<Source>,
    pub(super) cause: String,
    pub(super) paths: BTreeSet<String>,
}

#[test]
fn attribute_inputs_child_read() {
    crate::test_process::run_test(None, || {
        let Some(root) = std::env::var_os("SCOUT_ATTRIBUTE_ROOT") else {
            return;
        };
        let root = Path::new(&root);
        if std::env::var_os("SCOUT_ATTRIBUTE_FORCE_RECORD").is_some() {
            force(Some(Step::Record));
        }
        let outcome = read(root, &all(), None, &|name| std::env::var_os(name));
        let source = take_source();
        let (private, cause, paths) = match outcome {
            Outcome::Private(paths) => (true, String::new(), paths.unwrap()),
            Outcome::Fallback(cause) => (
                false,
                format!("{cause:?}"),
                shared_status_paths(root, &all(), None).unwrap(),
            ),
        };
        let paths = paths.utf8.into_iter().chain(paths.lossy).collect();
        println!(
            "{MARK}{}",
            serde_json::to_string(&Answer {
                private,
                source,
                cause,
                paths
            })
            .unwrap()
        );
    })
}

fn location(tree: &Tree, case: &str) -> crate::test_process::TestPath {
    match case {
        "tracked_attr" | "unset_text" => tree.root.join(".gitattributes"),
        "nested_attr" => tree.root.join("sub/.gitattributes"),
        "info_attr" => tree.root.join(".git/info/attributes"),
        "global_attr" => tree.xdg.join("git/attributes"),
        "filter_cfg" => tree.xdg.join("git/config"),
        _ => tree.root.join(".git/config"),
    }
}

fn matrix(case: &str, control: bool) {
    let tree = Tree::new(case);
    if case == "filter_cfg" {
        write(&tree.root, ".gitattributes", "* filter=up\n");
        // The user's own file: a filter of the repository itself never runs.
        let config = location(&tree, case);
        let config = config.to_str().unwrap();
        git(
            &tree.root,
            &["config", "--file", config, "filter.up.clean", "cat"],
        );
        git(&tree.root, &["add", ".gitattributes"]);
        git(&tree.root, &["commit", "-q", "-m", "filter"]);
        touch_ago(
            &tree.root,
            &[
                "f.txt",
                "sub/g.txt",
                ".gitattributes",
                ".git/config",
                config,
            ],
            40,
        );
    }
    tree.warm();
    let path = location(&tree, case);
    let original = fs::read(&path).ok();
    match case {
        "filter_cfg" => {
            let file = path.to_str().unwrap();
            git(
                &tree.root,
                &["config", "--file", file, "filter.up.clean", "tr a-z A-Z"],
            );
        }
        "autocrlf" => {
            git(&tree.root, &["config", "core.autocrlf", "input"]);
        }
        "eol_cfg" => {
            git(&tree.root, &["config", "core.eol", "crlf"]);
        }
        "unset_text" => fs::write(&path, b"* -text\n").unwrap(),
        _ => fs::write(&path, b"* text\n").unwrap(),
    }
    let before = fs::read(&path).unwrap();
    let answer = tree.agrees(&[], Some(Source::Captured));
    assert_eq!(fs::read(&path).unwrap(), before);
    if !control {
        assert!(answer.paths.contains("sub/g.txt"));
    }
    if control {
        touch(
            &tree.root,
            &[path
                .strip_prefix(&tree.root)
                .unwrap_or(&path)
                .to_str()
                .unwrap()],
        );
        tree.agrees(&[], Some(Source::Captured));
        tree.agrees(&[], Some(Source::Pair));
    }
    match original {
        Some(bytes) => fs::write(&path, bytes).unwrap(),
        None => fs::remove_file(&path).unwrap(),
    }
    tree.agrees(&[], Some(Source::Captured));
}

#[test]
fn attribute_inputs_ac_1_tracked_attr() {
    crate::test_process::run_test(None, || {
        matrix("tracked_attr", false);
    })
}
#[test]
fn attribute_inputs_ac_1_nested_attr() {
    crate::test_process::run_test(None, || {
        matrix("nested_attr", false);
    })
}
#[test]
fn attribute_inputs_ac_1_info_attr() {
    crate::test_process::run_test(None, || {
        matrix("info_attr", false);
    })
}
#[test]
fn attribute_inputs_ac_1_global_attr() {
    crate::test_process::run_test(None, || {
        matrix("global_attr", false);
    })
}
#[test]
fn attribute_inputs_ac_1_filter_cfg() {
    crate::test_process::run_test(None, || {
        matrix("filter_cfg", false);
    })
}
#[test]
fn attribute_inputs_ac_2_unset_text() {
    crate::test_process::run_test(None, || {
        matrix("unset_text", true);
    })
}
#[test]
fn attribute_inputs_ac_2_autocrlf() {
    crate::test_process::run_test(None, || {
        matrix("autocrlf", true);
    })
}
#[test]
fn attribute_inputs_ac_2_eol_cfg() {
    crate::test_process::run_test(None, || {
        matrix("eol_cfg", true);
    })
}
#[test]
fn attribute_inputs_ac_11_user_git_state_is_untouched() {
    crate::test_process::run_test(None, || {
        for case in [
            "tracked_attr",
            "nested_attr",
            "info_attr",
            "global_attr",
            "filter_cfg",
        ] {
            matrix(case, false);
        }
    })
}

pub(super) fn captured(tree: &Tree) -> super::inputs::Record {
    let index = fs::read(tree.root.join(".git/index")).unwrap();
    let meta = fs::metadata(tree.root.join(".git/index")).unwrap();
    super::inputs::capture(
        &tree.root,
        &tree.root.join(".git"),
        &tree.root.join(".git"),
        &index,
        &meta,
        &|name| match name {
            "HOME" => Some(tree.home.as_os_str().to_owned()),
            "XDG_CONFIG_HOME" => Some(tree.xdg.as_os_str().to_owned()),
            _ => std::env::var_os(name),
        },
    )
    .unwrap()
}
