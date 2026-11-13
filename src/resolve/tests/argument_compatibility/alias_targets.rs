use super::*;

#[test]
fn qualified_alias_target_ac_1_primitive_and_nullable_last_names_outside_system_decline() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class Envelope<T> {} public class Svc { public void SaveLong(Envelope<long> e) {} public void SaveInt(Envelope<int> e) {} } }"),
        ("Use/Run.cs", "using N = Other.Int64; using M = Other.Nullable<int>; namespace App { public class Runner { public void Run(Svc s, Envelope<N> n, Envelope<M> m) { s.SaveLong(n); s.SaveInt(m); } } }"),
    ];
        assert!(targets(&files).is_empty());
    })
}

#[test]
fn qualified_alias_target_ac_1_the_equal_target_extension_wins_over_the_instance() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using System.IO; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<Stream> e) {} } }"),
        ("Ext/Save.cs", "using P = Other.Stream; namespace App { public static class SvcExtensions { public static void Save(this Svc s, Envelope<P> e) {} } }"),
        ("Use/Run.cs", "using X = Other.Stream; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e) { s.Save(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
    })
}

#[test]
fn qualified_alias_target_ac_2_an_external_target_declines_the_in_graph_type_of_its_last_name() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void SaveOrder(Envelope<Order> e) {} } }"),
        ("Use/Run.cs", "using Shadow = Other.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<Shadow> e) { s.SaveOrder(e); } } }"),
    ];
        assert!(targets(&files).is_empty());
    })
}

#[test]
fn qualified_alias_target_ac_2_an_external_name_inside_a_system_generic_declines_the_in_graph_type()
{
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using System.Collections.Generic; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void Save(Envelope<List<Order>> e) {} } }"),
        ("Use/Run.cs", "using Orders = System.Collections.Generic.List<Other.Order>; namespace App { public class Runner { public void Run(Svc s, Envelope<Orders> e) { s.Save(e); } } }"),
    ];
        assert!(targets(&files).is_empty());
    })
}

#[test]
fn qualified_alias_target_ac_3_two_spellings_of_one_external_target_admit() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using P = global::Other.Stream; namespace App { public class Bag<T> {} public class Envelope<T> {} public class Svc { public void Save(Envelope<P> e) {} public void SaveBag(Envelope<Bag<P>> e) {} } }"),
        ("Use/Run.cs", "using X = Other.Stream; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e, Envelope<Bag<X>> bag) { s.Save(e); s.SaveBag(bag); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"; 2]);
    })
}

#[test]
fn qualified_alias_target_ac_3_a_namespace_level_single_name_target_admits() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using System.IO; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<Stream> e) {} } }"),
        ("Use/Run.cs", "using System.IO; namespace App { using S = Stream; public class Runner { public void Run(Svc s, Envelope<S> e) { s.Save(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"]);
    })
}

#[test]
fn qualified_alias_target_ac_3_system_and_primitive_targets_admit() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using System; using System.IO; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<Stream> e) {} public void SaveId(Envelope<Guid> e) {} } }"),
        ("Use/Run.cs", "using S = System.IO.Stream; using G = global::System.Guid; namespace App { public class Runner { public void Run(Svc s, Envelope<S> e, Envelope<G> id) { s.Save(e); s.SaveId(id); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"; 2]);
    })
}

#[test]
fn qualified_alias_target_ac_3_a_qualified_in_graph_name_resolves_by_its_written_text() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using System.Collections.Generic; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void SaveList(Envelope<List<Order>> e) {} } }"),
        ("Billing/Order.cs", "namespace Billing { public class Order {} }"),
        ("Use/Run.cs", "using Orders = System.Collections.Generic.List<App.Order>; namespace Use { public class Runner { public void Run(App.Svc s, App.Envelope<Orders> e) { s.SaveList(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"]);
    })
}

#[test]
fn qualified_alias_target_ac_4_a_tuple_target_makes_no_spelling_claim() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class Envelope<T> {} public class Svc { public void SaveInt(Envelope<int> e) {} public void SaveText(Envelope<string> e) {} } }"),
        ("Use/Run.cs", "using Pair = (int, string); namespace App { public class Runner { public void Run(Svc s, Envelope<Pair> e) { s.SaveInt(e); s.SaveText(e); } } }"),
    ];
        assert!(targets(&files).is_empty());
    })
}

#[test]
fn qualified_alias_target_ac_1_a_namespace_that_only_starts_with_system_keeps_its_text() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using System.IO; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<Stream> e) {} } }"),
        ("Use/Run.cs", "using X = SystemExtras.Stream; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e) { s.Save(e); } } }"),
    ];
        assert!(targets(&files).is_empty());
    })
}

