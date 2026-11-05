use super::*;

const EXPLICIT_LAST: &str = "namespace App;\n\
    public interface IPick { void Choose(double left, int right); }\n\
    public class Pick : IPick\n\
    {\n\
    \tpublic void Choose(int left, double right) { }\n\
    \tvoid IPick.Choose(double left, int right) { }\n\
    }\n";

const EXPLICIT_FIRST: &str = "namespace App;\n\
    public interface IPick { void Choose(double left, int right); }\n\
    public class Pick : IPick\n\
    {\n\
    \tvoid IPick.Choose(double left, int right) { }\n\
    \tpublic void Choose(int left, double right) { }\n\
    }\n";

#[test]
fn explicit_overloads_ac_6_extractor_marks_the_explicit_position_after_the_lookup_overload() {
    let e = extract_src(EXPLICIT_LAST);
    let d = find_def(&e, "App.Pick").expect("Pick def present");
    assert_eq!(
        d.method_params,
        vec![(
            "Choose".to_string(),
            vec![
                vec!["int".to_string(), "double".to_string()],
                vec!["double".to_string(), "int".to_string()]
            ]
        )],
        "the per-overload table keeps both declarations"
    );
    assert_eq!(
        d.explicit_overloads,
        vec![("Choose".to_string(), vec![1])],
        "the explicit declaration is position 1"
    );
    assert_eq!(d.methods, vec!["Choose"]);
    assert!(d.non_public_methods.is_empty());
}

#[test]
fn explicit_overloads_ac_6_extractor_marks_the_explicit_position_when_declared_first() {
    let e = extract_src(EXPLICIT_FIRST);
    let d = find_def(&e, "App.Pick").expect("Pick def present");
    assert_eq!(
        d.explicit_overloads,
        vec![("Choose".to_string(), vec![0])],
        "the explicit declaration is position 0"
    );
    assert_eq!(
        d.method_params[0].1[0],
        vec!["double".to_string(), "int".to_string()],
        "the marked position holds the explicit declaration's parameters"
    );
}

#[test]
fn explicit_overloads_ac_6_extract_dump_prints_the_mark_last_and_omits_it_when_empty() {
    let e = extract_src(EXPLICIT_LAST);
    let json = extraction_to_json(&e);
    assert!(
        json.contains(
            "      \"explicitOverloads\": {\n        \"Choose\": [\n          1\n        ]\n      }"
        ),
        "extract-dump prints the mark as positions, last in the def: {json}"
    );

    let plain = extract_src("namespace App { public class Bare { public void Go() { } } }");
    let plain_json = extraction_to_json(&plain);
    assert!(
        !plain_json.contains("explicitOverloads"),
        "a def with no explicit overload keeps the base key set"
    );
    let fragment = crate::graph::fragment_from_extraction(&plain);
    let bytes = serde_json::to_string(&fragment).expect("fragment serializes");
    assert!(
        !bytes.contains("explicitOverloads"),
        "and keeps the base fragment bytes"
    );
}

#[test]
fn explicit_overloads_ac_6_marks_align_for_generic_and_base_interface_members() {
    let e = extract_src(
        "namespace App;\n\
         public interface IHandler<T> { void Handle(T item); }\n\
         public interface IBase { void Build(); }\n\
         public interface IDerived : IBase { void IBase.Build() { } }\n\
         public class Worker : IHandler<Widget>\n\
         {\n\
         \tpublic void Handle(Widget item) { }\n\
         \tvoid IHandler<Widget>.Handle(Widget item) { }\n\
         }\n",
    );
    let worker = find_def(&e, "App.Worker").expect("Worker def present");
    assert_eq!(
        worker.explicit_overloads,
        vec![("Handle".to_string(), vec![1])],
        "a generic interface specifier marks its own position"
    );
    let derived = find_def(&e, "App.IDerived").expect("IDerived def present");
    assert_eq!(
        derived.explicit_overloads,
        vec![("Build".to_string(), vec![0])],
        "an interface's explicit base-member implementation is marked too"
    );
    assert!(
        derived.methods.is_empty(),
        "and stays out of the lookup list as before"
    );
}

#[test]
fn explicit_overloads_ac_6_a_def_with_two_explicit_names_keeps_first_declaration_order() {
    let e = extract_src(
        "namespace App;\n\
         public class Both : IA, IB\n\
         {\n\
         \tvoid IB.Second() { }\n\
         \tvoid IA.First() { }\n\
         \tvoid IB.Second(int n) { }\n\
         }\n",
    );
    let d = find_def(&e, "App.Both").expect("Both def present");
    assert_eq!(
        d.explicit_overloads,
        vec![
            ("Second".to_string(), vec![0, 1]),
            ("First".to_string(), vec![0])
        ],
        "names keep first-declaration order and each list is ascending"
    );
}
