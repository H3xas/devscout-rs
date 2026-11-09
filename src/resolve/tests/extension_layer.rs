use super::*;

fn line_of(src: &str, needle: &str) -> usize {
    src.lines()
        .position(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("no line holds {needle}"))
        + 1
}

const TUNER: (&str, &str) = (
    "Types/Tuner.cs",
    "namespace App.Types { public class Tuner { } }",
);

fn extensions_from(files: &[(&str, &str)]) -> Vec<(String, usize)> {
    let fragments = fragments_for(files);
    let g = resolve_graph(&no_git_root(), &fragments);
    heuristic_member_edges_from(&g, files.last().expect("a consumer file").0)
        .into_iter()
        .map(|(to, line)| (to.to_string(), line))
        .collect()
}

#[test]
fn extension_layer_ac_5_the_own_namespace_wins_over_a_using_and_over_a_global_using() {
    crate::test_process::run_test(None, || {
        let local = "using App.Types;\nnamespace App.Site { public static class LocalHooks { public static void Tune(this Tuner t) { } } }";
        let distant = "using App.Types;\nnamespace App.Far { public static class DistantHooks { public static void Tune(this Tuner t) { } } }";
        let consumer = "using App.Types;\nusing App.Far;\nnamespace App.Site { public class Site { public void Run(Tuner t) { t.Tune(); } } }";
        let line = line_of(consumer, "t.Tune()");
        assert_eq!(
            extensions_from(&[
                TUNER,
                ("Site/Local.cs", local),
                ("Far/Distant.cs", distant),
                ("Consumers/Site.cs", consumer),
            ]),
            vec![("App.Site.LocalHooks".to_string(), line)],
            "the site's own namespace is read before the compilation unit's usings"
        );

        let global = "global using App.Far;";
        assert_eq!(
            extensions_from(&[
                TUNER,
                ("Site/Local.cs", local),
                ("Far/Distant.cs", distant),
                ("GlobalUsings.cs", global),
                ("Consumers/Site.cs", consumer),
            ]),
            vec![("App.Site.LocalHooks".to_string(), line)],
            "a global using sits at the global level, so the own namespace still wins"
        );
    })
}

#[test]
fn extension_layer_ac_5_the_own_namespace_wins_over_an_enclosing_one_and_an_enclosing_one_over_a_using(
) {
    crate::test_process::run_test(None, || {
        let enclosing = "using App.Types;\nnamespace App.Site { public static class EnclosingHooks { public static void Tune(this Tuner t) { } } }";
        let distant = "using App.Types;\nnamespace App.Far { public static class DistantHooks { public static void Tune(this Tuner t) { } } }";
        let deep = "using App.Types;\nusing App.Far;\nnamespace App.Site.Deep { public class Site { public void Run(Tuner t) { t.Tune(); } } }";
        assert_eq!(
            extensions_from(&[
                TUNER,
                ("Site/Enclosing.cs", enclosing),
                ("Far/Distant.cs", distant),
                ("Consumers/Deep.cs", deep),
            ]),
            vec![(
                "App.Site.EnclosingHooks".to_string(),
                line_of(deep, "t.Tune()")
            )],
            "the enclosing namespace is read before any compilation-unit using"
        );

        let own = "using App.Types;\nnamespace App.Site.Deep { public static class OwnHooks { public static void Tune(this Tuner t) { } } }";
        assert_eq!(
            extensions_from(&[
                TUNER,
                ("Site/Enclosing.cs", enclosing),
                ("Site/Own.cs", own),
                ("Consumers/Deep.cs", deep),
            ]),
            vec![(
                "App.Site.Deep.OwnHooks".to_string(),
                line_of(deep, "t.Tune()")
            )],
            "the own namespace is read before the enclosing one"
        );
    })
}

#[test]
fn extension_layer_ac_5_a_using_in_an_enclosing_block_wins_over_an_outer_class_and_own_wins_over_a_same_level_using(
) {
    crate::test_process::run_test(None, || {
        let outer = "using App.Types;\nnamespace App.Outer { public static class OuterHooks { public static void Tune(this Tuner t) { } } }";
        let imported = "using App.Types;\nnamespace App.Imported { public static class ImportedHooks { public static void Tune(this Tuner t) { } } }";
        let deep = "using App.Types;\nusing App.Outer;\nnamespace App.Outer.Mid { using App.Imported; namespace Deep { public class Site { public void Run(Tuner t) { t.Tune(); } } } }";
        assert_eq!(
        extensions_from(&[
            TUNER,
            ("Outer/Outer.cs", outer),
            ("Imported/Imported.cs", imported),
            ("Consumers/Deep.cs", deep),
        ]),
        vec![("App.Imported.ImportedHooks".to_string(), line_of(deep, "t.Tune()"))],
        "a using declared in an enclosing namespace block is read at that level, before the outer class"
    );

        let distant = "using App.Types;\nnamespace App.Far { public static class DistantHooks { public static void Tune(this Tuner t) { } } }";
        let consumer = "using App.Types;\nnamespace App.Site { using App.Far; public static class LocalHooks { public static void Tune(this Tuner t) { } } public class Site { public void Run(Tuner t) { t.Tune(); } } }";
        assert_eq!(
            extensions_from(&[
                TUNER,
                ("Far/Distant.cs", distant),
                ("Consumers/Site.cs", consumer),
            ]),
            vec![(
                "App.Site.LocalHooks".to_string(),
                line_of(consumer, "t.Tune()")
            )],
            "the own set is read before the same level's using set"
        );
    })
}

