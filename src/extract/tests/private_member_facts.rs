use super::*;

#[test]
fn private_member_access_ac_2_declarations_and_defaults() {
    let e = extract_src(
        r#"
namespace App;
class Box {
    private int Auto { get; set; }
    private int GetOnly { get; }
    private int Expr => 1;
    int Default { get; }
    private static int Count;
    private const int Limit = 1;
    private readonly int a, b;
    int code;
    public int Public;
    internal int Internal;
    protected int Protected;
    protected internal int Both;
    private protected int Family;
    int IFace.Explicit => 1;
    private int this[int i] => i;
}
struct Value { int code; }
record Item { int Code { get; } }
interface IFace { int Open { get; } private int Secret => 1; }
"#,
    );
    let fragment = crate::graph::fragment_from_extraction(&e);
    let value = serde_json::to_value(&fragment).unwrap();
    let names = |id: &str| {
        value["defs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["id"] == id)
            .unwrap()["privateMembers"]
            .clone()
    };
    assert_eq!(
        names("App.Box"),
        serde_json::json!([
            "Auto", "GetOnly", "Expr", "Default", "Count", "Limit", "a", "b", "code"
        ])
    );
    assert_eq!(names("App.Value"), serde_json::json!(["code"]));
    assert_eq!(names("App.Item"), serde_json::json!(["Code"]));
    assert_eq!(names("App.IFace"), serde_json::json!(["Secret"]));
    let d = find_def(&e, "App.Box").unwrap();
    assert_eq!(d.properties, ["Auto", "GetOnly", "Expr", "Default"]);
    assert!(d.fields.contains(&"Family".to_string()));
    let dump: serde_json::Value = serde_json::from_str(&extraction_to_json(&e)).unwrap();
    assert_eq!(dump["defs"][0]["privateMembers"], names("App.Box"));
}

#[test]
fn private_member_access_ac_2_empty_omitted_and_legacy_default() {
    let f = crate::graph::fragment_from_extraction(&extract_src("class A { public int P; }"));
    let value = serde_json::to_value(&f).unwrap();
    assert!(value["defs"][0].get("privateMembers").is_none());
    let old: crate::graph::Fragment = serde_json::from_value(value.clone()).unwrap();
    assert!(old.defs[0].private_members.is_empty());
    assert_eq!(serde_json::to_value(old).unwrap(), value);
    let mut legacy = serde_json::to_value(crate::graph::fragment_from_extraction(&extract_src(
        "class A { int code; }",
    )))
    .unwrap();
    legacy["defs"][0]
        .as_object_mut()
        .unwrap()
        .remove("privateMembers");
    let old: crate::graph::Fragment = serde_json::from_value(legacy).unwrap();
    assert!(old.defs[0].private_members.is_empty());
    assert_eq!(old.defs[0].fields, ["code"]);
}

#[test]
fn private_member_access_ac_2_names_are_deduplicated() {
    let e = extract_src(
        "class Box { private int a, b; private int a; private int P { get; } private int P => 1; }",
    );
    let value = serde_json::to_value(crate::graph::fragment_from_extraction(&e)).unwrap();
    assert_eq!(
        value["defs"][0]["privateMembers"],
        serde_json::json!(["a", "b", "P"])
    );
}
