use super::*;
use std::fs;

struct Temp(crate::test_process::TestPath);

impl Temp {
    fn new() -> Self {
        let path = crate::test_process::fresh_dir("devscout-module-modes");
        Self(path)
    }

    fn write(&self, name: &str, content: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

#[test]
fn written_path_separators_ac_6_extends_mode_chain_reads_backslash_as_slash() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write("tsconfig.json", r#"{"extends":".\\cfg\\base.json"}"#);
        temp.write(
            "cfg/base.json",
            r#"{"compilerOptions":{"moduleResolution":"node16"}}"#,
        );
        let scopes = read_modes(&InputReader::new(&temp.0), ["src/x.ts"]);
        assert_eq!(scopes.get("src/x.ts").unwrap().mode, Mode::Node16);
    })
}

#[test]
fn module_resolution_ac_1_modes_follow_nearest_declaring_chain() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"NoDe10"}}"#,
        );
        temp.write(
            "apps/a/tsconfig.json",
            r#"{"extends":"./base","compilerOptions":{}}"#,
        );
        temp.write(
            "apps/a/base.json",
            r#"{"compilerOptions":{"moduleResolution":"NoDe16"}}"#,
        );
        temp.write(
            "apps/b/tsconfig.json",
            r#"{"compilerOptions":{"module":"preserve"}}"#,
        );
        let scopes = read_modes(
            &InputReader::new(&temp.0),
            ["apps/a/src/x.ts", "apps/b/x.ts", "apps/c/x.ts"],
        );
        assert_eq!(scopes.get("apps/a/src/x.ts").unwrap().mode, Mode::Node16);
        assert_eq!(scopes.get("apps/b/x.ts").unwrap().mode, Mode::Bundler);
        assert_eq!(scopes.get("apps/c/x.ts").unwrap().mode, Mode::Node10);
    })
}

#[test]
fn module_resolution_ac_1_classic_and_unrecognised_module_do_not_infer_a_mode() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"esnext"}}"#,
        );
        temp.write(
            "apps/a/tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"CLASSIC"}}"#,
        );
        let scopes = read_modes(&InputReader::new(&temp.0), ["apps/a/x.ts", "apps/b/x.ts"]);
        assert_eq!(scopes.get("apps/a/x.ts").unwrap().mode, Mode::Classic);
        assert!(scopes.get("apps/b/x.ts").is_none());
    })
}

#[test]
fn module_resolution_ac_6_refused_option_leaves_chain_without_a_mode() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write(
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"node16"}}"#,
        );
        temp.write(
            "apps/a/tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"nodee"}}"#,
        );
        let scopes = read_modes(&InputReader::new(&temp.0), ["apps/a/x.ts"]);
        assert_eq!(scopes.get("apps/a/x.ts").unwrap().mode, Mode::Node16);
        assert_eq!(
            scopes.refused,
            vec![RefusedConfig {
                file: "apps/a/tsconfig.json".into(),
                field: "compilerOptions.moduleResolution".into()
            }]
        );
    })
}

#[test]
fn written_path_separators_ac_16_the_module_kind_follows_module_then_target() {
    crate::test_process::run_test(None, || {
        let cases = [
            (r#"{"moduleResolution":"bundler"}"#, ModuleKind::CommonJs),
            (
                r#"{"moduleResolution":"bundler","target":"es5"}"#,
                ModuleKind::CommonJs,
            ),
            (
                r#"{"moduleResolution":"bundler","target":"ES2015"}"#,
                ModuleKind::Es,
            ),
            (
                r#"{"moduleResolution":"bundler","target":"es2030"}"#,
                ModuleKind::CommonJs,
            ),
            (
                r#"{"moduleResolution":"bundler","target":null}"#,
                ModuleKind::CommonJs,
            ),
            (
                r#"{"moduleResolution":"bundler","module":"commonjs"}"#,
                ModuleKind::CommonJs,
            ),
            (
                r#"{"moduleResolution":"bundler","module":"node16"}"#,
                ModuleKind::Node,
            ),
            (
                r#"{"moduleResolution":"bundler","module":"preserve"}"#,
                ModuleKind::Preserve,
            ),
            (
                r#"{"moduleResolution":"bundler","module":"amd"}"#,
                ModuleKind::Other,
            ),
        ];
        for (text, expected) in cases {
            let temp = Temp::new();
            temp.write("tsconfig.json", &format!(r#"{{"compilerOptions":{text}}}"#));
            let scopes = read_modes(&InputReader::new(&temp.0), ["src/x.ts"]);
            assert_eq!(
                scopes.get("src/x.ts").unwrap().module_kind,
                expected,
                "{text}"
            );
        }
    })
}

#[test]
fn written_path_separators_ac_16_an_extends_chain_keeps_the_nearest_target() {
    crate::test_process::run_test(None, || {
        let temp = Temp::new();
        temp.write(
            "cfg/base.json",
            r#"{"compilerOptions":{"target":"es2020"}}"#,
        );
        temp.write(
        "tsconfig.json",
        r#"{"extends":"./cfg/base.json","compilerOptions":{"moduleResolution":"bundler","target":null}}"#,
    );
        let scopes = read_modes(&InputReader::new(&temp.0), ["src/x.ts"]);
        assert_eq!(
            scopes.get("src/x.ts").unwrap().module_kind,
            ModuleKind::CommonJs
        );

        let temp = Temp::new();
        temp.write(
            "cfg/base.json",
            r#"{"compilerOptions":{"module":"commonjs"}}"#,
        );
        temp.write(
        "tsconfig.json",
        r#"{"extends":"./cfg/base.json","compilerOptions":{"moduleResolution":"bundler","target":"esnext"}}"#,
    );
        let scopes = read_modes(&InputReader::new(&temp.0), ["src/x.ts"]);
        assert_eq!(
            scopes.get("src/x.ts").unwrap().module_kind,
            ModuleKind::CommonJs
        );

        let temp = Temp::new();
        temp.write("cfg/base.json", r#"{"compilerOptions":{"target":"es5"}}"#);
        temp.write(
        "tsconfig.json",
        r#"{"extends":"./cfg/base.json","compilerOptions":{"moduleResolution":"bundler","module":"esnext"}}"#,
    );
        let scopes = read_modes(&InputReader::new(&temp.0), ["src/x.ts"]);
        assert_eq!(scopes.get("src/x.ts").unwrap().module_kind, ModuleKind::Es);
    })
}