#[test]
fn extension_layer_ac_5_a_using_in_a_block_that_does_not_encloses_the_site_admits_nothing() {
    crate::test_process::run_test(None, || {
        let distant = "using App.Types;\nnamespace App.Far { public static class DistantHooks { public static void Tune(this Tuner t) { } } }";
        let consumer = "using App.Types;\nnamespace App.Site { public class Site { public void Run(Tuner t) { t.Tune(); } } }\nnamespace App.Other { using App.Far; }";
        assert!(
        extensions_from(&[
            TUNER,
            ("Far/Distant.cs", distant),
            ("Consumers/Site.cs", consumer),
        ])
        .is_empty(),
        "a directive declared in a namespace block that does not enclose the site is never read for it"
    );
    })
}

#[test]
fn extension_layer_ac_5_two_classes_in_the_deciding_set_earn_no_edge_and_no_farther_set_is_read() {
    crate::test_process::run_test(None, || {
        let two = "using App.Types;\nnamespace App.Site { public static class FirstHooks { public static void Tune(this Tuner t) { } } public static class SecondHooks { public static void Tune(this Tuner t) { } } }";
        let distant = "using App.Types;\nnamespace App.Far { public static class DistantHooks { public static void Tune(this Tuner t) { } } }";
        let consumer = "using App.Types;\nusing App.Far;\nnamespace App.Site { public class Site { public void Run(Tuner t) { t.Tune(); } } }";
        assert!(
        extensions_from(&[
            TUNER,
            ("Site/Two.cs", two),
            ("Far/Distant.cs", distant),
            ("Consumers/Site.cs", consumer),
        ])
        .is_empty(),
        "two classes at the closer level refuse the lookup; the farther single class does not decide it"
    );
    })
}

#[test]
fn extension_layer_ac_5_the_arity_filter_removes_a_closer_candidate_so_the_farther_class_binds() {
    crate::test_process::run_test(None, || {
        let closer = "using App.Types;\nnamespace App.Site { public static class ArityHooks { public static void Tune(this Tuner t, int depth) { } } }";
        let farther = "using App.Types;\nnamespace App.Far { public static class DistantHooks { public static void Tune(this Tuner t) { } } }";
        let consumer = "using App.Types;\nusing App.Far;\nnamespace App.Site { public class Site { public void Run(Tuner t) { t.Tune(); } } }";
        assert_eq!(
        extensions_from(&[
            TUNER,
            ("Site/Closer.cs", closer),
            ("Far/Farther.cs", farther),
            ("Consumers/Site.cs", consumer),
        ]),
        vec![("App.Far.DistantHooks".to_string(), line_of(consumer, "t.Tune()"))],
        "an arity mismatch removes the closer class before the level walk, so the farther class decides"
    );
    })
}

#[test]
fn extension_layer_ac_5_the_argument_guard_withholds_a_closer_class_that_a_farther_class_can_accept(
) {
    crate::test_process::run_test(None, || {
        let closer = "using App.Types;\nnamespace App.Site { public static class GuardHooks { public static void Tune(this Tuner t, string label) { } public static void Poke(this Tuner t, string label) { } } }";
        let farther = "using App.Types;\nnamespace App.Far { public static class DistantHooks { public static void Tune(this Tuner t, int depth) { } } }";
        let consumer = "using App.Types;\nusing App.Far;\nnamespace App.Site { public class Site { public void Run(Tuner t) { t.Tune(5); t.Poke(\"x\"); } } }";
        assert_eq!(
        extensions_from(&[
            TUNER,
            ("Site/Closer.cs", closer),
            ("Far/Farther.cs", farther),
            ("Consumers/Site.cs", consumer),
        ]),
        vec![("App.Site.GuardHooks".to_string(), line_of(consumer, "t.Poke("))],
        "a value argument and a farther candidate withhold the closer class; with no farther candidate the closer one binds"
    );
    })
}

#[test]
fn extension_layer_ac_5_a_static_class_of_the_global_namespace_admits_nothing_at_a_named_site() {
    crate::test_process::run_test(None, || {
        let global = "using App.Types;\npublic static class GlobalHooks { public static void Tune(this Tuner t) { } }";
        let consumer = "using App.Types;\nnamespace App.Site { public class Site { public void Run(Tuner t) { t.Tune(); } } }";
        assert!(
            extensions_from(&[
                TUNER,
                ("Global/Global.cs", global),
                ("Consumers/Site.cs", consumer),
            ])
            .is_empty(),
            "the global level's own set counts only at a site in the global namespace"
        );

        let global_site =
            "using App.Types;\npublic class Site { public void Run(Tuner t) { t.Tune(); } }";
        assert_eq!(
            extensions_from(&[
                TUNER,
                ("Global/Global.cs", global),
                ("Consumers/GlobalSite.cs", global_site),
            ]),
            vec![("GlobalHooks".to_string(), line_of(global_site, "t.Tune()"))],
            "a site in the global namespace does read the global level's own set"
        );
    })
}
