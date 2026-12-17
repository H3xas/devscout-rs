//! The manifest writer's cases for the shared exclusive writer. The file lives
//! apart from `manifest.rs` because that file sits at its size-ratchet ceiling.

use super::*;
#[cfg(unix)]
use crate::atomic_file::test_support::plant_symlink;
use crate::atomic_file::test_support::{plant_file, tries, with_candidates};

fn temp_dir(label: &str) -> crate::test_process::TestPath {
    crate::test_process::fresh_dir(&format!("scout-manifest-atomic-{label}"))
}

fn candidates(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let path = manifest_path(root);
    let dir = path
        .parent()
        .expect("the manifest has a parent")
        .to_path_buf();
    (
        path,
        dir.join(".manifest.json.tmp.0"),
        dir.join(".manifest.json.tmp.1"),
    )
}

#[cfg(unix)]
#[test]
fn atomic_write_ac_2_write_manifest_reaches_the_primitive() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("ac2");
        let (path, first, second) = candidates(&root);
        let dir = path.parent().unwrap().to_path_buf();
        fs::create_dir_all(&dir).unwrap();
        let sentinel = dir.join("sentinel.txt");
        plant_file(&sentinel, b"PREEXISTING USER DATA");
        plant_symlink(&first, &sentinel);
        let value = Value::object(vec![("a", Value::string("1"))]);

        let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
            write_manifest(&root, &value)
        });

        result.unwrap();
        assert_eq!(names, vec![first.clone(), second.clone()]);
        assert_eq!(fs::read(&sentinel).unwrap(), b"PREEXISTING USER DATA");
        assert!(fs::symlink_metadata(&first)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read(&path).unwrap(), b"{\n  \"a\": \"1\"\n}");
    })
}

#[test]
fn atomic_write_ac_3_write_manifest_refuses_when_every_name_is_taken() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("ac3");
        let (path, first, second) = candidates(&root);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"earlier bytes").unwrap();
        plant_file(&first, b"one");
        plant_file(&second, b"two");

        let (result, names) = with_candidates(vec![first.clone(), second.clone()], || {
            write_manifest(&root, &Value::object(vec![]))
        });

        let error = result.expect_err("every name is taken");
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(names, vec![first.clone(), second.clone()]);
        assert_eq!(fs::read(&path).unwrap(), b"earlier bytes");
        assert_eq!(fs::read(&first).unwrap(), b"one");
        assert_eq!(fs::read(&second).unwrap(), b"two");
    })
}

#[test]
fn atomic_write_ac_4_a_failed_rename_leaves_no_temporary_file() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("ac4");
        let (path, _, _) = candidates(&root);
        fs::create_dir_all(path.join("child")).unwrap();
        fs::write(path.join("child").join("keep.txt"), b"keep").unwrap();

        let (result, names) = tries(|| write_manifest(&root, &Value::object(vec![])));

        result.expect_err("a rename onto a non-empty directory fails");
        assert_eq!(names.len(), 1);
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty(), "no temporary file is left");
        assert_eq!(
            fs::read(path.join("child").join("keep.txt")).unwrap(),
            b"keep"
        );
    })
}

#[test]
fn atomic_write_ac_5_write_manifest_keeps_pretty_json_without_a_trailing_newline() {
    crate::test_process::run_test(None, || {
        let root = temp_dir("ac5");
        let value = Value::object(vec![("a", Value::string("1"))]);

        write_manifest(&root, &value).unwrap();

        let path = manifest_path(&root);
        assert_eq!(fs::read(&path).unwrap(), b"{\n  \"a\": \"1\"\n}");
    })
}

#[cfg(unix)]
#[test]
fn settings_manifest_ac_6_one_atomic_replace_per_destination() {
    crate::test_process::run_test(None, || {
        for git_root in [false, true] {
            let root = temp_dir("manifest-destination");
            let legacy = legacy_manifest_path(&root);
            if git_root {
                let init = crate::test_process::git_command()
                    .args(["init", "-q"])
                    .current_dir(&root)
                    .output()
                    .unwrap();
                assert!(init.status.success(), "{init:?}");
                super::test_support::write_current_manifest(
                    &root,
                    &Value::object(vec![
                        ("scoped_dirs", Value::array(vec![Value::string(".")])),
                        ("entries", Value::object(vec![])),
                    ]),
                )
                .unwrap();
                fs::create_dir_all(legacy.parent().unwrap()).unwrap();
                plant_symlink(&legacy, &manifest_path(&root));
            }
            fs::write(root.join("appsettings.json"), "{}").unwrap();
            let (result, names) =
                tries(|| crate::mapcmd::map_repo(&root, &[".".into()], Default::default()));
            result.unwrap();
            let publications = names
                .iter()
                .filter(|name| {
                    name.file_name()
                        .and_then(std::ffi::OsStr::to_str)
                        .is_some_and(|name| name.starts_with(".manifest.json.tmp."))
                })
                .count();
            assert_eq!(publications, 1);
            assert_eq!(
                fs::read(&legacy).unwrap(),
                fs::read(manifest_path(&root)).unwrap()
            );
            assert!(fs::read_to_string(&legacy)
                .unwrap()
                .contains("Application settings"));
        }
    })
}
