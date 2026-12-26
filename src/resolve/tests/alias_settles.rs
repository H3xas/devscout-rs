use super::*;

// A `using` alias names a namespace or a type. An alias whose target the
// graph cannot place therefore names something OUTSIDE the graph, and the
// scored tier must not answer it with a same-named member. Every fixture here
// declares two in-graph `Seal` types that carry the member, so the
// member-name uniqueness pool would have a guess to make if the name ever
// reached it.

const LIVE_AND_OLD: &str = r"
namespace Lib.Live
{
    public class Seal { public void Press() { } public static Seal Make() { return null; } }
}

namespace Lib.Old
{
    public class Seal { public void Press() { } public static Seal Make() { return null; } }
}
";

fn resolve_sources(files: &[(&str, &str)]) -> OwnedValue<Graph> {
    resolve_graph(&no_git_root(), &fragments_for(files))
}

/// No uses-member edge at all leaves `file`, precise or heuristic.
fn assert_no_member_edges(g: &Graph, file: &str) {
    assert!(
        member_edges_from(g, file).is_empty(),
        "precise uses-member edges: {:?}",
        member_edges_from(g, file)
    );
    assert!(
        heuristic_member_edges_from(g, file).is_empty(),
        "heuristic uses-member edges: {:?}",
        heuristic_member_edges_from(g, file)
    );
}

#[test]
fn alias_settles_ac_1_a_case_h_alias_answers_a_bare_receiver() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
using Lib.Live;

namespace App.Host
{
    using Seal = Vendor.Pkg.Seal;

    public class Clerk
    {
        public void Work()
        {
            var seal = new Seal();
            seal.Press();
        }
    }
}
",
            ),
        ]);
        assert_no_member_edges(&g, "App/Clerk.cs");
    })
}

#[test]
fn alias_settles_ac_1_b_alias_answers_a_static_qualifier() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
using Lib.Live;

namespace App.Host
{
    using Seal = Vendor.Pkg.Seal;

    public class Clerk
    {
        public void Work() => Seal.Make();
    }
}
",
            ),
        ]);
        assert_no_member_edges(&g, "App/Clerk.cs");
    })
}

#[test]
fn alias_settles_ac_1_c_alias_answers_a_field_receiver() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
using Lib.Live;

namespace App.Host
{
    using Seal = Vendor.Pkg.Seal;

    public class Clerk
    {
        private Seal _seal;

        public void Work() => _seal.Press();
    }
}
",
            ),
        ]);
        // The read of `_seal` itself is a use of the enclosing type's field.
        assert_eq!(
            member_edges_from(&g, "App/Clerk.cs"),
            vec![("App.Host.Clerk", 12)]
        );
        assert!(heuristic_member_edges_from(&g, "App/Clerk.cs").is_empty());
    })
}

#[test]
fn alias_settles_ac_1_d_block_alias_without_a_plain_using() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
namespace App.Host
{
    using Seal = Vendor.Pkg.Seal;

    public class Clerk
    {
        public void Work()
        {
            var seal = new Seal();
            seal.Press();
        }
    }
}
",
            ),
        ]);
        assert_no_member_edges(&g, "App/Clerk.cs");
    })
}

#[test]
fn alias_settles_ac_1_e_compilation_unit_alias() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
using Seal = Vendor.Pkg.Seal;

namespace App.Host
{
    public class Clerk
    {
        public void Work()
        {
            var seal = new Seal();
            seal.Press();
            Seal.Make();
        }
    }
}
",
            ),
        ]);
        assert_no_member_edges(&g, "App/Clerk.cs");
    })
}

#[test]
fn alias_settles_ac_1_f_renamed_alias() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
using Lib.Live;

namespace App.Host
{
    using Stamp = Vendor.Pkg.Seal;

    public class Clerk
    {
        public void Work()
        {
            var stamp = new Stamp();
            stamp.Press();
            Stamp.Make();
        }
    }
}
",
            ),
        ]);
        assert_no_member_edges(&g, "App/Clerk.cs");
    })
}

#[test]
fn alias_settles_ac_1_g_global_using_alias_in_another_file() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            ("GlobalUsings.cs", "global using Seal = Vendor.Pkg.Seal;\n"),
            (
                "App/Clerk.cs",
                r"
using Lib.Live;

namespace App.Host
{
    public class Clerk
    {
        public void Work()
        {
            var seal = new Seal();
            seal.Press();
        }
    }
}
",
            ),
        ]);
        assert_no_member_edges(&g, "App/Clerk.cs");
    })
}

#[test]
fn alias_settles_ac_2_a_dotted_name_through_an_alias_head() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
using Lib.Live;

namespace App.Host
{
    using Pkg = Vendor.Pkg;

    public class Clerk
    {
        public void Work()
        {
            Pkg.Seal.Make();
            Pkg.Seal seal = new Pkg.Seal();
            seal.Press();
        }
    }
}
",
            ),
        ]);
        assert_no_member_edges(&g, "App/Clerk.cs");
    })
}

#[test]
fn alias_settles_ac_2_b_a_dotted_name_written_in_full_keeps_its_guesses() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
namespace App.Host
{
    public class Clerk
    {
        public void Work() => Vendor.Pkg.Seal.Make();
    }
}
",
            ),
        ]);
        assert_eq!(
        heuristic_member_edges_from(&g, "App/Clerk.cs"),
        vec![("Lib.Live.Seal", 6), ("Lib.Old.Seal", 6)],
        "an unaliased dotted name that finishes external is an unanswered name, and its guesses stay"
    );
    })
}

