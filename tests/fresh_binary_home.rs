//! A devscout start through the shared helper reads and writes no store of
//! the caller, and each start gets an empty `HOME` of its own.

mod test_process;

use std::collections::BTreeMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use test_process::TestCommand;

const CHILD_ROOT: &str = "SCOUT_FRESH_BINARY_HOME_ROOT";
const CHILD_TEST: &str = "fresh_binary_home_ac_3_child";

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-fresh-binary-home-{prefix}")))
        .canonicalize()
        .expect("a temporary directory resolves")
}

fn last_env<'a>(command: &'a TestCommand, name: &OsStr) -> Option<Option<&'a OsStr>> {
    command
        .get_envs()
        .filter(|(key, _)| *key == name)
        .last()
        .map(|(_, value)| value)
}

fn env_value(command: &TestCommand, name: &str) -> OsString {
    last_env(command, OsStr::new(name))
        .flatten()
        .unwrap_or_else(|| panic!("{name} is not set"))
        .to_os_string()
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).expect("read snapshot dir") {
            let entry = entry.expect("snapshot entry");
            let path = entry.path();
            if entry.file_type().expect("entry type").is_dir() {
                pending.push(path);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .expect("snapshot path is under the root")
                    .to_path_buf();
                files.insert(relative, fs::read(&path).expect("read snapshot file"));
            }
        }
    }
    files
}

fn git(dir: &Path, args: &[&str]) -> Output {
    test_process::git_command()
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("git must run")
}

