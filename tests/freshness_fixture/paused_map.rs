//! A `map` held inside one Git subcommand, so a test can act while the mapper
//! holds its lock.
//!
//! Only the mapper sees the shim: it alone gets the shim directory first on its
//! `PATH`, so every query the test runs reaches the real Git. The shim holds the
//! selected call of the named subcommand until the test writes a release file, and
//! gives up on its own after about a minute, so a broken build fails its test
//! instead of hanging the suite.

use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};

use super::Fixture;

const HELD_WAIT: Duration = Duration::from_secs(60);

/// What the held Git call does once the test releases it.
#[derive(Clone, Copy)]
pub enum AfterRelease {
    /// Runs the real Git, so the map goes on.
    RunGit,
    /// Exits 1 without running Git, so the map fails at that call.
    Fail,
}

pub struct PausedMap {
    child: crate::test_process::TestChild,
    dir: crate::test_process::TestPath,
    finished: Option<ExitStatus>,
    _fixture: crate::test_process::TestPath,
}

impl PausedMap {
    /// Starts `devscout map .` in the fixture, with its first `subcommand` call
    /// held by the shim.
    pub fn start(fx: &Fixture, subcommand: &str, after: AfterRelease) -> PausedMap {
        Self::at_call(fx, ".", subcommand, 1, after)
    }

    pub fn at_call(
        fx: &Fixture,
        scope: &str,
        subcommand: &str,
        call: usize,
        after: AfterRelease,
    ) -> PausedMap {
        let dir = super::test_process::fresh_dir("scout-paused-map");
        write_shim(&dir, subcommand, call, after);
        let path = format!(
            "{}:{}",
            dir.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let child = fx
            .devscout_in(&fx.root)
            .lease(&dir)
            .args(["map", scope])
            .env("PATH", path)
            .stdin(Stdio::null())
            .stdout(File::create(dir.join("map.stdout")).expect("create map stdout"))
            .stderr(File::create(dir.join("map.stderr")).expect("create map stderr"))
            .spawn()
            .expect("map must start");
        let mut paused = PausedMap {
            child,
            dir,
            finished: None,
            _fixture: fx.base.clone(),
        };
        paused.wait_until_held();
        paused
    }

    /// Returns once the shim holds the mapper, and fails the test if the mapper
    /// exits first or the shim is never reached.
    pub fn wait_until_held(&mut self) {
        let deadline = Instant::now() + HELD_WAIT;
        while !self.dir.join("entered").exists() {
            if let Some(status) = self.child.try_wait().expect("poll the mapper") {
                panic!(
                    "the mapper exited before the shim held it: {status:?}, stderr {}",
                    self.stderr()
                );
            }
            assert!(
                Instant::now() < deadline,
                "the shim was not reached within {HELD_WAIT:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn is_running(&mut self) -> bool {
        self.finished.is_none() && self.child.try_wait().expect("poll the mapper").is_none()
    }

    /// Lets the held Git call go on as the shim was told.
    pub fn release(&mut self) {
        signal(&self.dir.join("release"));
    }

    /// Waits for the mapper to exit and returns its status.
    pub fn wait(&mut self) -> ExitStatus {
        let status = self.child.wait().expect("wait for the mapper");
        self.finished = Some(status);
        status
    }

    /// Kills the mapper while the shim holds it, then lets the orphaned shim
    /// exit without running Git.
    pub fn kill_and_abandon(&mut self) {
        self.child.kill().expect("kill the mapper");
        self.wait();
        signal(&self.dir.join("abandon"));
        self.wait_for_shim();
    }

    pub fn stderr(&self) -> String {
        fs::read_to_string(self.dir.join("map.stderr")).unwrap_or_default()
    }

    pub fn stdout(&self) -> String {
        fs::read_to_string(self.dir.join("map.stdout")).unwrap_or_default()
    }

    fn wait_for_shim(&self) {
        let deadline = Instant::now() + HELD_WAIT;
        while !self.dir.join("finished").exists() {
            if Instant::now() >= deadline {
                crate::test_process::TestScope::current()
                    .resource_failure(format!("test-child-shim-timeout: {}", self.dir.display()));
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for PausedMap {
    // A failed assertion must leave no mapper and no waiting shim behind.
    fn drop(&mut self) {
        signal(&self.dir.join("abandon"));
        if self.finished.is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if self.dir.join("entered").exists() {
            self.wait_for_shim();
        }
    }
}

/// Whether another process holds the fixture's map lock. The file is opened
/// without `create`, so asking never makes a lock file appear.
pub fn map_lock_is_held(fx: &Fixture) -> bool {
    let path = fx
        .root
        .join(".git")
        .join("scout")
        .join("index")
        .join("map.lock");
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap_or_else(|e| panic!("open {}: {e}", path.display()));
    matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

fn signal(path: &Path) {
    let _ = fs::write(path, b"");
}

/// The first runnable `git` on this process's `PATH`, which the shim runs.
///
/// Read from `PATH` here rather than asked of a shell, because a test may
/// start a process only through the clean start helper.
fn real_git() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|dir| dir.join("git"))
        .find(|candidate| {
            fs::metadata(candidate)
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .expect("git must be on PATH")
}

fn write_shim(dir: &Path, subcommand: &str, call: usize, after: AfterRelease) {
    let real = real_git().display().to_string();
    let after = match after {
        AfterRelease::RunGit => "",
        AfterRelease::Fail => "  exit 1\n",
    };
    // The subcommand is the first word that is not an option, skipping the
    // values of `-C` and `-c`. The entry file appears by rename, so the test
    // never sees it half-written.
    let script = r#"#!/bin/sh
sub=
skip=
for a in "$@"; do
  if [ -n "$skip" ]; then skip=; continue; fi
  case "$a" in
    -C|-c) skip=1 ;;
    -*) ;;
    *) sub="$a"; break ;;
  esac
done
if [ "$sub" = "@SUB@" ]; then
  call=1
  while ! mkdir "@DIR@/call-$call" 2>/dev/null; do call=$((call + 1)); done
  if [ "$call" -ne @CALL@ ]; then exec "@GIT@" "$@"; fi
  trap 'printf "" > "@DIR@/finished" || :; exec </dev/null >/dev/null 2>/dev/null' EXIT
  echo $$ > "@DIR@/entered.tmp"
  mv "@DIR@/entered.tmp" "@DIR@/entered"
  n=0
  while [ ! -e "@DIR@/release" ]; do
    if [ -e "@DIR@/abandon" ] || [ "$n" -ge 600 ]; then exit 1; fi
    sleep 0.1
    n=$((n + 1))
  done
@AFTER@  "@GIT@" "$@"
  exit $?
fi
exec "@GIT@" "$@"
"#
    .replace("@SUB@", subcommand)
    .replace("@CALL@", &call.to_string())
    .replace("@DIR@", &dir.display().to_string())
    .replace("@AFTER@", after)
    .replace("@GIT@", &real);
    let shim = dir.join("git");
    fs::write(&shim, script).expect("write the git shim");
    fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).expect("make the shim runnable");
}
