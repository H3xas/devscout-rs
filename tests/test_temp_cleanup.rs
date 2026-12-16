//! Test-owned temporary resources.

mod test_process;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use test_process::{fresh_dir, run_test, TestCommand, TestScope};

#[cfg(windows)]
#[test]
fn test_temp_cleanup_ac_1_windows_readonly_fixture_files_are_removed() {
    run_test(None, || {
        let dir = fresh_dir("readonly");
        let raw = dir.as_path().to_path_buf();
        let path = dir.join("readonly");
        fs::write(&path, "owned").unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        drop(path);
        drop(dir);
        assert!(!raw.exists());
    });
}

#[cfg(windows)]
#[test]
fn test_temp_cleanup_ac_3_windows_junction_keeps_its_external_target() {
    run_test(None, || {
        let outside = fresh_dir("outside");
        fs::write(outside.join("sentinel"), "keep").unwrap();
        let owned = fresh_dir("junction");
        let output = test_process::clean_command("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(owned.join("link"))
            .arg(&outside)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        drop(owned);
        assert_eq!(
            fs::read_to_string(outside.join("sentinel")).unwrap(),
            "keep"
        );
    });
}

#[cfg(windows)]
#[test]
fn test_temp_cleanup_ac_6_windows_environment_names_follow_native_case_rules() {
    use std::os::windows::ffi::OsStringExt;
    let invalid = [(
        OsString::from("devscout_test_keep_failed"),
        OsString::from("invalid"),
    )];
    assert!(test_process::inputs_from(&invalid)
        .unwrap_err()
        .starts_with("test-temp-input-invalid:"));
    assert!(test_process::inherited_name_starts_with(
        OsString::from("git_dir").as_os_str(),
        b"GIT_"
    ));
    let key = OsString::from_wide(&[
        b's' as u16,
        b'c' as u16,
        b'o' as u16,
        b'u' as u16,
        b't' as u16,
        b'_' as u16,
        0xd800,
    ]);
    assert!(test_process::is_inherited_scout_name(&key));
}

#[cfg(windows)]
#[test]
fn test_temp_cleanup_ac_2_windows_exclusive_file_closes_before_removal() {
    use std::os::windows::fs::OpenOptionsExt;
    run_test(None, || {
        let dir = fresh_dir("exclusive-handle");
        let raw = dir.as_path().to_path_buf();
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(dir.join("locked"))
            .unwrap();
        let lease = dir.clone();
        drop(dir);
        assert!(raw.is_dir());
        drop(file);
        drop(lease);
        assert!(!raw.exists());
    });
}

#[cfg(unix)]
#[test]
fn test_temp_cleanup_ac_2_unix_socket_closes_before_removal() {
    run_test(None, || {
        let dir = fresh_dir("socket");
        let raw = dir.as_path().to_path_buf();
        let socket = std::os::unix::net::UnixListener::bind(dir.join("s")).unwrap();
        assert!(raw.is_dir());
        drop(socket);
        drop(dir);
        assert!(!raw.exists());
    });
}

#[test]
fn test_temp_cleanup_ac_1_derived_paths_retain_the_claim() {
    run_test(None, || {
        let dir = fresh_dir("owner");
        let raw = dir.as_path().to_path_buf();
        let child = dir.join("file");
        fs::write(&child, "data").unwrap();
        drop(dir);
        assert_eq!(fs::read_to_string(&child).unwrap(), "data");
        drop(child);
        assert!(!raw.exists());
    });
}

#[test]
fn test_temp_cleanup_ac_1_nested_claim_retains_its_parent() {
    run_test(None, || {
        let (child, parent) = {
            let parent = fresh_dir("parent");
            let raw = parent.as_path().to_path_buf();
            (test_process::claim_dir(parent.join("child")), raw)
        };
        assert!(child.is_dir());
        assert!(parent.is_dir());
        drop(child);
        assert!(!parent.exists());
    });
}

#[test]
fn test_temp_cleanup_ac_2_unstarted_command_and_spawn_failure_release_home() {
    run_test(None, || {
        let command = test_process::devscout_command();
        let home = command.home().unwrap().as_path().to_path_buf();
        assert!(home.is_dir());
        drop(command);
        assert!(!home.exists());

        let mut command =
            TestCommand::new(test_process::clean_command("a-program-that-does-not-exist"));
        let home = command
            .get_envs()
            .find(|(k, _)| *k == "HOME")
            .unwrap()
            .1
            .unwrap()
            .to_os_string();
        assert!(Path::new(&home).is_dir());
        assert!(command.spawn().is_err());
        drop(command);
        assert!(!Path::new(&home).exists());
    });
}

#[test]
fn test_temp_cleanup_ac_2_builder_retains_a_fixture_before_start() {
    run_test(None, || {
        let mut command = test_process::devscout_command();
        let raw = {
            let fixture = fresh_dir("late-fixture");
            command
                .current_dir(&fixture)
                .env("HOME", &fixture)
                .arg("--version");
            fixture.as_path().to_path_buf()
        };
        assert!(raw.is_dir());
        assert!(command.output().unwrap().status.success());
        drop(command);
        assert!(!raw.exists());
    });
}

#[test]
fn test_temp_cleanup_ac_3_reused_command_starts_have_distinct_homes() {
    run_test(None, || {
        let mut command = test_process::devscout_command();
        command.arg("--version");
        let first = command.home().unwrap();
        assert!(command.output().unwrap().status.success());
        assert!(command.output().unwrap().status.success());
        let second = command.home().unwrap();
        assert_ne!(first, second);
        assert!(first.is_dir() && second.is_dir());
        let paths = [
            first.as_path().to_path_buf(),
            second.as_path().to_path_buf(),
        ];
        drop(command);
        drop(first);
        drop(second);
        assert!(paths.iter().all(|p| !p.exists()));
    });
}

#[test]
fn test_temp_cleanup_ac_2_child_retains_home_until_reaped() {
    run_test(None, || {
        let control = fresh_dir("control");
        let mut command = TestCommand::new(test_process::clean_command(
            std::env::current_exe().unwrap(),
        ));
        command
            .args(["--exact", "test_temp_cleanup_child", "--nocapture"])
            .env("CLEANUP_CHILD", "live")
            .env("CLEANUP_CONTROL", &control)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let home = command
            .get_envs()
            .find(|(k, _)| *k == "HOME")
            .unwrap()
            .1
            .unwrap()
            .to_os_string();
        let mut child = command.spawn().unwrap();
        drop(command);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !control.join("ready").exists() {
            assert!(child.try_wait().unwrap().is_none());
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(Path::new(&home).is_dir());
        fs::write(control.join("release"), "").unwrap();
        assert!(child.wait().unwrap().success());
        drop(child);
        assert!(!Path::new(&home).exists());
    });
}

#[test]
fn test_temp_cleanup_ac_3_parallel_claims_keep_collision_and_symlink_targets() {
    run_test(None, || {
        let parent = fresh_dir("claims");
        let wanted = parent.as_path().join("taken");
        fs::write(&wanted, "sentinel").unwrap();
        let scope = TestScope::current();
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let scope = scope.clone();
                let wanted = wanted.clone();
                std::thread::spawn(move || scope.attach(|| test_process::claim_dir(wanted)))
            })
            .collect();
        let claims: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        let paths: std::collections::BTreeSet<_> =
            claims.iter().map(|p| p.as_path().to_path_buf()).collect();
        assert_eq!(paths.len(), 8);
        assert_eq!(fs::read_to_string(&wanted).unwrap(), "sentinel");
        drop(claims);
        assert!(paths.iter().all(|p| !p.exists()));
        #[cfg(unix)]
        {
            let outside = fresh_dir("outside");
            fs::write(outside.join("sentinel"), "keep").unwrap();
            let owned = fresh_dir("link");
            std::os::unix::fs::symlink(&outside, owned.join("link")).unwrap();
            drop(owned);
            assert_eq!(
                fs::read_to_string(outside.join("sentinel")).unwrap(),
                "keep"
            );
        }
    });
}

