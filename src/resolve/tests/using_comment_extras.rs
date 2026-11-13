use super::*;

// A type named through a using directive that carries a comment must bind
// what the directive's clean spelling binds.

fn host(directive: &str, property_type: &str) -> String {
    format!(
        "{directive}\n\nnamespace App;\n\npublic class Host\n{{\n    public {property_type} Prop {{ get; }}\n}}\n"
    )
}

fn type_targets(
    declarations: &[(&str, &str)],
    directive: &str,
    property_type: &str,
) -> Vec<String> {
    let source = host(directive, property_type);
    let mut files: Vec<(&str, &str)> = declarations.to_vec();
    files.push(("App/Host.cs", source.as_str()));
    let g = resolve_graph(&no_git_root(), &fragments_for(&files));
    type_edge_targets_from(&g, "App/Host.cs")
        .into_iter()
        .map(str::to_string)
        .collect()
}

const WIDGET: (&str, &str) = (
    "Widgets/Widget.cs",
    "namespace App.Widgets { public class Widget { } }",
);

const OTHER_WIDGET: (&str, &str) = (
    "Other/Widget.cs",
    "namespace App.Other { public class Widget { } }",
);

#[test]
fn using_comment_extras_ac_3_a_commented_alias_binds_its_target() {
    crate::test_process::run_test(None, || {
        let clean = type_targets(&[WIDGET], "using W = App.Widgets.Widget;", "W");
        assert_eq!(clean, vec!["App.Widgets.Widget"]);
        assert_eq!(
            type_targets(&[WIDGET], "using W = /*c*/ App.Widgets.Widget;", "W"),
            clean
        );
    })
}

#[test]
fn using_comment_extras_ac_3_a_commented_plain_using_picks_its_namespace_over_a_same_named_type() {
    crate::test_process::run_test(None, || {
        let declarations = [WIDGET, OTHER_WIDGET];
        let clean = type_targets(&declarations, "using App.Widgets;", "Widget");
        assert_eq!(clean, vec!["App.Widgets.Widget"]);
        for directive in ["using App.Widgets /*c*/;", "using /*c*/ App.Widgets;"] {
            assert_eq!(
                type_targets(&declarations, directive, "Widget"),
                clean,
                "{directive:?}"
            );
        }
    })
}
