use super::*;

struct Temp(crate::test_process::TestPath);

impl Temp {
    fn new() -> Self {
        let path = crate::test_process::fresh_dir("devscout-ts-inputs");
        Self(path)
    }

    fn write(&self, rel: &str, content: &str) {
        let path = self.0.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

fn inputs(pairs: &[(&str, &str)]) -> TsInputs {
    TsInputs {
        inputs: pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect(),
    }
}

#[test]
fn ts_config_inputs_ac_1_a_read_records_the_digest_of_the_bytes_it_returns() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write("tsconfig.json", "{\"a\":1}");
        let reader = InputReader::new(&temp.0);
        assert_eq!(
            reader.read_text("tsconfig.json").as_deref(),
            Some("{\"a\":1}")
        );
        temp.write("tsconfig.json", "{\"a\":2}");
        assert_eq!(
            reader.read_text("tsconfig.json").as_deref(),
            Some("{\"a\":1}"),
            "a second reader of one file parses the bytes the first one parsed"
        );
        let recorded = reader.finish();
        assert_eq!(
            recorded,
            inputs(&[("tsconfig.json", &sha256_hex(b"{\"a\":1}"))])
        );
    })
}

#[test]
fn ts_config_inputs_ac_3_a_file_that_is_not_there_is_recorded_only_as_an_extends_target() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write("tsconfig.json", "{}");
        let reader = InputReader::new(&temp.0);
        assert!(reader.read_text("apps/tsconfig.json").is_none());
        assert!(!reader.link_found("apps/web/tsconfig.json", "apps/web/tsconfig.json"));
        assert!(!reader.link_found("base.json", "tsconfig.json"));
        assert!(reader.link_found("tsconfig.json", "apps/tsconfig.json"));
        assert!(!reader.is_file("other/tsconfig.json"));
        assert_eq!(reader.finish(), inputs(&[("base.json", MISSING_INPUT)]));
    })
}

#[test]
fn ts_config_inputs_ac_3_a_missing_mark_never_replaces_a_read() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write("package.json", "{}");
        let reader = InputReader::new(&temp.0);
        assert!(reader.read_text("package.json").is_some());
        reader.missing("package.json");
        reader.missing("pnpm-workspace.yaml");
        assert_eq!(
            reader.finish(),
            inputs(&[
                ("package.json", &sha256_hex(b"{}")),
                ("pnpm-workspace.yaml", MISSING_INPUT),
            ])
        );
    })
}

#[cfg(unix)]
#[test]
fn ts_config_inputs_ac_3_a_file_that_cannot_be_read_is_recorded_as_unreadable() {
    crate::test_process::run_test(None, || {
        use std::os::unix::fs::PermissionsExt;
        let temp = Temp::new();
        temp.write("tsconfig.json", "{}");
        let locked = temp.0.join("tsconfig.json");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&locked).is_ok() {
            // A process that reads any file, such as one run as root, cannot see the refusal.
            return;
        }
        fs::write(temp.0.join("bad.json"), [0xff, 0xfe]).unwrap();
        let reader = InputReader::new(&temp.0);
        assert!(reader.read_text("tsconfig.json").is_none());
        assert!(
            reader.read_text("bad.json").is_none(),
            "bytes that are not UTF-8 parse as nothing"
        );
        assert_eq!(
            reader.finish(),
            inputs(&[
                ("bad.json", &sha256_hex(&[0xff, 0xfe])),
                ("tsconfig.json", UNREADABLE_INPUT),
            ])
        );
    })
}

#[cfg(unix)]
#[test]
fn ts_config_inputs_ac_5_a_linked_file_is_read_and_not_recorded() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write("real.json", "{\"a\":1}");
        std::os::unix::fs::symlink("real.json", temp.0.join("tsconfig.json")).unwrap();
        fs::create_dir_all(temp.0.join("dir.json")).unwrap();
        let reader = InputReader::new(&temp.0);
        assert_eq!(
            reader.read_text("tsconfig.json").as_deref(),
            Some("{\"a\":1}")
        );
        assert!(reader.read_text("dir.json").is_none());
        assert_eq!(reader.finish(), TsInputs::default());
    })
}

#[test]
fn ts_config_inputs_ac_5_no_inputs_and_no_sidecar_agree() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        assert!(!sidecar_differs(&temp.0, &TsInputs::default()));
        write_sidecar(&temp.0, Some(&TsInputs::default())).unwrap();
        assert!(
            !ts_inputs_path(&temp.0).unwrap().exists(),
            "no inputs writes no sidecar"
        );
    })
}

#[test]
fn ts_config_inputs_ac_5_a_written_sidecar_agrees_with_the_same_read() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        let read = inputs(&[("tsconfig.json", "ab")]);
        write_sidecar(&temp.0, Some(&read)).unwrap();
        assert!(!sidecar_differs(&temp.0, &read));
        assert!(sidecar_differs(
            &temp.0,
            &inputs(&[("tsconfig.json", "cd")])
        ));
        assert!(sidecar_differs(&temp.0, &TsInputs::default()));
        write_sidecar(&temp.0, None).unwrap();
        assert!(
            ts_inputs_path(&temp.0).unwrap().exists(),
            "no read leaves the sidecar"
        );
        write_sidecar(&temp.0, Some(&TsInputs::default())).unwrap();
        assert!(
            !ts_inputs_path(&temp.0).unwrap().exists(),
            "a read with no inputs removes it"
        );
    })
}

