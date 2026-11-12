#![allow(dead_code)]

use crate::fixture::{self, Fixture};
use devscout_rs::freshness::record::{sha256_hex, ArtifactIdentity};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub fn store(root: &Path) -> PathBuf {
    PathBuf::from(fixture::git(root, &["rev-parse", "--absolute-git-dir"])).join("scout/index")
}

pub fn inventory(path: &Path) -> BTreeMap<PathBuf, (String, Option<ArtifactIdentity>)> {
    fn walk(
        root: &Path,
        dir: &Path,
        out: &mut BTreeMap<PathBuf, (String, Option<ArtifactIdentity>)>,
    ) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    (
                        sha256_hex(&fs::read(&path).unwrap()),
                        ArtifactIdentity::of(&path),
                    ),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(path, path, &mut out);
    out
}

pub fn map(f: &Fixture, root: &Path, scope: &str) {
    let out = f.run_in(root, &["map", scope]);
    assert!(out.status.success(), "{out:?}");
}

pub fn answers(f: &Fixture, root: &Path) -> Vec<Vec<u8>> {
    [
        vec!["find", "IWidget"],
        vec!["read", "IWidget", "--json"],
        vec!["refs", "IWidget", "--json"],
        vec!["impact", "src/IWidget.cs", "--json"],
        vec!["tests", "IWidget", "--json"],
    ]
    .iter()
    .map(|args| {
        let out = f.run_in(root, args);
        assert!(out.status.success(), "{out:?}");
        assert!(
            !fixture::stderr_of(&out).contains("another worktree"),
            "{out:?}"
        );
        out.stdout
    })
    .collect()
}
