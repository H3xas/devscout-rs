//! Native source identity and executable argument boundaries.

#![cfg(unix)]

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use std::fs;
use std::os::unix::ffi::OsStringExt;

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "native invalid-byte filenames require the Linux filesystem job"
)]
fn non_utf8_paths_ac_1_native_ignore_names_are_exact() {
    crate::test_process::run_test(None, || {
        let fx = fixture::Fixture::empty("native-ignore");
        fx.write("keep.ts", "export const kept = 1;\n");
        fx.write("tracked.ts", "export const tracked = 1;\n");
        fs::write(
            fx.root
                .join(std::ffi::OsString::from_vec(b"tracked-\xff.ts".to_vec())),
            "export const trackedNative = 1;\n",
        )
        .unwrap();
        fx.commit_all("initial");
        fs::write(
            fx.root.join(".gitignore"),
            b"ignored-\xff.ts\ngen-\xfe/\ntracked.ts\ntracked-\xff.ts\nartifact-\xff.bin\n",
        )
        .unwrap();
        fs::write(
            fx.root
                .join(std::ffi::OsString::from_vec(b"ignored-\xff.ts".to_vec())),
            "export const hidden = 1;\n",
        )
        .unwrap();
        let dir = fx
            .root
            .join(std::ffi::OsString::from_vec(b"gen-\xfe".to_vec()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("hidden.ts"), "export const hiddenDir = 1;\n").unwrap();
        for (name, body) in [
            (
                b"ignored-\xfe.ts".as_slice(),
                "export const nativeSibling = 1;\n",
            ),
            (
                "ignored-�.ts".as_bytes(),
                "export const literalSibling = 1;\n",
            ),
            (b"gen-\xff/keep.ts", "export const nativeDirectory = 1;\n"),
            (b"artifact-\xff.bin", "ignored bytes"),
        ] {
            let path = fx.root.join(std::ffi::OsString::from_vec(name.to_vec()));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        }
        let ignored = devscout_rs::walk::Ignored::for_scope(&fx.root, &[".".into()]).unwrap();
        assert!(ignored.covers_bytes(b"ignored-\xff.ts"));
        assert!(!ignored.covers_bytes(b"ignored-\xfe.ts"));
        assert!(!ignored.covers_bytes("ignored-�.ts".as_bytes()));
        assert!(ignored.covers_bytes(b"gen-\xfe/sub/hidden.ts"));
        assert!(!ignored.covers_bytes(b"gen-\xff/sub/hidden.ts"));
        assert!(!ignored.covers("tracked.ts"));
        assert!(!ignored.covers_bytes(b"tracked-\xff.ts"));
        let init = fx.run(&["init", "--no-hooks", "--no-map"]);
        assert!(init.status.success(), "{init:?}");
        let map = fx.run(&["map", "."]);
        assert!(map.status.success(), "{map:?}");
        let manifest: serde_json::Value =
            serde_json::from_str(&fx.read(".git/scout/index/manifest.json")).unwrap();
        let entries = manifest["entries"].as_object().unwrap();
        assert_eq!(entries.len(), 6);
        assert!(entries.contains_key("tracked.ts"));
        assert!(entries.contains_key("keep.ts"));
    })
}

#[path = "non_utf8_paths/argv.rs"]
mod argv;

#[path = "non_utf8_paths/matrix.rs"]
mod matrix;

#[path = "non_utf8_paths/publication.rs"]
mod publication;

mod test_process;