#[test]
fn test_temp_cleanup_ac_4_parent_outcome_controls_retention() {
    run_test(None, || {
        let root = fresh_dir("subprocesses");
        for keep in [None, Some("0"), Some("1")] {
            for mode in [
                "success", "caught", "expected", "nonzero", "failure", "partial", "early",
                "result", "missing", "mismatch",
            ] {
                let owned = root.join(format!("{}-{mode}", keep.unwrap_or("unset")));
                fs::create_dir(&owned).unwrap();
                let marker = root.join("path");
                let mut command = test_process::clean_command(std::env::current_exe().unwrap());
                command
                    .args(["--exact", "test_temp_cleanup_child", "--nocapture"])
                    .env("CLEANUP_CHILD", mode)
                    .env("CLEANUP_MARKER", &marker)
                    .env("DEVSCOUT_TEST_TMP_ROOT", &owned)
                    .env_remove("DEVSCOUT_TEST_KEEP_FAILED");
                if let Some(value) = keep {
                    command.env("DEVSCOUT_TEST_KEEP_FAILED", value);
                }
                let out = command.output().unwrap();
                let failed = matches!(
                    mode,
                    "failure" | "partial" | "early" | "result" | "missing" | "mismatch"
                );
                assert_eq!(out.status.success(), !failed, "{mode}: {out:?}");
                let path = PathBuf::from(fs::read_to_string(&marker).unwrap());
                let retained = failed && keep == Some("1");
                assert_eq!(path.exists(), retained, "{mode}/{keep:?}: {out:?}");
                assert_eq!(
                    String::from_utf8_lossy(&out.stderr).contains("test-temp-retained:"),
                    retained
                );
            }
        }
    });
}