const NESTED_LIB: &str = r"
namespace Lib.Live
{
    public class Seal { public void Press() { } public static Seal Make() { return null; } }
}

namespace Lib.Old
{
    public class Seal { public void Press() { } public static Seal Make() { return null; } }
}

namespace Lib
{
    public class Outer
    {
        public class Seal
        {
            public void Press() { }
            public static Seal Make() { return null; }
            public class Inner { public static void Make() { } }
        }

        public class Mid { public class Seal { public void Press() { } } }
    }
}

namespace Far.Lib
{
    public class Outer { public class Seal { public static void Make() { } } }
}
";

#[test]
fn alias_settles_ac_3_a_an_alias_to_a_nested_type_written_with_dots_binds_it() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Outer.cs", NESTED_LIB),
            (
                "App/Clerk.cs",
                r"
namespace App.Host
{
    using Seal = Lib.Outer.Seal;

    public class Clerk
    {
        public void Work()
        {
            Seal seal = new Seal();
            seal.Press();
            Seal.Make();
        }
    }
}
",
            ),
        ]);
        assert_eq!(
            type_edge_targets_from(&g, "App/Clerk.cs"),
            vec!["Lib.Outer+Seal"],
            "the declared type binds the nested def the alias spells"
        );
        assert_eq!(
            member_edges_named(&g, "App/Clerk.cs", "Press")
                .into_iter()
                .map(|(to, _)| to)
                .collect::<Vec<_>>(),
            vec!["Lib.Outer+Seal"]
        );
        assert_eq!(
            member_edges_named(&g, "App/Clerk.cs", "Make")
                .into_iter()
                .map(|(to, _)| to)
                .collect::<Vec<_>>(),
            vec!["Lib.Outer+Seal"]
        );
        assert!(heuristic_member_edges_from(&g, "App/Clerk.cs").is_empty());
    })
}

#[test]
fn alias_settles_ac_3_b_an_alias_to_a_deeply_nested_type_binds_it() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Outer.cs", NESTED_LIB),
            (
                "App/Clerk.cs",
                r"
namespace App.Host
{
    using Seal = Lib.Outer.Mid.Seal;

    public class Clerk
    {
        public void Work()
        {
            Seal seal = new Seal();
            seal.Press();
        }
    }
}
",
            ),
        ]);
        assert_eq!(
            member_edges_named(&g, "App/Clerk.cs", "Press")
                .into_iter()
                .map(|(to, _)| to)
                .collect::<Vec<_>>(),
            vec!["Lib.Outer+Mid+Seal"]
        );
        assert!(heuristic_member_edges_from(&g, "App/Clerk.cs").is_empty());
    })
}

#[test]
fn alias_settles_ac_3_c_an_alias_to_a_nested_type_as_a_dotted_head_binds_it() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Outer.cs", NESTED_LIB),
            (
                "App/Clerk.cs",
                r"
namespace App.Host
{
    using Kit = Lib.Outer.Seal;

    public class Clerk
    {
        public void Work() => Kit.Inner.Make();
    }
}
",
            ),
        ]);
        assert_eq!(
            member_edges_named(&g, "App/Clerk.cs", "Make")
                .into_iter()
                .map(|(to, _)| to)
                .collect::<Vec<_>>(),
            vec!["Lib.Outer+Seal+Inner"]
        );
        assert!(heuristic_member_edges_from(&g, "App/Clerk.cs").is_empty());
    })
}

#[test]
fn alias_settles_ac_3_d_an_alias_head_over_a_nested_type_beats_a_same_text_suffix() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Outer.cs", NESTED_LIB),
            (
                "App/Clerk.cs",
                r"
namespace App.Host
{
    using Kit = Lib.Outer;

    public class Clerk
    {
        public void Work() => Kit.Seal.Make();
    }
}
",
            ),
        ]);
        assert_eq!(
            member_edges_named(&g, "App/Clerk.cs", "Make")
                .into_iter()
                .map(|(to, _)| to)
                .collect::<Vec<_>>(),
            vec!["Lib.Outer+Seal"],
            "the nested reading settles the exact def, not the Far.Lib.Outer+Seal suffix match"
        );
        assert!(heuristic_member_edges_from(&g, "App/Clerk.cs").is_empty());
    })
}

#[test]
fn alias_settles_ac_1_h_a_non_ascii_alias_target_settles_the_name() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
using Lib.Live;

namespace App.Host
{
    using Seal = Vendor.Päck.Seal;

    public class Clerk
    {
        public void Work()
        {
            var seal = new Seal();
            seal.Press();
        }
    }
}
",
            ),
        ]);
        assert_no_member_edges(&g, "App/Clerk.cs");
    })
}

const LIB_WITH_BARE_OUTER: &str = r"
namespace Lib.Live
{
    public class Seal { public void Press() { } }
}

namespace Lib.Old
{
    public class Seal { public void Press() { } }
}

namespace Lib
{
    public class Outer { }
}
";

#[test]
fn alias_settles_ac_3_e_an_incomplete_nested_reading_settles_the_name() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Outer.cs", LIB_WITH_BARE_OUTER),
            (
                "App/Clerk.cs",
                r"
namespace App.Host
{
    using Seal = Lib.Outer.Seal;

    public class Clerk
    {
        public void Work()
        {
            var seal = new Seal();
            seal.Press();
        }
    }
}
",
            ),
        ]);
        assert_no_member_edges(&g, "App/Clerk.cs");
    })
}
