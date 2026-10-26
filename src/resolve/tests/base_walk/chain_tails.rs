use super::*;

#[test]
fn stage7_a_chain_tail_whose_hop_lands_on_an_external_type_is_silent() {
    crate::test_process::run_test(None, || {
        // `Repo.Load()` DOES resolve an in-graph owner and DOES have a
        // recorded return type -- "ExternalWidget" -- so the hop is not the
        // empty case the guard above catches: `receiver_type_name` is
        // `Some("ExternalWidget")`, exactly like a `Q.M()` local's own call
        // hop, and this ref keeps walking the ordinary typed-receiver path
        // rather than being force-silenced. "ExternalWidget" is declared
        // NOWHERE in this fixture, so that path itself comes up empty on
        // its own: tier (f) finds no "Validate ExternalWidget" extension
        // bucket, and the scored tier's own receiver rule
        // (`receiver_admits_candidate`) correctly refuses the one same-named
        // candidate (App.Domain.Order, which declares Validate) because
        // Order is nominally assignable to nothing named "ExternalWidget" --
        // no base, no name match. The observable result is the same silence
        // a resolved-but-external chain-tail owner requires, produced by
        // the EXISTING filters rather than a new one: a chain tail with a
        // real but external target type is still an answerable receiver,
        // just one this corpus proves nothing about here.
        let files = fragments_for(&[
        (
            "Domain/Order.cs",
            "\nnamespace App.Domain;\n\npublic class Order\n{\n    public void Validate() { }\n}\n",
        ),
        (
            "Infra/Repo.cs",
            "\nnamespace App.Infra;\n\npublic static class Repo\n{\n    public static ExternalWidget Load() => null;\n}\n",
        ),
        (
            "App/Worker.cs",
            "\nnamespace App.Workers;\n\npublic class Worker\n{\n    public void Run()\n    {\n        Repo.Load().Validate();\n    }\n}\n",
        ),
    ]);
        let g = resolve_graph(&no_git_root(), &files);
        let validate_edges: Vec<(&str, bool)> = g
            .edges
            .iter()
            .filter_map(|e| match e {
                Edge::UsesMember {
                    from_file,
                    to,
                    member,
                    heuristic,
                    ..
                } if from_file == "App/Worker.cs" && member.as_deref() == Some("Validate") => {
                    Some((to.as_str(), *heuristic))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
        validate_edges,
        Vec::<(&str, bool)>::new(),
        "the hop lands the receiver on \"ExternalWidget\", a real but external type name -- no \
         extension binds it and App.Domain.Order (the only in-graph Validate) is not \
         assignable to it, so the ref is silent"
    );
        assert_eq!(g.stats.heuristic_edge_count, 0);
    })
}

#[test]
fn stage7_extension_on_an_implemented_interface_binds_for_a_generic_enclosing_type() {
    crate::test_process::run_test(None, || {
        // BatchOptions<T> is GENERIC (unlike the earlier non-generic
        // BatchOptions fixture), so `this.Fail()`'s receiver_args is
        // `Some(["*"])` -- BatchOptions's own type parameter, wildcarded.
        // ISpecification is written into BatchOptions's base list with NO
        // type-argument list at all (it is not generic), so
        // `base_generic_args` records no entry for it at all. Before this
        // fix, filter 3 compared SpecExtensions's `this_args` (`None`
        // -- Fail's `this ISpecification` is non-generic) against the
        // RECEIVER's own `Some(["*"])`, a hard (None, Some) mismatch that
        // dropped the edge; the fix compares against the matched base's own
        // arguments (`None`, since ISpecification carries none), which
        // unify with a non-generic `this` regardless of BatchOptions's own
        // arity.
        let files = fragments_for(&[
        (
            "Domain/ISpecification.cs",
            "namespace App.Domain { public interface ISpecification { } }",
        ),
        (
            "Domain/BatchOptions.cs",
            "\nusing App.Ext;\n\nnamespace App.Domain;\n\npublic class BatchOptions<T> : ISpecification\n{\n    public void Validate() => this.Fail();\n}\n",
        ),
        (
            "Ext/SpecExtensions.cs",
            "namespace App.Ext { public static class SpecExtensions { public static void Fail(this ISpecification spec) { } } }",
        ),
    ]);
        let g = resolve_graph(&no_git_root(), &files);
        assert_eq!(
        heuristic_member_edges_from(&g, "Domain/BatchOptions.cs"),
        vec![("App.Ext.SpecExtensions", 8)],
        "this.Fail() binds through BatchOptions's OWN raw base string \"ISpecification\", with \
         the non-generic base's OWN (absent) arguments unifying against Fail's non-generic \
         this-parameter -- BatchOptions's own generic arity never enters the comparison"
    );
        assert_eq!(g.stats.heuristic_by_tier.ext, 1);
    })
}

#[test]
fn stage7_extension_unification_uses_the_matched_base_arguments() {
    crate::test_process::run_test(None, || {
        // Repository<TKey, TValue> implements IRepository<TValue> -- ONE of
        // its own two type parameters, not both -- so `base_generic_args`
        // records IRepository's own arity as a SINGLE wildcard
        // (`Some(["*"])`), one element shorter than the receiver's own
        // `receiver_args` (`Some(["*", "*"])`, both of Repository's own type
        // parameters). RepoExtensions.Validate<T>(this IRepository<T> repo)
        // is generic too, so `this_args` is also a single wildcard
        // (`Some(["*"])`). Unifying against the RECEIVER's own two-element
        // arguments (the old behaviour) is a length mismatch that
        // drops the edge; unifying against the matched base's own
        // one-element arguments -- what the fix wires -- matches.
        let files = fragments_for(&[
        (
            "Domain/IRepository.cs",
            "namespace App.Domain { public interface IRepository<T> { } }",
        ),
        (
            "Domain/Repository.cs",
            "\nusing App.Ext;\n\nnamespace App.Domain;\n\npublic class Repository<TKey, TValue> : IRepository<TValue>\n{\n    public void Poke() => this.Validate();\n}\n",
        ),
        (
            "Ext/RepoExtensions.cs",
            "namespace App.Ext { public static class RepoExtensions { public static void Validate<T>(this IRepository<T> repo) { } } }",
        ),
    ]);
        let g = resolve_graph(&no_git_root(), &files);
        assert_eq!(
            heuristic_member_edges_from(&g, "Domain/Repository.cs"),
            vec![("App.Ext.RepoExtensions", 8)],
            "this.Validate() binds through IRepository, unifying Validate's own single wildcard \
         this-argument against IRepository's own single wildcard argument AS Repository \
         DECLARED IT (\"IRepository<TValue>\") -- not against Repository's own two-argument \
         receiver_args, which would fail the length check"
        );
        assert_eq!(g.stats.heuristic_by_tier.ext, 1);
    })
}

#[test]
fn stage8_qualified_static_qualifier_binds_the_base_that_declares_the_member() {
    crate::test_process::run_test(None, || {
        // `App.Domain.Derived.Create()` names the derived type through an
        // exact qualified name; Create is declared only on Base. The
        // exact-qualified certainty hatch used to bind Derived itself; the
        // declaring base wins now, the same answer a bare `Derived.Create()`
        // already gives.
        let files = fragments_for(&[
        (
            "Domain/Base.cs",
            "namespace App.Domain { public class Base { public static Base Create() => new Base(); } }",
        ),
        (
            "Domain/Derived.cs",
            "namespace App.Domain { public class Derived : Base { } }",
        ),
        (
            "Consumers/Runner.cs",
            "\nnamespace App.Consumers;\n\npublic class Runner\n{\n    public void Run()\n    {\n        var a = App.Domain.Derived.Create();\n    }\n}\n",
        ),
    ]);
        let g = resolve_graph(&no_git_root(), &files);
        assert_eq!(
            member_edges_from(&g, "Consumers/Runner.cs"),
            vec![("App.Domain.Base", 8)],
            "a qualified static qualifier binds the base that declares the member, not the \
         derived type the source names"
        );
    })
}

#[test]
fn stage8_generic_static_qualifier_binds_the_base_that_declares_the_member() {
    crate::test_process::run_test(None, || {
        // `Derived<int>.Create()`: the type-argument list marks the
        // qualifier as a type with certainty, and Create is declared only on
        // the non-generic Base. The certainty hatch used to bind Derived;
        // the declaring base wins now.
        let files = fragments_for(&[
        (
            "Domain/Base.cs",
            "namespace App.Domain { public class Base { public static Base Create() => new Base(); } }",
        ),
        (
            "Domain/Derived.cs",
            "namespace App.Domain { public class Derived<T> : Base { public T Item = default!; } }",
        ),
        (
            "Consumers/Runner.cs",
            "\nusing App.Domain;\n\nnamespace App.Consumers;\n\npublic class Runner\n{\n    public void Run()\n    {\n        var a = Derived<int>.Create();\n    }\n}\n",
        ),
    ]);
        let g = resolve_graph(&no_git_root(), &files);
        assert_eq!(
            member_edges_from(&g, "Consumers/Runner.cs"),
            vec![("App.Domain.Base", 10)],
            "a generic static qualifier binds the base that declares the member"
        );
    })
}

#[test]
fn stage8_certainty_hatches_still_bind_the_named_type_when_no_base_declares_the_member() {
    crate::test_process::run_test(None, || {
        // The control for the two tests above: Derived has an in-graph base
        // that does NOT declare Helper (it lives on an external base, or on
        // nothing this graph can see), so both hatches keep today's answer
        // -- the named type on type certainty alone.
        let files = fragments_for(&[
        (
            "Domain/Base.cs",
            "namespace App.Domain { public class Base { } }",
        ),
        (
            "Domain/Derived.cs",
            "namespace App.Domain { public class Derived<T> : Base { public T Item = default!; } }",
        ),
        (
            "Consumers/Runner.cs",
            "\nusing App.Domain;\n\nnamespace App.Consumers;\n\npublic class Runner\n{\n    public void Run()\n    {\n        var a = Derived<int>.Helper();\n        var b = App.Domain.Derived<int>.Helper();\n    }\n}\n",
        ),
    ]);
        let g = resolve_graph(&no_git_root(), &files);
        assert_eq!(
            member_edges_from(&g, "Consumers/Runner.cs"),
            vec![("App.Domain.Derived", 10), ("App.Domain.Derived", 11)],
            "with no in-graph declaration anywhere in the closure, a type-certain qualifier still \
         binds the type it names"
        );
    })
}

#[test]
fn stage8_interface_receiver_binds_the_base_interface_that_declares_the_member() {
    crate::test_process::run_test(None, || {
        // `IExtended : IContract`; Fulfil is declared on IContract only, and
        // the receiver is typed IExtended. An interface's closure holds
        // nothing but interfaces, so the walk keeps them for an interface
        // receiver and binds IContract -- the compiler's own containing type.
        // A class in the graph implements Fulfil too, and must not be named.
        let files = fragments_for(&[
        (
            "Domain/IContract.cs",
            "namespace App.Domain { public interface IContract { void Fulfil(); int Size { get; } } }",
        ),
        (
            "Domain/IExtended.cs",
            "namespace App.Domain { public interface IExtended : IContract { void Extra(); } }",
        ),
        (
            "Domain/Both.cs",
            "namespace App.Domain { public class Both : IExtended { public void Fulfil() { } public int Size => 0; public void Extra() { } } }",
        ),
        (
            "Consumers/Runner.cs",
            "\nusing App.Domain;\n\nnamespace App.Consumers;\n\npublic class Runner\n{\n    public void Run(IExtended ext)\n    {\n        ext.Fulfil();\n        var n = ext.Size;\n        ext.Extra();\n    }\n}\n",
        ),
    ]);
        let g = resolve_graph(&no_git_root(), &files);
        assert_eq!(
            member_edges_from(&g, "Consumers/Runner.cs"),
            vec![
                ("App.Domain.IContract", 10),
                ("App.Domain.IContract", 11),
                ("App.Domain.IExtended", 12),
            ],
            "an interface-typed receiver binds the base interface that declares the member (a \
         method and a property alike) and its own declaration for its own member; the \
         implementing class is never named"
        );
        assert!(
            heuristic_member_edges_from(&g, "Consumers/Runner.cs").is_empty(),
            "every site is precise; nothing is left for the heuristic tiers"
        );
    })
}

#[test]
fn stage8_class_receiver_still_never_binds_an_interface_ancestor() {
    crate::test_process::run_test(None, || {
        // The other half of the interface rule, unchanged: a CLASS receiver
        // whose closure reaches Fulfil only through an interface (the class
        // itself implements it explicitly, which the def's public member
        // list does not record) earns no precise edge to the interface.
        let files = fragments_for(&[
        (
            "Domain/IContract.cs",
            "namespace App.Domain { public interface IContract { void Fulfil(); } }",
        ),
        (
            "Domain/IExtended.cs",
            "namespace App.Domain { public interface IExtended : IContract { } }",
        ),
        (
            "Domain/Explicit.cs",
            "namespace App.Domain { public class Explicit : IExtended { void IContract.Fulfil() { } } }",
        ),
        (
            "Consumers/Runner.cs",
            "\nusing App.Domain;\n\nnamespace App.Consumers;\n\npublic class Runner\n{\n    public void Run(Explicit e) => e.Fulfil();\n}\n",
        ),
    ]);
        let g = resolve_graph(&no_git_root(), &files);
        assert!(
            member_edges_from(&g, "Consumers/Runner.cs").is_empty(),
            "a class-typed receiver skips every interface in its closure, at any depth, even when \
         the class itself only implements the member explicitly"
        );
    })
}
