//! Invalid records cost caching while the private snapshot still answers.

use super::attribute_tests::{captured, Tree};
use super::fixtures::*;
use super::test_support::Source;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::process::{ExitStatus, Output};

fn output(code: i32, stdout: &[u8], stderr: &[u8]) -> Output {
    Output {
        status: ExitStatus::from_raw(code << 8),
        stdout: stdout.to_vec(),
        stderr: stderr.to_vec(),
    }
}

#[test]
fn attribute_inputs_ac_5_command_three_results() {
    crate::test_process::run_test(None, || {
        assert_eq!(
            super::inputs::system_path(&output(0, b"/etc/gitattributes\n", b"")),
            Some(Some("/etc/gitattributes".into()))
        );
        for stderr in [
            b"usage: git var (-l | <variable>)\n".as_slice(),
            b"warning: confstr failed\nusage: git var (-l | <variable>)\n".as_slice(),
        ] {
            assert_eq!(
                super::inputs::system_path(&output(129, b"", stderr)),
                Some(None)
            );
        }
        for (code, stdout, stderr) in [
            (1, b"".as_slice(), b"error".as_slice()),
            (129, b"".as_slice(), b"unknown variable".as_slice()),
            (129, b"x".as_slice(), b"usage: git var x".as_slice()),
            (0, b"relative\n".as_slice(), b"".as_slice()),
            (0, b"/etc/attributes\nextra\n".as_slice(), b"".as_slice()),
        ] {
            assert_eq!(
                super::inputs::system_path(&output(code, stdout, stderr)),
                None
            );
        }
    })
}

#[test]
fn attribute_inputs_ac_5_system_candidates() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("system");
        let record = captured(&tree);
        let exec = git(&tree.root, &["--exec-path"]);
        let prefix = std::path::Path::new(&exec)
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let body = String::from_utf8(record.encode()).unwrap();
        for path in [
            std::path::PathBuf::from("/etc/gitattributes"),
            prefix.join("etc/gitattributes"),
            prefix.join("share/git-core/gitattributes"),
        ] {
            let hex = super::pair::hex(path.as_os_str().as_encoded_bytes());
            assert!(body.contains(&format!("file {hex} ")), "{}", path.display());
        }
    })
}

#[test]
fn attribute_inputs_ac_5_nosystem_value() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("nosystem");
        tree.warm();
        tree.agrees(&[("GIT_ATTR_NOSYSTEM", "1".into())], Some(Source::Captured));
        let bytes = fs::read(the_copy(&tree.root)).unwrap();
        let body = super::pair::decode(&bytes).unwrap().0;
        assert!(std::str::from_utf8(body)
            .unwrap()
            .contains("env GIT_ATTR_NOSYSTEM "));
    })
}

#[test]
fn attribute_inputs_ac_7_forced_record_refusal() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("forced-record");
        let answer = tree.agrees(
            &[("SCOUT_ATTRIBUTE_FORCE_RECORD", "1".into())],
            Some(Source::Refused),
        );
        assert!(answer.private);
        assert!(copies(&tree.root).is_empty());
    })
}

#[test]
fn attribute_inputs_ac_7_shim_failures() {
    crate::test_process::run_test(None, || {
        let real = super::inputs::executable(&|key| std::env::var_os(key)).unwrap();
        for script in [
            "exit 1",
            "printf 'malformed'",
            "printf 'blob:HEAD:config\\000core.eol\\ncrlf\\000'",
        ] {
            let tree = Tree::new("shim");
            let dir = scratch("shim-bin");
            let shim = dir.join("git");
            fs::write(&shim, format!("#!/bin/sh\nfor arg in \"$@\"; do\nif [ \"$arg\" = --show-origin ]; then\n{script}\nexit 0\nfi\ndone\nexec '{}' \"$@\"\n", real.display())).unwrap();
            fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
            let path = std::env::join_paths(
                std::iter::once(dir.as_path().to_path_buf())
                    .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
            )
            .unwrap();
            tree.agrees(&[("PATH", path)], Some(Source::Refused));
            assert!(copies(&tree.root).is_empty());
        }
    })
}

#[test]
fn attribute_inputs_ac_7_tree_attribute_sources() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("attr-tree");
        tree.warm();
        tree.agrees(&[("GIT_ATTR_SOURCE", "HEAD".into())], Some(Source::Refused));
        assert!(copies(&tree.root).is_empty());
        git(&tree.root, &["config", "attr.tree", "HEAD"]);
        tree.agrees(&[], Some(Source::Refused));
        assert!(copies(&tree.root).is_empty());
    })
}

