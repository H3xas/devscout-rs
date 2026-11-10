use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::test_process;

pub struct Fixture {
    pub root: PathBuf,
}

impl Fixture {
    pub fn new(git: bool) -> Self {
        let root = test_process::fresh_dir("devscout-store-admission");
        fs::create_dir(root.join(".scout")).unwrap();
        let fixture = Self { root };
        if git {
            fixture.git(["init", "-q"]);
        }
        fixture
    }

    pub fn git<I, S>(&self, args: I) -> Vec<u8>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let out = test_process::git_command()
            .current_dir(&self.root)
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    }

    pub fn db(&self) -> PathBuf {
        self.root.join(".scout/cache.db")
    }

    pub fn stage(&self, path: &Path) {
        self.git([
            OsStr::new("add"),
            OsStr::new("-f"),
            OsStr::new("--"),
            path.as_os_str(),
        ]);
    }

    pub fn command(&self) -> Command {
        let home = test_process::fresh_dir("devscout-store-home");
        let mut command = test_process::devscout_command();
        command
            .current_dir(&self.root)
            .env("HOME", &home)
            .env("SCOUT_REGISTRY", home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", home.join("content.db"));
        command
    }

    pub fn snapshot(&self, db: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
        [
            db.to_path_buf(),
            sidecar(db, "-wal"),
            sidecar(db, "-shm"),
            if self.root.join(".git").is_dir() {
                self.root.join(".git/index")
            } else {
                self.root.join(".git")
            },
        ]
        .into_iter()
        .map(|p| {
            let bytes = match fs::read(&p) {
                Ok(b) => Some(b),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => panic!("{p:?}: {e}"),
            };
            (p, bytes)
        })
        .collect()
    }

    pub fn assert_unchanged(&self, snapshot: &[(PathBuf, Option<Vec<u8>>)]) {
        for (path, bytes) in snapshot {
            assert_eq!(&fs::read(path).ok(), bytes, "changed {path:?}");
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

pub fn refused(f: &Fixture) {
    let snapshot = f.snapshot(&f.db());
    let error = devscout_rs::store::open_store(&f.root).unwrap_err();
    assert!(error.is_admission_refusal(), "{error}");
    let text = error.to_string();
    assert!(text.contains("repository-tracked"), "{text}");
    assert!(
        text.contains("not opened") && text.contains("regenerate"),
        "{text}"
    );
    f.assert_unchanged(&snapshot);
}
