#![allow(missing_docs)]

#[path = "../src/build_identity.rs"]
mod build_identity;
mod test_process;

use std::fs;
use std::path::Path;

struct Tree(test_process::TestPath);

impl Tree {
    fn new() -> Self {
        let path = test_process::fresh_dir("fragment-build");
        fs::create_dir_all(path.join("src/nested")).unwrap();
        fs::write(path.join("src/nested/input.bin"), [0, 255, 1]).unwrap();
        fs::write(path.join("Cargo.lock"), "lock bytes\n").unwrap();
        Self(path)
    }
    fn identity(&self) -> String {
        build_identity::compute(&self.0).unwrap().digest
    }
}

#[test]
fn release_fragment_cache_ac_1_framed_complete_inputs_are_location_independent() {
    crate::test_process::run_test(None, || {
        let a = Tree::new();
        let b = Tree::new();
        assert_eq!(a.identity(), b.identity());
        let mut previous = a.identity();
        for action in 0..5 {
            match action {
                0 => fs::write(a.0.join("src/nested/empty"), []).unwrap(),
                1 => fs::rename(a.0.join("src/nested/empty"), a.0.join("src/nested/renamed"))
                    .unwrap(),
                2 => fs::write(a.0.join("src/nested/input.bin"), [0, 255, 2]).unwrap(),
                3 => fs::remove_file(a.0.join("src/nested/renamed")).unwrap(),
                _ => fs::write(a.0.join("Cargo.lock"), "changed lock bytes").unwrap(),
            }
            let next = a.identity();
            assert_ne!(previous, next);
            assert_eq!(next.len(), 64);
            assert!(next
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
            previous = next;
        }
        fs::create_dir_all(b.0.join(".git")).unwrap();
        assert_eq!(b.identity(), Tree::new().identity());
        let watched = build_identity::compute(&b.0).unwrap().watched;
        assert!(watched.contains(&b.0.join("src/nested")));
    })
}

#[test]
fn release_fragment_cache_ac_1_order_and_framing_preserve_path_identity() {
    crate::test_process::run_test(None, || {
        let a = Tree::new();
        let b = Tree::new();
        for (root, names) in [(&a.0, ["z", "ab"]), (&b.0, ["ab", "z"])] {
            for name in names {
                fs::write(root.join("src").join(name), name).unwrap();
            }
        }
        assert_eq!(a.identity(), b.identity());
        fs::rename(b.0.join("src/ab"), b.0.join("src/a")).unwrap();
        fs::write(b.0.join("src/a"), "bab").unwrap();
        assert_ne!(a.identity(), b.identity());
    })
}

#[test]
fn release_fragment_cache_ac_5_required_inputs_cannot_be_skipped() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new();
        fs::remove_file(tree.0.join("Cargo.lock")).unwrap();
        let error = build_identity::compute(&tree.0).err().unwrap().to_string();
        assert!(error.contains("Cargo.lock"));
        fs::write(tree.0.join("Cargo.lock"), []).unwrap();
        fs::remove_dir_all(tree.0.join("src")).unwrap();
        assert!(build_identity::compute(&tree.0).is_err());
    })
}

#[cfg(unix)]
#[test]
fn release_fragment_cache_ac_5_unsafe_names_links_and_unreadable_inputs_fail() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let tree = Tree::new();
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::ffi::OsStringExt;
            let bad = tree
                .0
                .join("src")
                .join(std::ffi::OsString::from_vec(vec![255]));
            fs::write(&bad, []).unwrap();
            assert!(build_identity::compute(&tree.0).is_err());
            fs::remove_file(bad).unwrap();
        }
        let unsafe_name = tree.0.join("src/line\nbreak");
        fs::write(&unsafe_name, []).unwrap();
        assert!(build_identity::compute(&tree.0).is_err());
        fs::remove_file(unsafe_name).unwrap();
        let link = tree.0.join("src/link");
        symlink("../Cargo.lock", &link).unwrap();
        assert!(build_identity::compute(&tree.0).is_err());
        fs::remove_file(link).unwrap();
        let input = tree.0.join("src/nested/input.bin");
        fs::set_permissions(&input, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&input).is_err() {
            assert!(build_identity::compute(&tree.0).is_err());
        }
        fs::set_permissions(input, fs::Permissions::from_mode(0o600)).unwrap();
    })
}

