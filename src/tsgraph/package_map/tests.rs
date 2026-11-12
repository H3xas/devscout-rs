use super::*;
use crate::graph::OrderedMap;

fn object(entries: &[(&str, OrderedValue)]) -> OrderedValue {
    let mut map = OrderedMap::new();
    for (key, value) in entries {
        map.insert((*key).into(), value.clone());
    }
    OrderedValue::Object(map)
}

fn path(value: &str) -> OrderedValue {
    OrderedValue::String(value.into())
}

fn targets(answer: MapMatch) -> Vec<String> {
    if let MapMatch::Targets(targets) = answer {
        targets
            .into_iter()
            .map(|target| target.substituted)
            .collect()
    } else {
        vec![]
    }
}

#[test]
fn module_resolution_ac_3_conditions_follow_manifest_order() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("default", path("./fallback.js")),
            ("import", path("./esm.js")),
        ]);
        assert_eq!(
            targets(exports(&map, ".", "import", Mode::Node16, &[])),
            vec!["./fallback.js", "./esm.js"]
        );
        let reversed = object(&[
            ("import", path("./esm.js")),
            ("default", path("./fallback.js")),
        ]);
        assert_eq!(
            targets(exports(&reversed, ".", "import", Mode::Node16, &[])),
            vec!["./esm.js", "./fallback.js"]
        );
    })
}

#[test]
fn package_map_walk_ac_1_matching_conditions_contribute_in_manifest_order() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("import", path("./dist/index.js")),
            ("default", path("./src/index.ts")),
        ]);
        assert_eq!(
            targets(exports(&map, ".", "import", Mode::NodeNext, &[])),
            vec!["./dist/index.js", "./src/index.ts"]
        );
    })
}

#[test]
fn package_map_walk_ac_1_null_and_unmatched_conditions_add_nothing() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("import", OrderedValue::Null),
            ("require", path("./dist/index.cjs")),
            ("default", path("./src/index.ts")),
        ]);
        assert_eq!(
            targets(exports(&map, ".", "import", Mode::NodeNext, &[])),
            vec!["./src/index.ts"]
        );
    })
}

#[test]
fn package_map_walk_ac_1_nested_objects_are_walked_depth_first() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            (
                "node",
                object(&[
                    ("import", path("./dist/index.js")),
                    ("default", path("./dist/fallback.js")),
                ]),
            ),
            ("default", path("./src/index.ts")),
        ]);
        assert_eq!(
            targets(exports(&map, ".", "import", Mode::NodeNext, &[])),
            vec!["./dist/index.js", "./dist/fallback.js", "./src/index.ts"]
        );
        assert_eq!(
            targets(exports(&map, ".", "import", Mode::Bundler, &[])),
            vec!["./src/index.ts"]
        );
    })
}

#[test]
fn package_map_walk_ac_1_arrays_and_conditions_interleave_in_order() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            (
                "import",
                OrderedValue::Array(vec![path("./dist/a.js"), path("./dist/b.js")]),
            ),
            ("default", path("./src/index.ts")),
        ]);
        assert_eq!(
            targets(exports(&map, ".", "import", Mode::NodeNext, &[])),
            vec!["./dist/a.js", "./dist/b.js", "./src/index.ts"]
        );
    })
}

#[test]
fn package_map_walk_ac_1_pattern_value_walks_each_condition() {
    crate::test_process::run_test(None, || {
        let map = object(&[(
            "./*",
            object(&[
                ("import", path("./dist/*.js")),
                ("default", path("./src/*.ts")),
            ]),
        )]);
        assert_eq!(
            targets(exports(&map, "./feature", "import", Mode::NodeNext, &[])),
            vec!["./dist/feature.js", "./src/feature.ts"]
        );
    })
}

#[test]
fn package_map_walk_ac_1_types_and_custom_conditions() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("types", path("./index.d.ts")),
            ("custom", path("./dist/index.js")),
            ("default", path("./src/index.ts")),
        ]);
        assert_eq!(
            targets(exports(
                &map,
                ".",
                "import",
                Mode::Bundler,
                &["custom".into()]
            )),
            vec!["./dist/index.js", "./src/index.ts"]
        );
    })
}

