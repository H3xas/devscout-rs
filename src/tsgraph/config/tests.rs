use super::*;
use std::fs;

#[test]
fn module_resolution_ac_7_no_mode_does_not_read_package_manifests() {
    crate::test_process::run_test(None, || {
        let root = crate::test_process::fresh_dir("devscout-inert-config");
        fs::write(root.join("package.json"), "{").unwrap();
        fs::write(
            root.join("tsconfig.json"),
            r#"{"compilerOptions":{"module":"esnext"}}"#,
        )
        .unwrap();
        let (_, config) = read_ts_resolution(&root, ["src/index.ts"]);
        assert!(config.inert());
        assert!(config.packages.is_none());
        assert!(config.refused.is_empty());
    })
}

#[test]
fn module_resolution_ac_6_declared_mode_reads_and_refuses_bad_manifest() {
    crate::test_process::run_test(None, || {
        let root = crate::test_process::fresh_dir("devscout-declared-config");
        fs::write(root.join("package.json"), "{").unwrap();
        fs::write(
            root.join("tsconfig.json"),
            r#"{"compilerOptions":{"moduleResolution":"node16"}}"#,
        )
        .unwrap();
        let (_, config) = read_ts_resolution(&root, ["src/index.ts"]);
        assert!(!config.inert());
        assert_eq!(
            config.refused[0],
            RefusedConfig {
                file: "package.json".into(),
                field: "document".into()
            }
        );
    })
}
