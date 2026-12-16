use super::*;
fn root() -> crate::test_process::TestPath {
    crate::test_process::fresh_dir("project-inputs")
}

#[test]
fn transport_usings_ac_5_shared_bytes_and_recertification() {
    crate::test_process::run_test(None, || {
        let root = root();
        fs::write(root.join("Shared.props"), b"first").unwrap();
        let mut inputs = ProjectInputSnapshot::new(&root).unwrap();
        let first = inputs.read("Shared.props");
        fs::write(root.join("Shared.props"), b"later").unwrap();
        assert_eq!(inputs.read("Shared.props"), first);
        let mut digests = BTreeMap::new();
        inputs.record(&mut digests);
        assert_eq!(digests["Shared.props"], sha256_hex(b"first"));
        assert!(inputs.certify().is_err());
    })
}

#[test]
fn transport_usings_ac_5_missing_input_appearance_is_not_certifiable() {
    crate::test_process::run_test(None, || {
        let root = root();
        let mut inputs = ProjectInputSnapshot::new(&root).unwrap();
        assert_eq!(inputs.read("Flag.txt"), Observation::Missing);
        assert!(inputs.certify().is_ok());
        fs::write(root.join("Flag.txt"), b"present").unwrap();
        assert!(inputs.certify().is_err());
    })
}

#[test]
fn transport_usings_ac_4_symlinks_and_escaping_paths_are_excluded() {
    crate::test_process::run_test(None, || {
        let root = root();
        let mut inputs = ProjectInputSnapshot::new(&root).unwrap();
        inputs.begin_evaluation();
        assert_eq!(inputs.read_evaluation("../outside"), Observation::Excluded);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("absent", root.join("link")).unwrap();
            assert_eq!(inputs.read_evaluation("link"), Observation::Excluded);
        }
        inputs.finish_evaluation(false);
        assert!(inputs.certify().is_ok());
        let mut digests = BTreeMap::new();
        inputs.record(&mut digests);
        assert!(digests.is_empty());
    })
}

#[test]
fn transport_usings_ac_5_readers_must_agree_even_when_the_file_is_restored() {
    crate::test_process::run_test(None, || {
        let root = root();
        let path = root.join("Shared.props");
        fs::write(&path, b"first").unwrap();
        let mut inputs = ProjectInputSnapshot::new(&root).unwrap();
        inputs.read("Shared.props");
        fs::write(&path, b"later").unwrap();
        let mut other_inputs =
            BTreeMap::from([("Shared.props".into(), sha256_hex(&fs::read(&path).unwrap()))]);
        fs::write(&path, b"first").unwrap();
        assert!(inputs.certify().is_ok());
        let before = other_inputs.clone();
        assert!(inputs.record_for_map(&mut other_inputs).is_err());
        assert_eq!(other_inputs, before);
    })
}

#[test]
fn transport_usings_ac_5_ignore_policy_change_refuses_certification() {
    crate::test_process::run_test(None, || {
        for changed in [".gitignore", ".git/info/exclude", ".git/index"] {
            let root = root();
            let git = |args: &[&str]| {
                let output = crate::test_process::git_command()
                    .current_dir(&root)
                    .args(args)
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{output:?}");
            };
            git(&["init", "-q"]);
            let mut inputs = ProjectInputSnapshot::new(&root).unwrap();
            inputs.begin_evaluation();
            assert_eq!(
                inputs.read_evaluation("nearby/Local.props"),
                Observation::Missing
            );
            inputs.finish_evaluation(true);
            if changed == ".git/index" {
                fs::write(root.join("Other.props"), "<Project/>").unwrap();
                git(&["add", "Other.props"]);
            } else {
                fs::write(root.join(changed), "/nearby/Local.props\n").unwrap();
            }
            assert!(inputs.certify().is_err(), "{changed}");
        }
    })
}