#[test]
fn attribute_inputs_ac_7_unreadable_input() {
    crate::test_process::run_test(None, || {
        if std::env::var("USER").as_deref() == Ok("root") {
            return;
        }
        let tree = Tree::new("unreadable-input");
        let info = tree.root.join(".git/info");
        fs::set_permissions(&info, fs::Permissions::from_mode(0o000)).unwrap();
        let answer = tree.run(false, &[]);
        let shared = tree.run(true, &[]);
        fs::set_permissions(&info, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(answer.private);
        assert_eq!(answer.source, Some(Source::Refused));
        assert_eq!(answer.paths, shared.paths);
        assert!(copies(&tree.root).is_empty());
    })
}

#[test]
fn attribute_inputs_ac_7_unreadable_pairs() {
    crate::test_process::run_test(None, || {
        for kind in ["cut", "digest", "magic", "version", "record"] {
            let tree = Tree::new(kind);
            tree.warm();
            let path = the_copy(&tree.root);
            let mut bytes = fs::read(&path).unwrap();
            match kind {
                "cut" => {
                    bytes.pop();
                }
                "digest" => {
                    let at = bytes.iter().position(|b| *b == b'\n').unwrap() + 10;
                    bytes[at] ^= 1;
                }
                "magic" => bytes[0] = b'x',
                "version" => bytes[18] = b'2',
                "record" => {
                    let (body, index) = super::pair::decode(&bytes).unwrap();
                    let mut body = body.to_vec();
                    body.extend_from_slice(b"unknown\n");
                    bytes = super::pair::encode(&body, index);
                }
                _ => unreachable!(),
            }
            fs::write(&path, bytes).unwrap();
            tree.agrees(&[], Some(Source::Refused));
            assert!(copies(&tree.root).is_empty(), "{kind}");
        }
    })
}

#[test]
fn attribute_inputs_ac_7_bad_shared_index_with_pair() {
    crate::test_process::run_test(None, || {
        let root = split_repo("bad-shared-pair");
        assert!(matches!(
            private(&root, None),
            super::Outcome::Private(Ok(_))
        ));
        let shared = shared_indexes(&root).pop().unwrap();
        let mut bytes = fs::read(&shared).unwrap();
        bytes[12 + 8] ^= 0xFF;
        let replacement = root.join(".git/replacement");
        fs::write(&replacement, bytes).unwrap();
        fs::rename(replacement, shared).unwrap();
        let answer = private(&root, None);
        assert_eq!(
            answer,
            super::Outcome::Private(crate::freshness::status::shared_status_paths(
                &root,
                &all(),
                None
            ))
        );
        assert_eq!(super::test_support::take_source(), Some(Source::Refused));
        assert!(copies(&root).is_empty());
    })
}

#[test]
fn attribute_inputs_ac_7_pair_and_record_round_trip() {
    crate::test_process::run_test(None, || {
        let tree = Tree::new("record-roundtrip");
        let record = captured(&tree);
        let body = record.encode();
        assert_eq!(super::inputs::Record::decode(&body), Some(record));
        let index = fs::read(tree.root.join(".git/index")).unwrap();
        let bytes = super::pair::encode(&body, &index);
        assert_eq!(
            super::pair::decode(&bytes),
            Some((body.as_slice(), index.as_slice()))
        );
        for len in 0..bytes.len() {
            assert!(super::pair::decode(&bytes[..len]).is_none());
        }
        let mut long = bytes;
        long.push(0);
        assert!(super::pair::decode(&long).is_none());
        for listing in [
            b"file:.git/config\0core.eol\nlf".as_slice(),
            b"blob:HEAD:x\0core.eol\nlf\0".as_slice(),
            b"command line:\0core.eol\nlf\0".as_slice(),
        ] {
            assert!(super::listing::parse(listing, &tree.root, false).is_none());
        }
    })
}

#[test]
fn attribute_inputs_ac_7_pair_cannot_be_read() {
    crate::test_process::run_test(None, || {
        if std::env::var("USER").as_deref() == Ok("root") {
            return;
        }
        let tree = Tree::new("unreadable-pair");
        tree.warm();
        let pair = the_copy(&tree.root);
        fs::set_permissions(&pair, fs::Permissions::from_mode(0o000)).unwrap();
        tree.agrees(&[], Some(Source::Refused));
        assert!(copies(&tree.root).is_empty());
    })
}
