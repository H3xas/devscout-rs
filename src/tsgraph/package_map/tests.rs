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
    } else {
        vec![]
    }
}

#[test]
fn module_resolution_ac_3_conditions_follow_manifest_order() {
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
}

#[test]
fn package_map_walk_ac_1_matching_conditions_contribute_in_manifest_order() {
    let map = object(&[
        ("import", path("./dist/index.js")),
        ("default", path("./src/index.ts")),
    ]);
    assert_eq!(
        targets(exports(&map, ".", "import", Mode::NodeNext, &[])),
        vec!["./dist/index.js", "./src/index.ts"]
    );
}

#[test]
fn package_map_walk_ac_1_null_and_unmatched_conditions_add_nothing() {
    let map = object(&[
        ("import", OrderedValue::Null),
        ("require", path("./dist/index.cjs")),
        ("default", path("./src/index.ts")),
    ]);
    assert_eq!(
        targets(exports(&map, ".", "import", Mode::NodeNext, &[])),
        vec!["./src/index.ts"]
    );
}

#[test]
fn package_map_walk_ac_1_nested_objects_are_walked_depth_first() {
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
}

#[test]
fn package_map_walk_ac_1_arrays_and_conditions_interleave_in_order() {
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
}

#[test]
fn package_map_walk_ac_1_pattern_value_walks_each_condition() {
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
}

#[test]
fn package_map_walk_ac_1_types_and_custom_conditions() {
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
}

#[test]
fn module_resolution_ac_3_subpath_patterns_and_null_exclusions() {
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
}

#[test]
fn module_resolution_ac_3_node_and_custom_conditions() {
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
}
