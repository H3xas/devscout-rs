use super::*;

// An alias's `namespace` is the level whose lookup it joins, so it must equal
// what a plain using at the same place records and the `namespace` the same
// block's refs record.

fn alias_namespaces(e: &Extraction) -> Vec<(&str, &str, bool)> {
    e.usings
        .iter()
        .filter_map(|u| match u {
            UsingRecord::Alias {
                alias,
                global,
                namespace,
                ..
            } => Some((alias.as_str(), namespace.as_str(), *global)),
            UsingRecord::Plain { .. } => None,
        })
        .collect()
}

fn type_ref_namespace<'a>(e: &'a Extraction, name: &str) -> Option<&'a str> {
    e.refs
        .iter()
        .find(|r| r.kind == "uses-type" && r.name == name)
        .and_then(|r| r.namespace.as_deref())
}

#[test]
fn alias_levels_ac_1_alias_in_a_dotted_namespace_block() {
    let e = extract_src("namespace A.B { using W = X.T; class C { Widget w; } }");
    assert_eq!(alias_namespaces(&e), vec![("W", "A.B", false)]);
    assert_eq!(type_ref_namespace(&e, "Widget"), Some("A.B"));
}

#[test]
fn alias_levels_ac_1_alias_in_nested_namespace_blocks() {
    let e = extract_src("namespace A { namespace B { using W = X.T; class C { Widget w; } } }");
    assert_eq!(alias_namespaces(&e), vec![("W", "A.B", false)]);
    assert_eq!(type_ref_namespace(&e, "Widget"), Some("A.B"));
}

#[test]
fn alias_levels_ac_1_alias_after_a_file_scoped_namespace() {
    let e = extract_src("namespace A.B;\nusing W = X.T;\nclass C { Widget w; }\n");
    assert_eq!(alias_namespaces(&e), vec![("W", "A.B", false)]);
    assert_eq!(type_ref_namespace(&e, "Widget"), Some("A.B"));
}

#[test]
fn alias_levels_ac_1_alias_above_a_file_scoped_namespace_is_at_compilation_unit_level() {
    let e = extract_src("using W = X.T;\nnamespace A.B;\nclass C { Widget w; }\n");
    assert_eq!(alias_namespaces(&e), vec![("W", "", false)]);
    assert_eq!(type_ref_namespace(&e, "Widget"), Some("A.B"));
}

#[test]
fn alias_levels_ac_1_compilation_unit_alias_records_the_empty_namespace() {
    let e = extract_src("using W = X.T;\nnamespace A.B { class C { } }\n");
    assert_eq!(alias_namespaces(&e), vec![("W", "", false)]);
}

#[test]
fn alias_levels_ac_1_global_alias_records_the_empty_namespace() {
    let e = extract_src("global using W = X.T;\nnamespace A.B;\nclass C { }\n");
    assert_eq!(alias_namespaces(&e), vec![("W", "", true)]);
}

#[test]
fn alias_levels_ac_1_sibling_namespace_blocks_keep_their_own_alias() {
    let e = extract_src(
        "namespace A { using W = X.T; class C { Widget w; } }\n\
         namespace B { using V = Y.T; class D { Gadget g; } }\n",
    );
    assert_eq!(
        alias_namespaces(&e),
        vec![("W", "A", false), ("V", "B", false)]
    );
    assert_eq!(type_ref_namespace(&e, "Widget"), Some("A"));
    assert_eq!(type_ref_namespace(&e, "Gadget"), Some("B"));
}

#[test]
fn alias_levels_ac_1_extract_dump_prints_the_alias_namespace_only_when_set() {
    let json = extraction_to_json(&extract_src(
        "using Outer = X.T;\nnamespace A.B { using Inner = Y.T; }\n",
    ));
    let dump: serde_json::Value = serde_json::from_str(&json).expect("dump is JSON");
    assert_eq!(
        dump["usings"],
        serde_json::json!([
            {"alias": "Outer", "target": "X.T", "global": false},
            {"alias": "Inner", "target": "Y.T", "global": false, "namespace": "A.B"},
        ])
    );
}

#[test]
fn alias_levels_ac_1_a_fragment_alias_without_the_key_reads_as_compilation_unit_level() {
    let read: crate::graph::FragUsing =
        serde_json::from_value(serde_json::json!({"alias": "W", "target": "X.T", "global": false}))
            .expect("an alias without a namespace key parses");
    assert_eq!(
        read,
        crate::graph::FragUsing::Alias {
            alias: "W".into(),
            target: "X.T".into(),
            global: false,
            namespace: String::new(),
        }
    );
    let written = serde_json::to_value(&read).unwrap();
    assert_eq!(written.get("namespace"), None);
}