fn git_text(dir: &Path, args: &[&str]) -> String {
    let output = git(dir, args);
    assert!(
        output.status.success(),
        "git {args:?} failed in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("git output is utf-8")
        .trim()
        .to_string()
}

fn committed_repo(dir: &Path) -> String {
    fs::create_dir_all(dir).expect("create repo dir");
    git_text(dir, &["init", "-q"]);
    fs::write(dir.join("marker.txt"), "marker\n").expect("write marker");
    git_text(dir, &["add", "."]);
    git_text(dir, &["commit", "-q", "-m", "marker"]);
    git_text(dir, &["rev-parse", "HEAD"])
}

#[test]
fn fresh_binary_home_ac_1_the_helper_cleans_every_scout_name() {
    crate::test_process::run_test(None, || {
        let mut vars: Vec<(OsString, OsString)> = vec![
            ("SCOUT_REGISTRY".into(), "/decoy/repos.json".into()),
            ("SCOUT_CONTENT_DB".into(), "/decoy/content.db".into()),
            ("SCOUT_TELEMETRY".into(), "1".into()),
            ("SCOUT_EXPERIMENTAL".into(), "1".into()),
            ("XSCOUT_A".into(), "1".into()),
            ("scout_a".into(), "1".into()),
            ("GIT_DIR".into(), "/decoy/.git".into()),
            ("PATH".into(), "/bin".into()),
        ];
        #[cfg(unix)]
        let binary_name = {
            use std::os::unix::ffi::OsStringExt;
            let name = OsString::from_vec(b"SCOUT_\xff".to_vec());
            vars.push((name.clone(), "1".into()));
            name
        };

        let command = test_process::devscout_command_from(&vars);
        for name in [
            "SCOUT_REGISTRY",
            "SCOUT_CONTENT_DB",
            "SCOUT_TELEMETRY",
            "SCOUT_EXPERIMENTAL",
        ] {
            assert_eq!(
                last_env(&command, OsStr::new(name)),
                Some(None),
                "{name} is not removed"
            );
        }
        #[cfg(unix)]
        assert_eq!(
            last_env(&command, &binary_name),
            Some(None),
            "a non-utf-8 SCOUT_ name is not removed"
        );
        for name in ["XSCOUT_A", "PATH"] {
            assert_eq!(
                last_env(&command, OsStr::new(name)),
                None,
                "{name} is touched"
            );
        }
        // Windows gives `scout_a` and `SCOUT_A` one variable, so both must go.
        assert_eq!(
            last_env(&command, OsStr::new("scout_a")),
            cfg!(windows).then_some(None),
            "scout_a follows the native name rules"
        );

        assert_eq!(
            last_env(&command, OsStr::new("GIT_DIR")),
            Some(None),
            "GIT_DIR is not removed"
        );
        for (name, value) in [
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_AUTHOR_NAME", test_process::FIXTURE_NAME),
            ("GIT_AUTHOR_EMAIL", test_process::FIXTURE_EMAIL),
            ("GIT_COMMITTER_NAME", test_process::FIXTURE_NAME),
            ("GIT_COMMITTER_EMAIL", test_process::FIXTURE_EMAIL),
        ] {
            assert_eq!(
                last_env(&command, OsStr::new(name)),
                Some(Some(OsStr::new(value))),
                "{name} carries the wrong value"
            );
        }
    })
}

#[test]
fn fresh_binary_home_ac_2_each_start_has_its_own_home() {
    crate::test_process::run_test(None, || {
        let vars: Vec<(OsString, OsString)> = vec![
            ("HOME".into(), "/caller/home".into()),
            ("SCOUT_REGISTRY".into(), "/caller/repos.json".into()),
            ("SCOUT_CONTENT_DB".into(), "/caller/content.db".into()),
            ("SCOUT_EXPERIMENTAL".into(), "1".into()),
            ("PATH".into(), "/bin".into()),
        ];

        let first_command = test_process::devscout_command_from(&vars);
        let first = env_value(&first_command, "HOME");
        let second_command = test_process::devscout_command_from(&vars);
        let second = env_value(&second_command, "HOME");
        assert_ne!(first, second, "two starts share one HOME");

        let probe = test_process::fresh_dir("scout-fresh-binary-home-probe");
        let temp = probe
            .parent()
            .expect("a claimed directory has a parent")
            .to_path_buf();
        for home in [&first, &second] {
            let path = Path::new(home);
            assert!(
                path.starts_with(&temp),
                "{} is not under the system temporary folder",
                path.display()
            );
            assert!(path.is_dir(), "{} does not exist", path.display());
            assert_eq!(
                fs::read_dir(path).expect("read the temporary HOME").count(),
                0,
                "{} is not empty",
                path.display()
            );
            assert_ne!(
                path,
                Path::new("/caller/home"),
                "a start keeps the HOME of the variable list"
            );
        }

        let mut later = test_process::devscout_command_from(&vars);
        later
            .env("HOME", "/caller/later-home")
            .env("SCOUT_REGISTRY", "/caller/later-repos.json")
            .env("SCOUT_CONTENT_DB", "/caller/later-content.db")
            .env("SCOUT_EXPERIMENTAL", "0");
        for (name, value) in [
            ("HOME", "/caller/later-home"),
            ("SCOUT_REGISTRY", "/caller/later-repos.json"),
            ("SCOUT_CONTENT_DB", "/caller/later-content.db"),
            ("SCOUT_EXPERIMENTAL", "0"),
        ] {
            assert_eq!(
                last_env(&later, OsStr::new(name)),
                Some(Some(OsStr::new(value))),
                "a value set after the helper does not win for {name}"
            );
        }
    })
}

#[test]
fn fresh_binary_home_ac_3_the_caller_stores_stay_as_they_were() {
    crate::test_process::run_test(None, || {
        let base = temp_dir("decoy");
        let decoy_home = base.join("home");
        fs::create_dir_all(&decoy_home).expect("create the decoy HOME");
        fs::write(decoy_home.join("note.txt"), "keep\n").expect("write the decoy note");
        let decoy_registry = base.join("repos.json");
        let decoy_store = base.join("content.db");
        let before = snapshot(&decoy_home);

        let child = test_process::clean_command(env::current_exe().expect("test executable"))
            .args([CHILD_TEST, "--exact", "--nocapture", "--test-threads=1"])
            .env(CHILD_ROOT, &base)
            .env("HOME", &decoy_home)
            .env("SCOUT_REGISTRY", &decoy_registry)
            .env("SCOUT_CONTENT_DB", &decoy_store)
            .stdin(Stdio::null())
            .output()
            .expect("start the child test");

        assert!(
            child.status.success(),
            "the child failed: {}",
            String::from_utf8_lossy(&child.stderr)
        );
        assert_eq!(
            before,
            snapshot(&decoy_home),
            "a test start wrote into the decoy HOME"
        );
        assert!(
            !decoy_registry.exists(),
            "a test start wrote the decoy registry"
        );
        assert!(
            !decoy_store.exists(),
            "a test start wrote the decoy content store"
        );
    })
}

#[test]
fn fresh_binary_home_ac_3_child() {
    crate::test_process::run_test(None, || {
        let Some(root) = env::var_os(CHILD_ROOT) else {
            return;
        };
        let base = PathBuf::from(root);
        let fixture = base.join("fixture");
        committed_repo(&fixture);

        let init = test_process::devscout_command()
            .args(["init", "--no-hooks", "--no-map"])
            .current_dir(&fixture)
            .stdin(Stdio::null())
            .output()
            .expect("devscout must run");
        assert!(
            init.status.success(),
            "init failed: {}",
            String::from_utf8_lossy(&init.stderr)
        );
    })
}