#[test]
fn ts_config_inputs_ac_6_inputs_with_no_sidecar_differ() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        assert!(sidecar_differs(
            &temp.0,
            &inputs(&[("tsconfig.json", "ab")])
        ));
    })
}

#[test]
fn ts_config_inputs_ac_6_a_sidecar_in_another_shape_differs() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        let path = ts_inputs_path(&temp.0).unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let read = inputs(&[("tsconfig.json", "ab")]);
        for bytes in [
            "",
            "{",
            "[]",
            "{\"inputs\":{\"tsconfig.json\":\"ab\"},\"x\":1}",
        ] {
            fs::write(&path, bytes).unwrap();
            assert!(sidecar_differs(&temp.0, &read), "{bytes:?}");
        }
        fs::remove_file(&path).unwrap();
        assert!(
            sidecar_differs(&temp.0, &read),
            "a sidecar that cannot be read"
        );
    })
}

#[test]
fn ts_config_inputs_ac_4_inputs_above_the_scope_are_recorded_whether_or_not_read() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write("tsconfig.json", "{}");
        temp.write("tsconfig.base.json", "{\"b\":1}");
        temp.write("apps/tsconfig.json", "{\"c\":1}");
        temp.write("apps/web/tsconfig.json", "{\"d\":1}");
        fs::create_dir_all(temp.0.join("lib/tsconfig.json")).unwrap();
        let scope = vec!["apps/web".to_string(), "lib/x".to_string()];
        let read = inputs(&[("tsconfig.json", "ab"), ("shared/base.json", MISSING_INPUT)]);
        let mut out = BTreeMap::new();
        out.insert("App.csproj".to_string(), "ef".to_string());
        record_inputs(&temp.0, &scope, &read, &mut out);
        let expected: BTreeMap<String, String> = [
            ("App.csproj", "ef".to_string()),
            ("apps/tsconfig.json", sha256_hex(b"{\"c\":1}")),
            ("shared/base.json", MISSING_INPUT.to_string()),
            ("tsconfig.base.json", sha256_hex(b"{\"b\":1}")),
            ("tsconfig.json", "ab".to_string()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        assert_eq!(out, expected);
    })
}

#[test]
fn ts_config_inputs_ac_4_a_package_read_records_the_root_manifest_even_when_missing() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write("packages/lib/package.json", "{\"name\":\"@acme/lib\"}");
        temp.write("src/main.ts", "export const a = 1;\n");
        temp.write("tsconfig.json", "{}");
        let read = crate::tsgraph::TsResolution::read(&temp.0, ["src/main.ts"]);
        assert!(
            read.inputs.iter().all(|(rel, _)| rel == "tsconfig.json"),
            "no declared mode reads no package file: {:?}",
            read.inputs
        );

        temp.write(
            "tsconfig.json",
            "{\"compilerOptions\":{\"module\":\"esnext\",\"moduleResolution\":\"bundler\"}}",
        );
        let read = crate::tsgraph::TsResolution::read(&temp.0, ["src/main.ts"]);
        let recorded: BTreeMap<&String, &String> = read.inputs.iter().collect();
        assert_eq!(
            recorded
                .get(&"package.json".to_string())
                .map(|v| v.as_str()),
            Some(MISSING_INPUT),
            "{recorded:?}"
        );
        assert_eq!(
            recorded
                .get(&"packages/lib/package.json".to_string())
                .map(|v| v.as_str()),
            Some(sha256_hex(b"{\"name\":\"@acme/lib\"}").as_str())
        );
    })
}

#[test]
fn ts_config_inputs_ac_3_package_and_array_extends_are_not_inputs() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write(
            "tsconfig.json",
            "{\"extends\":\"@tsconfig/node18/tsconfig.json\",\
         \"compilerOptions\":{\"module\":\"esnext\",\"moduleResolution\":\"bundler\"}}",
        );
        temp.write(
            "package.json",
            "{\"name\":\"root\",\"workspaces\":[\"packages/*\"]}",
        );
        temp.write("packages/lib/package.json", "{\"name\":\"@acme/lib\"}");
        temp.write(
            "packages/lib/tsconfig.json",
            "{\"extends\":[\"./a.json\",\"./b.json\"],\"compilerOptions\":{\"outDir\":\"dist\"}}",
        );
        temp.write("src/main.ts", "export const a = 1;\n");
        temp.write("packages/lib/src/index.ts", "export const b = 1;\n");
        let read = crate::tsgraph::TsResolution::read(
            &temp.0,
            ["src/main.ts", "packages/lib/src/index.ts"],
        );
        let names: Vec<&str> = read.inputs.iter().map(|(rel, _)| rel.as_str()).collect();
        assert_eq!(
            names,
            [
                "package.json",
                "packages/lib/package.json",
                "packages/lib/tsconfig.json",
                "tsconfig.json",
            ],
            "the alias, mode and build-output chains stop at a package or array extends"
        );
    })
}

#[cfg(unix)]
#[test]
fn ts_config_inputs_ac_5_a_linked_tsconfig_above_the_scope_is_not_recorded() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write("shared.json", "{}");
        std::os::unix::fs::symlink("shared.json", temp.0.join("tsconfig.json")).unwrap();
        temp.write("apps/tsconfig.json", "{}");
        let mut out = BTreeMap::new();
        record_inputs(
            &temp.0,
            &["apps/web".to_string()],
            &TsInputs::default(),
            &mut out,
        );
        let expected: BTreeMap<String, String> =
            [("apps/tsconfig.json".to_string(), sha256_hex(b"{}"))].into();
        assert_eq!(out, expected);
    })
}