#[test]
fn non_ascii_type_argument_ac_1_non_ascii_names_admit() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using É = App.Order; using Ö = App.Ördnung; using O = App.Order; using 注文 = App.Order; using З = App.Заказ; namespace App { public class Order {} public class Ördnung {} public class Заказ {} public class Bag<T> {} public class Envelope<T> {} public class Hülle<T> {} public class Pair<TFirst, TSecond> {} public class Svc { public void SaveIntake(Envelope<É> e) {} public void SaveArgAlias(Envelope<Order> e) {} public void SaveOrd(Envelope<Ö> e) {} public void SaveHead(Hülle<O> e) {} public void SaveCjk(Envelope<注文> e) {} public void SaveNested(Envelope<Bag<З>> e) {} public void SaveArray(Envelope<З[]> e) {} public void SavePair(Pair<int, З> p) {} } }"),
        ("Use/Run.cs", "using É = App.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<Order> intake, Envelope<É> aliasArg, Envelope<Ördnung> ord, Hülle<Order> head, Envelope<Order> cjk, Envelope<Bag<Заказ>> nested, Envelope<Заказ[]> array, Pair<int, Заказ> pair) { s.SaveIntake(intake); s.SaveArgAlias(aliasArg); s.SaveOrd(ord); s.SaveHead(head); s.SaveCjk(cjk); s.SaveNested(nested); s.SaveArray(array); s.SavePair(pair); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"; 8]);
    })
}

#[test]
fn non_ascii_type_argument_ac_2_external_targets_compare_by_written_text() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "extern alias Ä; using P = Vendör.Order; using Q = Ä::Vendor.Order; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void SaveText(Envelope<P> e) {} public void SaveQualified(Envelope<Q> e) {} public void SaveShadow(Envelope<P> e) {} } }"),
        ("Use/Run.cs", "extern alias Ä; using Y = Vendör.Order; using Z = Ä::Vendor.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<Y> text, Envelope<Z> qualified, Envelope<Order> shadow) { s.SaveText(text); s.SaveQualified(qualified); s.SaveShadow(shadow); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"; 2]);
    })
}

#[test]
fn non_ascii_type_argument_ac_3_a_qualifier_after_a_multibyte_character_does_not_panic() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Envelope<T> {} }"),
        ("Domain/Qualified.cs", "extern alias Ä; using X = Ä::Vendor.Order; namespace App { public class SvcQualified { public void Save(Envelope<X> e) {} } }"),
        ("Domain/Marked.cs", "extern alias Cafe\u{301}; using X = Cafe\u{301}::Vendor.Order; namespace App { public class SvcMarked { public void Save(Envelope<X> e) {} } }"),
        ("Domain/Malformed.cs", "using X = A€::Vendor.Order; namespace App { public class SvcMalformed { public void Save(Envelope<X> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(SvcQualified q, SvcMarked m, SvcMalformed b, Envelope<Order> e) { q.Save(e); m.Save(e); b.Save(e); } } }"),
    ];
        assert!(targets(&files).is_empty());
    })
}

#[test]
fn non_ascii_type_argument_ac_4_distinct_and_unreadable_names_still_decline() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Customer {} public class Order\u{301} {} public class Äpfel {} public class Öl {} public class Envelope<T> {} }"),
        ("Domain/Alias.cs", "using É = App.Order; namespace App { public class SvcAlias { public void Save(Envelope<É> e) {} } }"),
        ("Domain/Kind.cs", "namespace App { public class SvcKind { public void Save(Envelope<Äpfel> e) {} } }"),
        ("Domain/Marked.cs", "namespace App { public class SvcMarked { public void Save(Envelope<Order\u{301}> e) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this SvcKind s, Envelope<Öl> e) {} } }"),
        ("Use/Run.cs", "using Ö = App.Öl; namespace App { public class Runner { public void Run(SvcAlias a, SvcKind k, SvcMarked m, Envelope<Customer> customer, Envelope<Ö> oil, Envelope<Order> order) { a.Save(customer); k.Save(oil); m.Save(order); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
    })
}