#[test]
fn module_resolution_ac_3_subpath_patterns_and_null_exclusions() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("./blocked", OrderedValue::Null),
            ("./features/*", path("./src/features/*.js")),
            ("./features/private/*", path("./src/private/*.js")),
        ]);
        assert_eq!(
            targets(exports(
                &map,
                "./features/private/a",
                "import",
                Mode::Bundler,
                &[]
            )),
            vec!["./src/private/a.js"]
        );
        assert!(matches!(
            exports(&map, "./blocked", "import", Mode::Bundler, &[]),
            MapMatch::NoCondition
        ));
        assert!(matches!(
            exports(&map, "./missing", "import", Mode::Bundler, &[]),
            MapMatch::NotMatched
        ));
    })
}

#[test]
fn module_resolution_ac_3_node_and_custom_conditions() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("node", path("./node.js")),
            ("browser", path("./browser.js")),
        ]);
        assert_eq!(
            targets(exports(&map, ".", "import", Mode::NodeNext, &[])),
            vec!["./node.js"]
        );
        assert_eq!(
            targets(exports(
                &map,
                ".",
                "import",
                Mode::Bundler,
                &["browser".into()]
            )),
            vec!["./browser.js"]
        );
        let types = object(&[
            ("types", path("./index.d.ts")),
            ("default", path("./index.js")),
        ]);
        assert_eq!(
            targets(exports(&types, ".", "import", Mode::Bundler, &[])),
            vec!["./index.js"]
        );
    })
}

fn refused_only(answer: MapMatch) -> bool {
    matches!(answer, MapMatch::Targets(targets) if targets.is_empty())
}

#[test]
fn package_map_segments_ac_1_subpath_and_root_string_targets_are_refused() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("./up", path("./../q/secret.ts")),
            ("./inside", path("./src/../src/x.ts")),
            ("./dot", path("./src/./x.ts")),
            ("./lead", path("././src/x.ts")),
            ("./dep", path("./node_modules/dep/x.ts")),
            ("./ok", path("./src/x.ts")),
        ]);
        for subpath in ["./up", "./inside", "./dot", "./lead", "./dep"] {
            assert!(
                refused_only(exports(&map, subpath, "import", Mode::NodeNext, &[])),
                "{subpath}"
            );
        }
        assert_eq!(
            targets(exports(&map, "./ok", "import", Mode::NodeNext, &[])),
            vec!["./src/x.ts"]
        );
        assert!(refused_only(exports(
            &path("./../q/secret.ts"),
            ".",
            "import",
            Mode::Bundler,
            &[]
        )));
    })
}

#[test]
fn package_map_segments_ac_1_pattern_target_is_checked_as_written() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("./up/*", path("./../q/*.ts")),
            ("./in/*", path("./src/*/../x.ts")),
            ("./*", path("./src/*.ts")),
        ]);
        assert!(refused_only(exports(
            &map,
            "./up/secret",
            "import",
            Mode::Bundler,
            &[]
        )));
        assert!(refused_only(exports(
            &map,
            "./in/a",
            "import",
            Mode::Bundler,
            &[]
        )));
        assert_eq!(
            targets(exports(&map, "./x", "import", Mode::Bundler, &[])),
            vec!["./src/x.ts"]
        );
    })
}

#[test]
fn package_map_segments_ac_1_condition_and_array_targets_are_each_checked() {
    crate::test_process::run_test(None, || {
        let conditions = object(&[
            ("import", path("./../q/secret.ts")),
            ("require", path("./src/./index.cjs")),
            ("default", path("./src/index.ts")),
        ]);
        assert_eq!(
            targets(exports(&conditions, ".", "import", Mode::NodeNext, &[])),
            vec!["./src/index.ts"]
        );
        assert_eq!(
            targets(exports(&conditions, ".", "require", Mode::Node16, &[])),
            vec!["./src/index.ts"]
        );
        let array = OrderedValue::Array(vec![
            path("./node_modules/dep/x.ts"),
            object(&[("default", path("./../q/secret.ts"))]),
            path("./src/index.ts"),
        ]);
        assert_eq!(
            targets(exports(&array, ".", "import", Mode::Bundler, &[])),
            vec!["./src/index.ts"]
        );
    })
}