fn cargo(root: &Path, args: &[&str]) {
    let out = test_process::clean_command(env!("CARGO"))
        .args(args)
        .current_dir(root)
        .env("RUSTC_WRAPPER", "")
        .env("CARGO_TARGET_DIR", root.join("target"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cargo {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn compiled_identity(root: &Path) -> String {
    cargo(root, &["build", "--offline", "--locked", "--quiet"]);
    let executable = root
        .join("target/debug/identity-fixture")
        .with_extension(std::env::consts::EXE_EXTENSION);
    let out = test_process::clean_command(executable).output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// A file name that the platform can create and the source identity refuses.
fn unsafe_name() -> std::ffi::OsString {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[0xd800])
    }
    #[cfg(not(windows))]
    {
        "unsafe\nname".into()
    }
}

#[test]
fn release_fragment_cache_ac_1_cargo_reruns_in_a_gitless_source_tree() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new();
        let source = Path::new(env!("CARGO_MANIFEST_DIR"));
        fs::copy(source.join("build.rs"), tree.0.join("build.rs")).unwrap();
        fs::copy(
            source.join("src/build_identity.rs"),
            tree.0.join("src/build_identity.rs"),
        )
        .unwrap();
        fs::write(
            tree.0.join("src/main.rs"),
            "fn main() { println!(\"{}\", env!(\"FRAGMENT_BUILD_IDENTITY\")); }\n",
        )
        .unwrap();
        fs::write(tree.0.join("Cargo.toml"), "[package]\nname = \"identity-fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[build-dependencies]\nsha2 = \"=0.11.0\"\n").unwrap();
        fs::copy(source.join("Cargo.lock"), tree.0.join("Cargo.lock")).unwrap();
        cargo(&tree.0, &["build", "--offline", "--quiet"]);
        let mut previous = compiled_identity(&tree.0);
        assert_eq!(previous, tree.identity());
        assert_eq!(previous, compiled_identity(&tree.0));
        assert!(!tree.0.join(".git").exists());
        for action in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(1100));
            match action {
                0 => {
                    fs::create_dir_all(tree.0.join("src/new/deep")).unwrap();
                    fs::write(tree.0.join("src/new/deep/empty"), []).unwrap();
                }
                1 => fs::write(tree.0.join("src/new/deep/empty"), "changed").unwrap(),
                2 => fs::rename(
                    tree.0.join("src/new/deep/empty"),
                    tree.0.join("src/new/deep/renamed"),
                )
                .unwrap(),
                3 => fs::remove_file(tree.0.join("src/new/deep/renamed")).unwrap(),
                4 => {
                    let path = tree.0.join("Cargo.lock");
                    let mut text = fs::read_to_string(&path).unwrap();
                    text.push_str("\n# source identity change\n");
                    fs::write(path, text).unwrap();
                }
                _ => fs::remove_dir_all(tree.0.join("src/new")).unwrap(),
            }
            let next = compiled_identity(&tree.0);
            assert_eq!(next, tree.identity(), "action {action}");
            if action != 5 {
                assert_ne!(previous, next, "action {action}");
            }
            previous = next;
        }
        fs::remove_file(tree.0.join("src/nested/input.bin")).unwrap();
        fs::create_dir(tree.0.join("Cargo.lock.invalid")).unwrap();
        fs::rename(tree.0.join("src/nested"), tree.0.join("src/moved")).unwrap();
        fs::write(tree.0.join("src").join(unsafe_name()), []).unwrap();
        let out = test_process::clean_command(env!("CARGO"))
            .args(["build", "--offline", "--locked"])
            .env("RUSTC_WRAPPER", "")
            .env("CARGO_TARGET_DIR", tree.0.join("target"))
            .current_dir(&tree.0)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("cannot compute fragment build identity")
        );
    })
}
