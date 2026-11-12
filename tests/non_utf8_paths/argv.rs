use super::*;
use std::process::Stdio;

#[test]
fn non_utf8_paths_ac_6_native_arguments_refuse_before_effects() {
    crate::test_process::run_test(None, || {
        let fx = fixture::Fixture::empty("native-argv");
        let odd = std::ffi::OsString::from_vec(b"bad-\xff".to_vec());
        for args in [
            vec![odd.clone()],
            vec!["--help".into(), odd.clone()],
            vec!["init".into(), odd.clone()],
            vec!["map".into(), odd.clone()],
            vec!["export".into(), "--out".into(), odd],
        ] {
            let out = test_process::devscout_command()
                .args(args)
                .current_dir(&fx.root)
                .env("HOME", &fx.home)
                .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
                .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(2), "{out:?}");
            assert!(out.stdout.is_empty());
            assert_eq!(String::from_utf8(out.stderr).unwrap(), "devscout: arguments must be valid UTF-8; use symbol queries for non-UTF-8 source paths\n");
            assert!(!fx.root.join(".git/scout").exists());
            assert!(!fx.home.join("repos.json").exists());
            assert!(!fx.home.join("content.db").exists());
        }
    })
}

#[test]
fn non_utf8_paths_ac_6_native_program_name_is_safe() {
    crate::test_process::run_test(None, || {
        let fx = fixture::Fixture::empty("native-program");
        let out = test_process::devscout_command()
            .arg0(std::ffi::OsString::from_vec(b"dev-\xff".to_vec()))
            .arg("--version")
            .current_dir(&fx.root)
            .env("HOME", &fx.home)
            .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(String::from_utf8(out.stdout).unwrap().contains("devscout"));
    })
}

#[test]
fn non_utf8_paths_ac_6_batch_does_not_accept_encoded_path_authority() {
    crate::test_process::run_test(None, || {
        use std::io::Write;

        let fx = fixture::Fixture::empty("native-batch");
        let input = concat!(
            "[\"read\",\"\\u0000unix:7372632fff2e6373\",\"--json\"]\n",
            "[\"read\",{\"encoding\":\"unix-bytes\",\"hex\":\"7372632fff2e6373\"}]\n",
        );
        let mut child = test_process::devscout_command()
            .arg("batch")
            .current_dir(&fx.root)
            .env("HOME", &fx.home)
            .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
            .env("SCOUT_EXPERIMENTAL", "batch")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(out.stderr.is_empty());
        let records: Vec<serde_json::Value> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 2);
        for record in records {
            assert_eq!(record["schema_version"], 1);
            assert_eq!(record["exit"], 2);
        }
        assert!(!fx.root.join(".git/scout").exists());
        assert!(!fx.home.join("repos.json").exists());
        assert!(!fx.home.join("content.db").exists());
    })
}
