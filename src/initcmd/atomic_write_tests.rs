//! The `init` writers' cases for the shared exclusive writer. The tests call
//! the path-taking helpers, so they never set `HOME` or `SCOUT_REGISTRY`.

use super::registry::write_registry_at;
use super::*;
#[cfg(unix)]
use crate::atomic_file::test_support::plant_symlink;
use crate::atomic_file::test_support::{plant_file, with_candidates};

fn temp_dir(label: &str) -> crate::test_process::TestPath {
    crate::test_process::fresh_dir(&format!("scout-init-atomic-{label}"))
}

fn value() -> manifest::Value {
    manifest::Value::object(vec![("a", manifest::Value::string("1"))])
}

#[cfg(unix)]
#[test]
fn atomic_write_ac_2_write_registry_at_reaches_the_primitive() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac2-registry");
        let target = dir.join("repos.json");
        let first = dir.join(".repos.json.tmp.0");
        let second = dir.join(".repos.json.tmp.1");
        let sentinel = dir.join("sentinel.txt");
        plant_file(&sentinel, b"PREEXISTING USER DATA");
        plant_symlink(&first, &sentinel);

        let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
            write_registry_at(&target, &value())
        });

        result.unwrap();
        assert_eq!(names, vec![first.clone(), second.clone()]);
        assert_eq!(fs::read(&sentinel).unwrap(), b"PREEXISTING USER DATA");
        assert!(fs::symlink_metadata(&first)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read(&target).unwrap(), b"{\n  \"a\": \"1\"\n}\n");
    })
}

#[cfg(unix)]
#[test]
fn atomic_write_ac_2_write_settings_reaches_the_primitive() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac2-settings");
        let target = dir.join("settings.json");
        let first = dir.join(".settings.json.tmp.0");
        let second = dir.join(".settings.json.tmp.1");
        let sentinel = dir.join("sentinel.txt");
        plant_file(&sentinel, b"PREEXISTING USER DATA");
        plant_symlink(&first, &sentinel);

        let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
            write_settings(&target, &value())
        });

        result.unwrap();
        assert_eq!(names, vec![first.clone(), second.clone()]);
        assert_eq!(fs::read(&sentinel).unwrap(), b"PREEXISTING USER DATA");
        assert!(fs::symlink_metadata(&first)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read(&target).unwrap(), b"{\n  \"a\": \"1\"\n}\n");
    })
}

#[cfg(unix)]
#[test]
fn atomic_write_ac_2_backup_settings_reaches_the_primitive() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac2-backup");
        let target = dir.join("settings.json");
        let first = dir.join("settings.json.bak.0");
        let second = dir.join("settings.json.bak.1");
        let sentinel = dir.join("sentinel.txt");
        plant_file(&sentinel, b"PREEXISTING USER DATA");
        plant_symlink(&first, &sentinel);

        let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
            backup_settings(&target, b"original bytes")
        });

        let backup = result.unwrap();
        assert_eq!(names, vec![first.clone(), second.clone()]);
        assert_eq!(backup, second);
        assert_eq!(fs::read(&second).unwrap(), b"original bytes");
        assert_eq!(fs::read(&sentinel).unwrap(), b"PREEXISTING USER DATA");
        assert!(fs::symlink_metadata(&first)
            .unwrap()
            .file_type()
            .is_symlink());
    })
}

#[test]
fn atomic_write_ac_3_write_registry_at_refuses_when_every_name_is_taken() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac3-registry");
        let target = dir.join("repos.json");
        fs::write(&target, b"earlier bytes").unwrap();
        let first = dir.join(".repos.json.tmp.0");
        let second = dir.join(".repos.json.tmp.1");
        plant_file(&first, b"one");
        plant_file(&second, b"two");

        let (result, _) = with_candidates(vec![first.clone(), second.clone()], || {
            write_registry_at(&target, &value())
        });

        let message = result.expect_err("every name is taken");
        assert!(message.contains("every temporary name beside the output is taken"));
        assert_eq!(fs::read(&target).unwrap(), b"earlier bytes");
        assert_eq!(fs::read(&first).unwrap(), b"one");
        assert_eq!(fs::read(&second).unwrap(), b"two");
    })
}

#[test]
fn atomic_write_ac_3_write_settings_refuses_when_every_name_is_taken() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac3-settings");
        let target = dir.join("settings.json");
        fs::write(&target, b"earlier bytes").unwrap();
        let first = dir.join(".settings.json.tmp.0");
        let second = dir.join(".settings.json.tmp.1");
        plant_file(&first, b"one");
        plant_file(&second, b"two");

        let (result, _) = with_candidates(vec![first.clone(), second.clone()], || {
            write_settings(&target, &value())
        });

        let message = result.expect_err("every name is taken");
        assert!(message.contains("every temporary name beside the output is taken"));
        assert_eq!(fs::read(&target).unwrap(), b"earlier bytes");
        assert_eq!(fs::read(&first).unwrap(), b"one");
        assert_eq!(fs::read(&second).unwrap(), b"two");
    })
}

#[test]
fn atomic_write_ac_3_install_hooks_stops_before_the_settings_write() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac3-install");
        let target = dir.join("settings.json");
        let original = b"{\"model\":\"sonnet\"}";
        fs::write(&target, original).unwrap();
        let first = dir.join("settings.json.bak.0");
        let second = dir.join("settings.json.bak.1");
        plant_file(&first, b"one");
        plant_file(&second, b"two");

        let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
            install_hooks_at(target.as_path().to_path_buf(), "/abs/devscout".to_string())
        });

        let message = match result {
            Err(message) => message,
            Ok(_) => panic!("every backup name is taken"),
        };
        assert!(message.contains("every temporary name beside the output is taken"));
        assert_eq!(names, vec![first.clone(), second.clone()]);
        assert_eq!(fs::read(&target).unwrap(), original);
        assert_eq!(fs::read(&first).unwrap(), b"one");
        assert_eq!(fs::read(&second).unwrap(), b"two");
    })
}

#[test]
fn atomic_write_ac_5_write_registry_at_keeps_pretty_json_and_creates_the_parent() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac5-registry");
        let target = dir.join("nested").join("repos.json");

        write_registry_at(&target, &value()).unwrap();

        assert_eq!(fs::read(&target).unwrap(), b"{\n  \"a\": \"1\"\n}\n");
    })
}

#[test]
fn atomic_write_ac_5_write_settings_keeps_pretty_json_and_never_creates_the_parent() {
    crate::test_process::run_test(None, || {
        let dir = temp_dir("ac5-settings");
        let missing = dir.join("missing");
        let target = missing.join("settings.json");

        let result = write_settings(&target, &value());

        assert!(result.is_err(), "a missing parent is a usage-level mistake");
        assert!(!missing.exists(), "the directory stays absent");
    })
}