#[test]
fn package_map_segments_ac_1_imports_targets_are_refused() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("#up", path("./../q/secret.ts")),
            ("#ok", path("./src/x.ts")),
        ]);
        assert!(refused_only(imports(
            &map,
            "#up",
            "import",
            Mode::Node16,
            &[]
        )));
        assert_eq!(
            targets(imports(&map, "#ok", "import", Mode::Node16, &[])),
            vec!["./src/x.ts"]
        );
    })
}

#[test]
fn package_map_segments_ac_2_captures_with_refused_segments_give_no_target() {
    crate::test_process::run_test(None, || {
        let map = object(&[("./*", path("./src/*.ts"))]);
        for subpath in [
            "./../../q/secret",
            "./sub/../x",
            "./x/..",
            "./../x",
            "./x/.",
            "./node_modules/dep/x",
        ] {
            assert!(
                refused_only(exports(&map, subpath, "import", Mode::Bundler, &[])),
                "{subpath}"
            );
        }
        let dot_capture = object(&[("./*", path("./*"))]);
        assert!(refused_only(exports(
            &dot_capture,
            "./.",
            "import",
            Mode::Bundler,
            &[]
        )));
        assert_eq!(
            targets(exports(&map, "./sub/x", "import", Mode::Bundler, &[])),
            vec!["./src/sub/x.ts"]
        );
    })
}

#[test]
fn package_map_segments_ac_2_capture_is_checked_for_a_target_without_a_star() {
    crate::test_process::run_test(None, || {
        let map = object(&[("./*", path("./src/index.ts"))]);
        assert!(refused_only(exports(
            &map,
            "./../x",
            "import",
            Mode::Bundler,
            &[]
        )));
        assert_eq!(
            targets(exports(&map, "./y", "import", Mode::Bundler, &[])),
            vec!["./src/index.ts"]
        );
    })
}

#[test]
fn package_map_segments_ac_2_capture_refuses_every_dot_slash_target_of_the_entry() {
    crate::test_process::run_test(None, || {
        let map = object(&[(
            "./*",
            object(&[
                ("import", path("./dist/*.js")),
                ("default", OrderedValue::Array(vec![path("./src/*.ts")])),
            ]),
        )]);
        assert!(refused_only(exports(
            &map,
            "./../x",
            "import",
            Mode::NodeNext,
            &[]
        )));
        let imports_map = object(&[
            ("#src/*", path("./src/*.ts")),
            ("#pkg/*", path("@scope/pkg/*")),
        ]);
        assert!(refused_only(imports(
            &imports_map,
            "#src/../../q/secret",
            "import",
            Mode::Node16,
            &[]
        )));
        assert_eq!(
            targets(imports(
                &imports_map,
                "#pkg/../x",
                "import",
                Mode::Node16,
                &[]
            )),
            vec!["@scope/pkg/../x"]
        );
    })
}

#[test]
fn package_map_segments_ac_4_backslash_separates_segments() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("./up", path("./..\\q\\secret.ts")),
            ("./mixed", path("./src\\.\\x.ts")),
            ("./*", path("./src/*.ts")),
        ]);
        assert!(refused_only(exports(
            &map,
            "./up",
            "import",
            Mode::Bundler,
            &[]
        )));
        assert!(refused_only(exports(
            &map,
            "./mixed",
            "import",
            Mode::Bundler,
            &[]
        )));
        assert!(refused_only(exports(
            &map,
            "./..\\x",
            "import",
            Mode::Bundler,
            &[]
        )));
    })
}

