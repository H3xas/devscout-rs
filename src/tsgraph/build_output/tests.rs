use super::*;
use std::fs;

struct Temp(crate::test_process::TestPath);

impl Temp {
    fn new() -> Self {
        let path = crate::test_process::fresh_dir("devscout-build-output");
        Self(path)
    }

    fn write(&self, name: &str, content: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

#[test]
fn written_path_separators_ac_6_extends_build_output_chain_reads_backslash_as_slash() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write(
            "packages/a/tsconfig.json",
            r#"{"extends":".\\cfg\\base.json"}"#,
        );
        temp.write(
            "packages/a/cfg/base.json",
            r#"{"compilerOptions":{"rootDir":"src","outDir":"dist"}}"#,
        );
        let mapping = read_mapping(
            &InputReader::new(&temp.0),
            "packages/a/tsconfig.json",
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(mapping.out_dir, "packages/a/cfg/dist");
        assert_eq!(mapping.root_dir.as_deref(), Some("packages/a/cfg/src"));
    })
}

#[test]
fn written_path_separators_ac_7_out_dir_and_root_dir_read_backslash_as_slash() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write(
            "packages/a/tsconfig.json",
            r#"{"compilerOptions":{"rootDir":".\\src","outDir":".\\dist"}}"#,
        );
        let mapping = read_mapping(
            &InputReader::new(&temp.0),
            "packages/a/tsconfig.json",
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(mapping.out_dir, "packages/a/dist");
        assert_eq!(mapping.root_dir.as_deref(), Some("packages/a/src"));
    })
}

#[test]
fn module_resolution_ac_4_declared_output_maps_to_indexed_source() {
    crate::test_process::run_test(None, || {
        let outputs = BuildOutputs {
            mappings: HashMap::from([(
                "packages/a".into(),
                Mapping {
                    out_dir: "packages/a/dist".into(),
                    root_dir: Some("packages/a/src".into()),
                },
            )]),
            refused: vec![],
        };
        let files = HashSet::from(["packages/a/src/index.ts", "packages/a/dist/index.js"]);
        assert_eq!(
            outputs
                .source("packages/a", "packages/a/dist/index.js", &files)
                .as_deref(),
            Some("packages/a/src/index.ts")
        );
        assert!(outputs
            .source("packages/a", "packages/a/other/index.js", &files)
            .is_none());
        assert!(!outputs.covers("packages/a", "packages/a/other/index.js"));
    })
}

#[test]
fn module_resolution_ac_4_output_extensions_follow_typescript_inputs() {
    crate::test_process::run_test(None, || {
        let outputs = BuildOutputs {
            mappings: HashMap::from([(
                "a".into(),
                Mapping {
                    out_dir: "a/dist".into(),
                    root_dir: Some("a/src".into()),
                },
            )]),
            refused: vec![],
        };
        let files = HashSet::from(["a/src/one.mts", "a/src/two.cts"]);
        assert_eq!(
            outputs.source("a", "a/dist/one.mjs", &files).as_deref(),
            Some("a/src/one.mts")
        );
        assert_eq!(
            outputs.source("a", "a/dist/two.cjs", &files).as_deref(),
            Some("a/src/two.cts")
        );
    })
}

#[test]
fn module_resolution_ac_4_outdir_without_root_reports_missing_mapping() {
    crate::test_process::run_test(None, || {
        let outputs = BuildOutputs {
            mappings: HashMap::from([(
                "a".into(),
                Mapping {
                    out_dir: "a/dist".into(),
                    root_dir: None,
                },
            )]),
            refused: vec![],
        };
        let files = HashSet::from(["a/src/index.ts"]);
        assert!(outputs.covers("a", "a/dist/index.js"));
        assert!(outputs.source("a", "a/dist/index.js", &files).is_none());
    })
}
