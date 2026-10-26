use super::*;

// C# tries a `using` alias at the namespace level that declares it: after the
// enclosing types, and at that level after its own types and before its plain
// usings. An alias applies only in the block that declares it and in the
// blocks nested in it. Every fixture declares at least two same-named types,
// so the graph-wide unique-name fallback can never be the step that answers.

const LIVE_AND_OLD: &str = r"
namespace Lib.Live
{
    public class Seal { public void Press() { } }
}

namespace Lib.Old
{
    public class Seal { public void Press() { } }
}
";

/// The precise `uses-member` targets of `member` from `file`, in line order.
fn targets(g: &Graph, file: &str, member: &str) -> Vec<String> {
    let mut edges = member_edges_named(g, file, member);
    edges.sort_by_key(|&(_, line)| line);
    edges.into_iter().map(|(to, _)| to.to_string()).collect()
}

fn resolve_sources(files: &[(&str, &str)]) -> OwnedValue<Graph> {
    resolve_graph(&no_git_root(), &fragments_for(files))
}

#[test]
fn alias_levels_ac_2_a_sibling_block_alias_does_not_reach_the_site_block() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Shadowing.cs",
                r"
namespace App.Host
{
    using Lib;

    public class Seal { public void Press() { } }

    public class Clerk
    {
        public void Work()
        {
            var seal = new Seal();
            seal.Press();
        }
    }
}

namespace App.Depot
{
    using Lib;
    using Seal = Lib.Live.Seal;

    public class Packer
    {
        public void Pack()
        {
            var seal = new Seal();
            seal.Press();
        }
    }
}
",
            ),
        ]);
        assert_eq!(
            targets(&g, "App/Shadowing.cs", "Press"),
            vec!["App.Host.Seal", "Lib.Live.Seal"]
        );
    })
}

#[test]
fn alias_levels_ac_2_b_compilation_unit_alias_loses_to_a_type_of_the_site_namespace() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
using Seal = Lib.Live.Seal;

namespace App.Host
{
    public class Seal { public void Press() { } }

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
        assert_eq!(targets(&g, "App/Clerk.cs", "Press"), vec!["App.Host.Seal"]);
    })
}

#[test]
fn alias_levels_ac_2_c_compilation_unit_alias_loses_to_a_nested_type_of_the_enclosing_type() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Outer.cs",
                r"
using Seal = Lib.Live.Seal;

namespace App
{
    public class Outer
    {
        public class Seal { public void Press() { } }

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
        assert_eq!(targets(&g, "App/Outer.cs", "Press"), vec!["App.Outer+Seal"]);
    })
}

#[test]
fn alias_levels_ac_2_d_site_block_using_answers_where_only_a_sibling_declares_the_alias() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Blocks.cs",
                r"
namespace App.Depot
{
    using Seal = Lib.Live.Seal;

    public class Packer
    {
        public void Pack()
        {
            var seal = new Seal();
            seal.Press();
        }
    }
}

namespace App.Host
{
    using Lib.Old;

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
        assert_eq!(
            targets(&g, "App/Blocks.cs", "Press"),
            vec!["Lib.Live.Seal", "Lib.Old.Seal"]
        );
    })
}

#[test]
fn alias_levels_ac_2_e_inner_block_using_answers_before_an_outer_block_alias() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Inner.cs",
                r"
namespace App
{
    using Seal = Lib.Live.Seal;

    namespace Inner
    {
        using Lib.Old;

        public class Clerk
        {
            public void Work()
            {
                var seal = new Seal();
                seal.Press();
            }
        }
    }
}
",
            ),
        ]);
        assert_eq!(targets(&g, "App/Inner.cs", "Press"), vec!["Lib.Old.Seal"]);
    })
}

#[test]
fn alias_levels_ac_2_f_block_using_answers_before_a_compilation_unit_alias() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Clerk.cs",
                r"
using Seal = Lib.Live.Seal;

namespace App.Host
{
    using Lib.Old;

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
        assert_eq!(targets(&g, "App/Clerk.cs", "Press"), vec!["Lib.Old.Seal"]);
    })
}

#[test]
fn alias_levels_ac_2_g_outer_block_alias_applies_in_a_nested_block_before_its_own_level_using() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Inner.cs",
                r"
namespace App
{
    using Lib.Old;
    using Seal = Lib.Live.Seal;