#[test]
fn package_map_segments_ac_4_only_exact_names_are_refused() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("./xy", path("./src/x.y.ts")),
            ("./dx", path("./src/..x.ts")),
            ("./tri", path("./src/.../x.ts")),
            ("./dd", path("./src/x..ts")),
            ("./case", path("./NODE_MODULES/dep/x.ts")),
            ("./empty", path("./src//x.ts")),
            ("./percent", path("./src/%2e%2e/x.ts")),
            ("./dir", path("./src/")),
            ("./*", path("./src/*.ts")),
        ]);
        for (subpath, expected) in [
            ("./xy", "./src/x.y.ts"),
            ("./dx", "./src/..x.ts"),
            ("./tri", "./src/.../x.ts"),
            ("./dd", "./src/x..ts"),
            ("./case", "./NODE_MODULES/dep/x.ts"),
            ("./empty", "./src//x.ts"),
            ("./percent", "./src/%2e%2e/x.ts"),
            ("./dir", "./src/"),
            ("./..x", "./src/..x.ts"),
            ("./x.y", "./src/x.y.ts"),
            ("./Node_Modules/x", "./src/Node_Modules/x.ts"),
            ("./a//b", "./src/a//b.ts"),
            ("./%2e%2e/x", "./src/%2e%2e/x.ts"),
        ] {
            assert_eq!(
                targets(exports(&map, subpath, "import", Mode::Bundler, &[])),
                vec![expected],
                "{subpath}"
            );
        }
    })
}

#[test]
fn package_map_segments_ac_4_capture_root_is_not_a_segment() {
    crate::test_process::run_test(None, || {
        let map = object(&[("#a*", path("./src/*.ts"))]);
        for capture in [
            "//../x",
            "//..",
            "//./x",
            "//node_modules/x",
            "\\\\..\\x",
            "\\/../x",
            "x:",
            "x:..",
            "x:../y",
            "xy://../y",
            "xy://..",
            "a/../b://c/x",
            "a/./b://",
            "file:///c:..",
            "",
            "//\u{e9}/x",
            "\u{e9}://../x",
        ] {
            assert_eq!(
                targets(imports(
                    &map,
                    &format!("#a{capture}"),
                    "import",
                    Mode::Bundler,
                    &[]
                )),
                vec![format!("./src/{capture}.ts")],
                "{capture}"
            );
        }
    })
}

#[test]
fn package_map_segments_ac_4_segments_after_the_capture_root_are_checked() {
    crate::test_process::run_test(None, || {
        let map = object(&[("#a*", path("./src/*.ts"))]);
        for capture in [
            "/../x",
            "/x/./y",
            "//x/../y",
            "\\\\x\\..\\y",
            "x:/../y",
            "x:\\..\\y",
            "Z:/./y",
            "x://../y",
            "1:/../y",
            "xy://../../y",
            "ab://c/../x",
            "file:///c:/../x",
            "file://localhost/c:/../x",
            "file:///c%3a/../x",
            "\u{e9}:/../y",
            "//\u{e9}/../x",
            "\u{e9}://x/../y",
        ] {
            assert!(
                refused_only(imports(
                    &map,
                    &format!("#a{capture}"),
                    "import",
                    Mode::Bundler,
                    &[]
                )),
                "{capture}"
            );
        }
    })
}

#[test]
fn package_map_segments_ac_2_root_of_a_capture_after_a_key_slash_is_not_checked() {
    crate::test_process::run_test(None, || {
        let map = object(&[("./a/*", path("./src/*.ts"))]);
        assert_eq!(
            targets(exports(&map, "./a///../x", "import", Mode::NodeNext, &[])),
            vec!["./src///../x.ts"]
        );
        assert!(refused_only(exports(
            &map,
            "./a///x/../y",
            "import",
            Mode::NodeNext,
            &[]
        )));
    })
}

#[test]
fn package_map_segments_ac_4_target_keeps_its_split_without_a_root() {
    crate::test_process::run_test(None, || {
        let map = object(&[
            ("./u", path("./x://../src/x.ts")),
            ("./w", path(".///../src/x.ts")),
        ]);
        for subpath in ["./u", "./w"] {
            assert!(
                refused_only(exports(&map, subpath, "import", Mode::Bundler, &[])),
                "{subpath}"
            );
        }
    })
}