#[test]
fn qualified_alias_target_ac_3_spacing_inside_a_written_target_admits_the_same_text() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using P = System.Collections.Generic.List<Other.Stream>; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<P> e) {} } }"),
        ("Use/Run.cs", "using X = System.Collections.Generic.List< Other . Stream >; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e) { s.Save(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_1_an_alias_of_a_non_ascii_primitive_named_type_admits() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using A = App.ÄString; namespace App { public class ÄString {} public class Envelope<T> {} public class Svc { public void Save(Envelope<A> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<ÄString> e) { s.Save(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_1_an_alias_name_holding_a_primitive_name_admits() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using ÄString = App.Order; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void Save(Envelope<ÄString> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<Order> e) { s.Save(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_1_a_non_ascii_primitive_struct_admits() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using N = App.ÄInt32; namespace App { public struct ÄInt32 {} public class Envelope<T> {} public class Svc { public void Save(Envelope<N> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<ÄInt32> e) { s.Save(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_1_nested_type_arguments_admit() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using A = App.ÄString; namespace App { public class ÄString {} public class Bag<T> {} public class Pair<TFirst, TSecond> {} public class Svc { public void Save(Pair<int, Bag<A>> p) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Pair<int, Bag<ÄString>> p) { s.Save(p); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_1_a_primitive_name_suffix_admits() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using S = App.StringÄ; namespace App { public class StringÄ {} public class Envelope<T> {} public class Svc { public void Save(Envelope<S> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<StringÄ> e) { s.Save(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_1_an_in_graph_string_beside_the_non_ascii_name_admits() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using A = App.ÄString; namespace App { public class String {} public class ÄString {} public class Envelope<T> {} public class Svc { public void Save(Envelope<A> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<ÄString> e) { s.Save(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_2_in_graph_names_that_differ_in_primitive_case_decline() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class ÄString {} public class Ästring {} public class Envelope<T> {} public class Svc { public void Save(Envelope<ÄString> e) {} } }"),
        ("Use/Run.cs", "using A = App.Ästring; namespace App { public class Runner { public void Run(Svc s, Envelope<A> e) { s.Save(e); } } }"),
    ];
        assert!(!targets(&files).iter().any(|target| target == "App.Svc"));
    })
}

#[test]
fn non_ascii_primitive_name_ac_2_a_bare_argument_name_that_differs_declines() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class ÄString {} public class Ästring {} public class Envelope<T> {} public class Svc { public void Save(Envelope<ÄString> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<Ästring> e) { s.Save(e); } } }"),
    ];
        assert!(!targets(&files).iter().any(|target| target == "App.Svc"));
    })
}

#[test]
fn non_ascii_primitive_name_ac_2_the_instance_declines_and_the_extension_binds() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class ÄString {} public class Ästring {} public class Envelope<T> {} public class Svc { public void Save(Envelope<ÄString> e) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this Svc s, Envelope<Ästring> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<Ästring> e) { s.Save(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_2_external_names_that_differ_in_primitive_case_decline() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using P = Vendor.ÄString; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<P> e) {} } }"),
        ("Use/Run.cs", "using X = Vendor.Ästring; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e) { s.Save(e); } } }"),
    ];
        assert!(!targets(&files).iter().any(|target| target == "App.Svc"));
    })
}

#[test]
fn non_ascii_primitive_name_ac_2_an_external_name_on_both_sides_admits() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "using P = Vendor.ÄString; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<P> e) {} } }"),
        ("Use/Run.cs", "using P = Vendor.ÄString; namespace App { public class Runner { public void Run(Svc s, Envelope<P> e) { s.Save(e); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_3_top_level_names_that_are_not_the_parameter_decline() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class ÄString {} public class StringÄ {} public class Svc { public void Save(Order o) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, ÄString first, StringÄ second) { s.Save(first); s.Save(second); } } }"),
    ];
        assert!(!targets(&files).iter().any(|target| target == "App.Svc"));
    })
}

#[test]
fn non_ascii_primitive_name_ac_3_the_string_argument_binds_the_extension() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class ÄString {} public class Svc { public void Save(ÄString value) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this Svc s, string value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, string value) { s.Save(value); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_3_a_non_ascii_struct_argument_binds_the_extension() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public struct ÄInt32 {} public class Svc { public void Save(long value) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this Svc s, ÄInt32 value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, ÄInt32 value) { s.Save(value); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_3_an_in_graph_string_parameter_keeps_the_extension() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class String {} public class ÄString {} public class Svc { public void Save(String value) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this Svc s, ÄString value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, ÄString value) { s.Save(value); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
    })
}

#[test]
fn non_ascii_primitive_name_ac_3_an_incompatible_group_declines() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class ÄString {} public class Sender { public void Deliver(string body) {} public void Deliver(bool flag) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Sender sender, ÄString value) { sender.Deliver(value); } } }"),
    ];
        assert!(targets(&files).is_empty());
    })
}

#[test]
fn non_ascii_primitive_name_ac_3_the_matching_calls_keep_the_instance_edge() {
    crate::test_process::run_test(None, || {
        let files = [
        ("Domain/Types.cs", "namespace App { public class Base {} public class ÄString : Base { public static implicit operator string(ÄString value) => \"\"; } public class Svc { public void Save(ÄString value) {} public void SaveBase(Base value) {} public void SaveText(string value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, ÄString value) { s.Save(value); s.SaveBase(value); s.SaveText(value); } } }"),
    ];
        assert_eq!(targets(&files), vec!["App.Svc"; 3]);
    })
}
