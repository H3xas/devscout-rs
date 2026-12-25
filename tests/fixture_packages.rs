//! Each fixture package builds and tests on its own copy, so a change that
//! breaks the package fails here and not only in a pinned edge set.

mod test_process;

use std::fs;
use std::path::{Path, PathBuf};

fn scratch_dir(label: &str) -> test_process::TestPath {
    test_process::fresh_dir(&format!("scout-fixture-packages-{label}"))
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create copy dir");
    for entry in fs::read_dir(from).expect("read source dir") {
        let entry = entry.expect("source entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("entry type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy source file");
        }
    }
}

/// Copies `source` into a fresh scratch directory and runs its own tests there.
///
/// The nested start gets a target directory of its own, because two builds of
/// the same copy would otherwise hold one Cargo lock.
fn cargo_test_package(package: &str, source: &Path) -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let scratch = scratch_dir(package);
    let copy = scratch.join(package);
    copy_tree(source, &copy);

    let out = test_process::clean_command(cargo)
        .current_dir(&copy)
        .env("CARGO_TARGET_DIR", scratch.join("target"))
        .args(["test", "--offline", "--all-targets"])
        .output()
        .map_err(|error| format!("{package}: cargo test could not start: {error}"))?;

    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "{package}: cargo test --offline --all-targets failed with {}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    ))
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

#[test]
fn fixture_packages_ac_1() {
    crate::test_process::run_test(None, || {
        cargo_test_package("rust-edges", &fixture("rust-edges"))
            .unwrap_or_else(|message| panic!("{message}"));
    })
}

#[test]
fn fixture_packages_ac_2() {
    crate::test_process::run_test(None, || {
        cargo_test_package("rust-targets", &fixture("rust-targets"))
            .unwrap_or_else(|message| panic!("{message}"));
    })
}

#[test]
fn fixture_packages_ac_3() {
    crate::test_process::run_test(None, || {
        let source = scratch_dir("failing-source");
        fs::write(
            source.join("Cargo.toml"),
            "[package]\nname = \"failing-package\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("write manifest");
        fs::create_dir_all(source.join("src")).expect("create src");
        fs::write(
            source.join("src/lib.rs"),
            "#[test]\nfn the_failing_test() {\n    assert_eq!(1, 2);\n}\n",
        )
        .expect("write library");

        let message = cargo_test_package("failing-package", &source)
            .expect_err("a failing package must fail the guard");

        assert!(message.contains("failing-package"), "{message}");
        let exit = if cfg!(windows) {
            "exit code"
        } else {
            "exit status"
        };
        assert!(message.contains(exit), "{message}");
        assert!(message.contains("the_failing_test"), "{message}");
    })
}
