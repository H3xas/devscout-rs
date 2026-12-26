use super::*;

fn line_of(src: &str, needle: &str) -> usize {
    src.lines()
        .position(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("no line holds {needle}"))
        + 1
}

fn edges_from(src: &str) -> Vec<(String, usize)> {
    let files = fragments_for(&[
        (
            "Core/Source.cs",
            "namespace App.Cast { public class Source { public void Read() { } public void Peek() { } } public class Buffer : Source { public new void Read() { } } }",
        ),
        ("Consumers/Cast.cs", src),
    ]);
    let g = resolve_graph(&no_git_root(), &files);
    let mut edges = member_edges_from(&g, "Consumers/Cast.cs")
        .into_iter()
        .map(|(to, line)| (to.to_string(), line))
        .collect::<Vec<_>>();
    edges.sort();
    edges
}

#[test]
fn as_cast_receiver_ac_2_an_as_typed_local_binds_its_declared_type() {
    crate::test_process::run_test(None, || {
        let src = "\nusing App.Cast;\n\nnamespace App.Consumers;\n\npublic class Cast\n{\n  private Source source = new Buffer();\n\n  public void Run()\n  {\n    var b = source as Buffer;\n    b.Read();\n    b?.Read();\n    b.Peek();\n  }\n}\n";
        let read = line_of(src, "b.Read()");
        let conditional = line_of(src, "b?.Read()");
        let peek = line_of(src, "b.Peek()");
        assert_eq!(
        edges_from(src),
        vec![
            ("App.Cast.Buffer".to_string(), read),
            ("App.Cast.Buffer".to_string(), conditional),
            ("App.Cast.Source".to_string(), peek),
            ("App.Consumers.Cast".to_string(), line_of(src, "source as Buffer")),
        ],
        "an `as` initializer types the local exactly as the cast does: Read binds Buffer, Peek binds the base that declares it"
    );
    })
}

#[test]
fn as_cast_receiver_ac_2_the_as_local_binds_exactly_as_the_cast_local() {
    crate::test_process::run_test(None, || {
        let as_src = "\nusing App.Cast;\n\nnamespace App.Consumers;\n\npublic class Cast\n{\n  private Source source = new Buffer();\n\n  public void Run()\n  {\n    var b = source as Buffer;\n    b.Read();\n    b?.Read();\n    b.Peek();\n  }\n}\n";
        let cast_src = "\nusing App.Cast;\n\nnamespace App.Consumers;\n\npublic class Cast\n{\n  private Source source = new Buffer();\n\n  public void Run()\n  {\n    var b = (Buffer)source;\n    b.Read();\n    b?.Read();\n    b.Peek();\n  }\n}\n";
        assert_eq!(
            edges_from(as_src),
            edges_from(cast_src),
            "every site the `as` local reaches must reach what the cast local reaches"
        );
    })
}

#[test]
fn as_cast_receiver_ac_3_a_bang_receiver_binds_the_type_of_its_base_access() {
    crate::test_process::run_test(None, || {
        let src = "\nusing App.Cast;\n\nnamespace App.Consumers;\n\npublic class Cast\n{\n  private Source source = new Buffer();\n\n  public void Run()\n  {\n    source!.Read();\n    var cast = (Buffer)source;\n    cast!.Read();\n    Buffer declared = source as Buffer;\n    declared!.Read();\n    var inferred = source as Buffer;\n    inferred!.Read();\n  }\n}\n";
        let field = line_of(src, "source!.Read()");
        let cast = line_of(src, "cast!.Read()");
        let declared = line_of(src, "declared!.Read()");
        let inferred = line_of(src, "inferred!.Read()");
        assert_eq!(
            edges_from(src),
            vec![
                ("App.Cast.Buffer".to_string(), cast),
                ("App.Cast.Buffer".to_string(), declared),
                ("App.Cast.Buffer".to_string(), inferred),
                ("App.Cast.Source".to_string(), field),
                ("App.Consumers.Cast".to_string(), field),
                (
                    "App.Consumers.Cast".to_string(),
                    line_of(src, "(Buffer)source")
                ),
                (
                    "App.Consumers.Cast".to_string(),
                    line_of(src, "Buffer declared = source")
                ),
                (
                    "App.Consumers.Cast".to_string(),
                    line_of(src, "var inferred = source")
                ),
            ],
            "the `!` suffix changes no binding: each site binds the type its receiver already had"
        );
    })
}