#[test]
fn test_temp_cleanup_ac_6_inputs_refuse_without_mutation() {
    run_test(None, || {
        let root = fresh_dir("inputs");
        let rootvar = (
            OsString::from("DEVSCOUT_TEST_TMP_ROOT"),
            root.as_os_str().to_os_string(),
        );
        for value in ["", "true", " 1", "2"] {
            let result = test_process::inputs_from(&[
                rootvar.clone(),
                ("DEVSCOUT_TEST_KEEP_FAILED".into(), value.into()),
            ]);
            assert!(result.unwrap_err().starts_with("test-temp-input-invalid:"));
        }
        for value in ["", "relative", "/a-directory-that-does-not-exist"] {
            let result =
                test_process::inputs_from(&[("DEVSCOUT_TEST_TMP_ROOT".into(), value.into())]);
            assert!(result.unwrap_err().starts_with("test-temp-input-invalid:"));
        }
        assert_eq!(
            test_process::inputs_from(&[rootvar]).unwrap().root,
            root.as_path()
        );
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    });
}

#[test]
fn test_temp_cleanup_ac_2_operational_teardown_failure_cannot_pass() {
    run_test(None, || {
        let root = fresh_dir("teardown-failure");
        let owned = root.join("owned");
        fs::create_dir(&owned).unwrap();
        let marker = root.join("path");
        let out = test_process::clean_command(std::env::current_exe().unwrap())
            .args(["--exact", "test_temp_cleanup_child", "--nocapture"])
            .env("CLEANUP_CHILD", "resource")
            .env("CLEANUP_MARKER", &marker)
            .env("DEVSCOUT_TEST_TMP_ROOT", &owned)
            .env("DEVSCOUT_TEST_KEEP_FAILED", "0")
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("injected teardown failure"));
        assert!(Path::new(&fs::read_to_string(marker).unwrap()).is_dir());
    });
}

#[test]
fn test_temp_cleanup_child() {
    let Ok(mode) = std::env::var("CLEANUP_CHILD") else {
        return;
    };
    if mode == "live" {
        let control = PathBuf::from(std::env::var_os("CLEANUP_CONTROL").unwrap());
        fs::write(control.join("ready"), "").unwrap();
        while !control.join("release").exists() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        return;
    }
    let expected = if matches!(mode.as_str(), "expected" | "missing" | "mismatch") {
        Some("expected failure")
    } else {
        None
    };
    let result: Result<(), &str> = run_test(expected, || {
        let dir = fresh_dir("child");
        fs::write(
            std::env::var_os("CLEANUP_MARKER").unwrap(),
            dir.to_str().unwrap(),
        )
        .unwrap();
        if mode == "early" {
            drop(dir);
            panic!("later failure");
        }
        if mode == "partial" {
            panic!("partial construction");
        }
        if mode == "failure" {
            panic!("parent failure");
        }
        if mode == "expected" {
            panic!("expected failure");
        }
        if mode == "mismatch" {
            panic!("different failure");
        }
        if mode == "resource" {
            TestScope::current().resource_failure("injected teardown failure".into());
        }
        if mode == "caught" {
            let _ = std::panic::catch_unwind(|| panic!("caught"));
        }
        if mode == "nonzero" {
            let output = test_process::clean_command(std::env::current_exe().unwrap())
                .arg("--invalid-option")
                .output()
                .unwrap();
            assert!(!output.status.success());
        }
        if mode == "result" {
            return Err("test result failed");
        }
        Ok(())
    });
    result.unwrap();
}