    namespace Inner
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
}
",
            ),
        ]);
        assert_eq!(targets(&g, "App/Inner.cs", "Press"), vec!["Lib.Live.Seal"]);
    })
}

#[test]
fn alias_levels_ac_2_h_site_level_alias_to_an_outside_target_gives_no_edge() {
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
        assert!(targets(&g, "App/Clerk.cs", "Press").is_empty());
        assert!(type_edge_targets_from(&g, "App/Clerk.cs").is_empty());
        assert!(heuristic_member_edges_from(&g, "App/Clerk.cs").is_empty());
    })
}

#[test]
fn alias_levels_ac_2_alias_of_a_namespace_sharing_only_a_name_prefix_does_not_apply() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            (
                "App/Blocks.cs",
                r"
namespace App
{
    using Seal = Lib.Live.Seal;
}

namespace AppX.Host
{
    using Lib.Old;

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
        assert_eq!(targets(&g, "App/Blocks.cs", "Press"), vec!["Lib.Old.Seal"]);
    })
}

#[test]
fn alias_levels_ac_2_local_compilation_unit_alias_answers_before_a_same_named_global_alias() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Seals.cs", LIVE_AND_OLD),
            ("GlobalUsings.cs", "global using Seal = Lib.Old.Seal;\n"),
            (
                "App/Clerk.cs",
                r"
using Seal = Lib.Live.Seal;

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
            (
                "App/Other.cs",
                r"
namespace App.Host
{
    public class Other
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
        assert_eq!(targets(&g, "App/Clerk.cs", "Press"), vec!["Lib.Live.Seal"]);
        assert_eq!(targets(&g, "App/Other.cs", "Press"), vec!["Lib.Old.Seal"]);
    })
}

const TOOLS_GAUGE: &str = r"
namespace Lib.Tools
{
    public class Gauge { public void Read() { } }
}
";

#[test]
fn alias_levels_ac_3_a_dotted_head_alias_applies_in_its_block_and_not_in_a_sibling() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Gauge.cs", TOOLS_GAUGE),
            (
                "App/Blocks.cs",
                r"
namespace App.A
{
    using Kit = Lib.Tools;

    public class Fitter
    {
        public void Fit()
        {
            var gauge = new Kit.Gauge();
            gauge.Read();
        }
    }
}

namespace App.B
{
    public class Kit
    {
        public class Gauge { public void Read() { } }
    }

    public class Bench
    {
        public void Measure()
        {
            var gauge = new Kit.Gauge();
            gauge.Read();
        }
    }
}
",
            ),
        ]);
        assert_eq!(
            targets(&g, "App/Blocks.cs", "Read"),
            vec!["Lib.Tools.Gauge", "App.B.Kit+Gauge"]
        );
    })
}

#[test]
fn alias_levels_ac_3_b_compilation_unit_alias_head_loses_to_a_type_of_the_site_namespace() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Gauge.cs", TOOLS_GAUGE),
            (
                "App/Bench.cs",
                r"
using Kit = Lib.Tools;

namespace App.B
{
    public class Kit
    {
        public class Gauge { public void Read() { } }
    }

    public class Bench
    {
        public void Measure()
        {
            var gauge = new Kit.Gauge();
            gauge.Read();
        }
    }
}
",
            ),
        ]);
        assert_eq!(targets(&g, "App/Bench.cs", "Read"), vec!["App.B.Kit+Gauge"]);
    })
}

#[test]
fn alias_levels_ac_3_c_compilation_unit_alias_head_loses_to_a_type_the_block_using_imports() {
    crate::test_process::run_test(None, || {
        let g = resolve_sources(&[
            ("Lib/Gauge.cs", TOOLS_GAUGE),
            (
                "Other/Kit.cs",
                r"
namespace Other
{
    public class Kit
    {
        public class Gauge { public void Read() { } }
    }
}
",
            ),
            (
                "App/Bench.cs",
                r"
using Kit = Lib.Tools;

namespace App
{
    using Other;

    public class Bench
    {
        public void Measure()
        {
            var gauge = new Kit.Gauge();
            gauge.Read();
        }
    }
}
",
            ),
        ]);
        assert_eq!(targets(&g, "App/Bench.cs", "Read"), vec!["Other.Kit+Gauge"]);
    })
}
