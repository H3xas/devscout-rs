use super::*;

// Every parse here runs over UTF-16 text, so a column is two bytes per code
// unit: the comparisons only need points from the same parse.
fn col(units: usize) -> usize {
    units * 2
}

#[test]
fn read_containment_ac_6_a_csharp_type_extent_starts_at_its_attribute_list() {
    let e = extract_src("namespace N;\n[Obsolete]\npublic class Widget { Widget Next; }\n");
    let widget = find_def(&e, "N.Widget").expect("Widget def");
    assert_eq!(widget.line, 2, "the attribute line starts the declaration");
    assert_eq!(widget.extent.start, Point(1, 0));
    assert_eq!(widget.extent.end, Point(2, col(36)));
    let field = e
        .refs
        .iter()
        .find(|r| r.kind == "uses-type" && r.name == "Widget")
        .expect("field type ref");
    assert_eq!(field.at, Some(Point(2, col(22))));
    assert_eq!(field.at.unwrap().line(), field.line);
    assert!(widget.extent.contains(field.at.unwrap()));
}

#[test]
fn read_containment_ac_6_a_csharp_enum_member_has_its_own_extent() {
    let e = extract_src("namespace N { enum Color { Red, Green } }\n");
    let color = find_def(&e, "N.Color").expect("enum def");
    let red = find_def(&e, "N.Color.Red").expect("member def");
    assert_eq!(red.extent.start, Point(0, col(27)));
    assert_eq!(red.extent.end, Point(0, col(30)));
    assert!(color.extent.contains(red.extent.start));
    assert!(color.extent.end > red.extent.end);
}

#[test]
fn read_containment_ac_6_a_csharp_member_reference_records_its_start_point() {
    let e = extract_src("namespace N { class A { void M(B b) { b.Go(); } } }\n");
    let member = e
        .refs
        .iter()
        .find(|r| r.kind == "uses-member")
        .expect("member ref");
    assert_eq!(member.at, Some(Point(0, col(38))));
}

#[test]
fn read_containment_ac_6_a_rust_path_across_lines_records_a_point_per_segment() {
    let fragment = extract_rs_file("fn f() {\n    crate::m::\n        g();\n}\n").fragment;
    let site = fragment
        .sites
        .iter()
        .find(|s| s.path == "crate::m::g")
        .expect("call site");
    assert_eq!(site.at, Some(Point(2, col(8))));
    assert_eq!(
        site.ats,
        vec![Point(1, col(4)), Point(1, col(11)), Point(2, col(8))]
    );
    let item = &fragment.items[0];
    assert_eq!(item.start_at, Some(Point(0, 0)));
    assert_eq!(item.end_at, Some(Point(3, col(1))));
}

#[test]
fn read_containment_ac_6_a_rust_item_extent_starts_at_its_doc_comment() {
    let fragment = extract_rs_file("/// Doc.\n#[inline]\nfn f() { g() }\n").fragment;
    let item = &fragment.items[0];
    assert_eq!(item.line, 1);
    assert_eq!(item.start_at, Some(Point(0, 0)));
    assert_eq!(item.end_at, Some(Point(2, col(14))));
    assert_eq!(fragment.sites[0].at, Some(Point(2, col(9))));
    assert!(
        fragment.sites[0].ats.is_empty(),
        "a one-line path writes no ats"
    );
}

#[test]
fn read_containment_ac_6_typescript_declarations_and_references_record_points() {
    let units = crate::parse::utf16_units(
        "export const a = () => b(), b = () => 1;\nexport function c() { return a() }\n",
    );
    let tree = crate::parse::parse_ts_js(&units, crate::parse::TsGrammar::Typescript).unwrap();
    let f = extract_ts_fragment(tree.root_node(), &crate::parse::utf16_bytes(&units));
    let def = |name: &str| f.defs.iter().find(|d| d.name == name).expect(name);
    assert_eq!(def("a").start_at, Some(Point(0, col(13))));
    assert_eq!(def("a").end_at, Some(Point(0, col(26))));
    assert_eq!(def("b").start_at, Some(Point(0, col(28))));
    assert_eq!(def("c").start_at, Some(Point(1, col(7))));
    let at = |name: &str| f.refs.iter().find(|r| r.name == name).expect(name).at;
    assert_eq!(at("b"), Some(Point(0, col(23))));
    assert_eq!(at("a"), Some(Point(1, col(29))));
}
