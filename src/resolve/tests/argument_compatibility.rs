use super::*;

fn targets(source: &[(&str, &str)]) -> Vec<String> {
    let graph = resolve_graph(&no_git_root(), &fragments_for(source));
    graph
        .edges
        .iter()
        .filter_map(|edge| match edge {
            Edge::UsesMember { from_file, to, .. } if from_file == "Use/Run.cs" => Some(to.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn derived_numeric_nullable_and_null_arguments_stay_accepted() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Base {} public class Child : Base {} public class Receiver { public void Use(Base value) {} public void Count(long value) {} public void Maybe(int? value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Receiver receiver, Child child) { receiver.Use(child); receiver.Count(1); receiver.Maybe(null); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Receiver"; 3]);
}

#[test]
fn object_dynamic_unknown_and_params_shapes_do_not_veto_a_method() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Receiver { public void Any(object value) {} public void Flexible(dynamic value) {} public void Many(params string[] values) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Receiver receiver) { receiver.Any(new object()); receiver.Flexible(missing); receiver.Many(\"a\", \"b\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Receiver"; 3]);
}

#[test]
fn covariant_generic_parameter_keeps_a_possible_conversion() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Base {} public class Child : Base {} public interface IBox<out T> {} public class Receiver { public void Use(IBox<Base> value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Receiver receiver, IBox<Child> box) { receiver.Use(box); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Receiver"]);
}

#[test]
fn method_owned_type_parameter_does_not_take_the_receiver_binding() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Customer {} public class Cache<TValue> { public TValue Get<TKey>(TKey key) => default; public void Put<TKey>(TKey key) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Cache<Order> cache) { cache.Get(\"k\"); cache.Put(new Customer()); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Cache"; 2]);
}

#[test]
fn primitive_clr_names_keep_identity_and_implicit_numeric_conversions() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Envelope<T> {} public class Receiver { public void Delay(System.Int64 ms) {} public void Scale(Double factor) {} public void Code(Int32 value) {} public void Save(Envelope<int> value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Receiver r, Int32 ms, Envelope<System.Int32> e) { r.Delay(100); r.Scale(2); r.Code('a'); r.Delay(ms); r.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Receiver"; 5]);
}

#[test]
fn receiver_and_method_type_parameters_stay_separate() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Customer {} public class Cache<TValue> { public void Pair<TKey>(TValue value, TKey key) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Cache<Order> cache) { cache.Pair(new Order(), new Customer()); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Cache"]);
}

#[test]
fn known_arguments_still_admit_dynamic_nullable_and_unknown_external_pairs() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Receiver { public void Flexible(dynamic value) {} public void Maybe(int? value) {} public void External(System.IO.Stream value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Receiver r, System.Text.StringBuilder value) { r.Flexible(\"x\"); r.Maybe(5); r.External(value); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Receiver"; 3]);
}

// --- spelling-equivalent generic type arguments ---------------------------

#[test]
fn generic_argument_spelling_ac_1_a_parameter_alias_admits_the_written_argument() {
    let files = [
        ("Domain/Types.cs", "using O = App.Order; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void Save(Envelope<O> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<Order> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn generic_argument_spelling_ac_1_an_alias_on_the_argument_side_admits() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void Save(Envelope<Order> e) {} } }"),
        ("Use/Run.cs", "using O = App.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<O> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn generic_argument_spelling_ac_1_two_alias_names_for_one_type_admit() {
    let files = [
        ("Domain/Types.cs", "using A = App.Order; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void Save(Envelope<A> e) {} } }"),
        ("Use/Run.cs", "using B = App.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<B> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn generic_argument_spelling_ac_1_a_namespace_level_alias_admits() {
    let files = [
        ("Domain/Types.cs", "namespace App { using O = App.Order; public class Order {} public class Envelope<T> {} public class Svc { public void Save(Envelope<O> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<Order> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn generic_argument_spelling_ac_1_a_global_alias_from_another_file_admits() {
    let files = [
        ("Domain/Global.cs", "global using O = App.Order;"),
        ("Domain/Types.cs", "namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void Save(Envelope<O> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<Order> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn generic_argument_spelling_ac_1_aliases_of_primitive_and_bcl_types_admit() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Envelope<T> {} public class Svc { public void SaveLong(Envelope<long> e) {} public void SaveString(Envelope<string> e) {} } }"),
        ("Use/Run.cs", "using Millis = System.Int64; using Text = System.String; namespace App { public class Runner { public void Run(Svc s, Envelope<Millis> ms, Envelope<Text> text) { s.SaveLong(ms); s.SaveString(text); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 2]);
}

#[test]
fn generic_argument_spelling_ac_1_an_alias_of_a_closed_generic_admits() {
    let files = [
        ("Domain/Types.cs", "using System.Collections.Generic; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void Save(Envelope<List<Order>> e) {} } }"),
        ("Use/Run.cs", "using Orders = System.Collections.Generic.List<App.Order>; namespace App { public class Runner { public void Run(Svc s, Envelope<Orders> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn generic_argument_spelling_ac_2_nullable_spellings_admit() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Envelope<T> {} public class Svc { public void SaveNullable(Envelope<System.Nullable<int>> e) {} public void SaveQuestion(Envelope<int?> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<int?> q, Envelope<System.Nullable<int>> n) { s.SaveNullable(q); s.SaveQuestion(n); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 2]);
}

#[test]
fn generic_argument_spelling_ac_2_object_and_dynamic_spellings_admit() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Envelope<T> {} public class Svc { public void SaveObject(Envelope<object> e) {} public void SaveDynamic(Envelope<dynamic> e) {} public void SaveQualified(Envelope<System.Object> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<dynamic> d, Envelope<object> o, Envelope<dynamic> q) { s.SaveObject(d); s.SaveDynamic(o); s.SaveQualified(q); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 3]);
}

#[test]
fn generic_argument_spelling_ac_3_positions_depths_arrays_and_placeholder_admit() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Bag<T> {} public class Envelope<T> {} public class Pair<TFirst, TSecond> {} public class Svc { public void SaveBag(Envelope<Bag<Order>> e) {} public void SaveDynamicBag(Envelope<Bag<object>> e) {} public void SaveArray(Envelope<Order[]> e) {} public void SaveTuple(Envelope<System.ValueTuple<int, int>> e) {} public void SavePair(Pair<Order, object> p) {} } }"),
        ("Use/Run.cs", "using O = App.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<Bag<O>> bag, Envelope<Bag<dynamic>> dynamicBag, Envelope<O[]> array, Envelope<(int, int)> tuple, Pair<O, dynamic> pair) { s.SaveBag(bag); s.SaveDynamicBag(dynamicBag); s.SaveArray(array); s.SaveTuple(tuple); s.SavePair(pair); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 5]);
}

#[test]
fn generic_argument_spelling_ac_4_distinct_spellings_bind_the_other_overload() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Customer {} public class Envelope<T> {} public class Svc { public void Save(Envelope<Customer> e) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this Svc s, Envelope<Order> e) {} } }"),
        ("Use/Run.cs", "using O = App.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<O> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
}

#[test]
fn generic_argument_spelling_ac_4_distinct_type_arguments_still_decline() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Customer {} public class Bag<T> {} public class Envelope<T> {} public class Pair<TFirst, TSecond> {} public class Svc { public void SaveNullable(Envelope<System.Nullable<int>> e) {} public void SaveObject(Envelope<object> e) {} public void SaveBag(Envelope<Bag<Order>> e) {} public void SavePair(Pair<long, Order> p) {} public void SaveOrder(Envelope<Customer> e) {} } }"),
        ("Use/Run.cs", "using O = App.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<int?> ok, Envelope<long> wide, Envelope<string> text, Envelope<Bag<Customer>> bag, Pair<int, Order> pair, Envelope<O> aliased) { s.SaveNullable(wide); s.SaveObject(text); s.SaveBag(bag); s.SavePair(pair); s.SaveOrder(aliased); s.SaveNullable(ok); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

// --- interpolated string handler parameters -------------------------------

#[test]
fn interpolated_handler_ac_1_the_mark_merges_across_partial_declarations() {
    let files = [
        ("Domain/Handlers.cs", "namespace App { public partial struct LogHandler { public LogHandler(int literalLength, int formattedCount) {} } }"),
        ("Domain/Handlers.Marked.cs", "namespace App { [InterpolatedStringHandler] public partial struct LogHandler {} }"),
        ("Domain/Logger.cs", "namespace App { public class Logger { public void Log(LogHandler handler) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Logger logger, int n) { logger.Log($\"count {n}\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Logger"]);
}

#[test]
fn interpolated_handler_ac_3_a_marked_handler_parameter_takes_an_interpolated_argument() {
    let files = [
        ("Domain/Logging.cs", "namespace App { [System.Runtime.CompilerServices.InterpolatedStringHandler] public ref struct LogHandler { public LogHandler(int literalLength, int formattedCount) {} } public class Logger { public void Log(LogHandler handler) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Logger logger, int n) { logger.Log($\"count {n}\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Logger"]);
}

#[test]
fn interpolated_handler_ac_3_a_modified_handler_after_a_leading_parameter_binds() {
    let files = [
        ("Domain/Check.cs", "namespace App { [InterpolatedStringHandler] public struct CheckHandler {} public class Checker { public void Check(bool strict, ref CheckHandler handler) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Checker checker, bool strict) { checker.Check(strict, $\"v{strict}\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Checker"]);
}

#[test]
fn interpolated_handler_ac_3_a_nested_handler_type_binds_its_declaring_type() {
    let files = [
        ("Domain/Outer.cs", "namespace App { public class Outer { [InterpolatedStringHandler] public struct Nested { } public void Send(Nested handler) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Outer outer) { outer.Send($\"n\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Outer"]);
}

#[test]
fn interpolated_handler_ac_3_a_base_declared_handler_overload_binds_on_a_derived_receiver() {
    let files = [
        ("Domain/Base.cs", "namespace App { [InterpolatedStringHandler] public struct LogHandler {} public class BaseLogger { public void Log(LogHandler handler) {} } }"),
        ("Domain/Derived.cs", "namespace App { public class Logger : BaseLogger {} }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Logger logger) { logger.Log($\"d\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.BaseLogger"]);
}

#[test]
fn interpolated_handler_ac_3_an_extension_method_taking_a_handler_binds_its_class() {
    let files = [
        ("Domain/Log.cs", "namespace App { [InterpolatedStringHandler] public struct LogHandler {} public class Logger { } public static class LogExtensions { public static void Log(this Logger logger, LogHandler handler) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Logger logger) { logger.Log($\"x\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.LogExtensions"]);
}

#[test]
fn interpolated_handler_ac_4_plain_strings_against_a_marked_handler_keep_the_extension() {
    let files = [
        ("Domain/Log.cs", "namespace App { [InterpolatedStringHandler] public struct LogHandler {} public class Logger { public void Log(LogHandler handler) {} } public static class LogExtensions { public static void Log(this Logger logger, string message) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Logger logger, string message) {\n logger.Log(\"plain\");\n logger.Log(message);\n } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.LogExtensions"; 2]);
}

#[test]
fn interpolated_handler_ac_4_interpolated_arguments_against_unmarked_and_fixed_types_keep_the_extension(
) {
    let files = [
        ("Domain/Types.cs", "namespace App { public class StopContext {} public class Receiver { public void Stop(StopContext context) {} public void Count(int value) {} public void Delay(TimeSpan due) {} } public static class ReceiverExtensions { public static void Stop(this Receiver receiver, string reason) {} public static void Count(this Receiver receiver, string value) {} public static void Delay(this Receiver receiver, string value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Receiver receiver) { receiver.Stop($\"a\"); receiver.Count($\"b\"); receiver.Delay($\"c\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.ReceiverExtensions"; 3]);
}

#[test]
fn interpolated_handler_ac_4_string_object_formattable_and_external_parameters_keep_the_declaring_type(
) {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Receiver { public void Text(string value) {} public void Any(object value) {} public void Format(IFormattable value) {} public void Formattable(FormattableString value) {} public void External(System.Text.StringBuilder value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Receiver receiver) { receiver.Text($\"a\"); receiver.Any($\"b\"); receiver.Format($\"c\"); receiver.Formattable($\"d\"); receiver.External($\"e\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Receiver"; 5]);
}

#[test]
fn interpolated_handler_ac_4_a_declared_string_conversion_keeps_the_handler_overload() {
    let files = [
        ("Domain/Log.cs", "namespace App { [InterpolatedStringHandler] public struct LogHandler { public static implicit operator LogHandler(string value) => default; } public class Logger { public void Log(LogHandler handler) {} } public static class LogExtensions { public static void Log(this Logger logger, string message) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Logger logger) { logger.Log(\"done\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Logger"]);
}

// --- in-graph types named like CLR primitives ------------------------------

#[test]
fn primitive_named_type_ac_1_a_derived_string_binds_the_base_parameter() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Base {} public class String : Base {} public class Svc { public void Take(Base value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s) { s.Take(new String()); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn primitive_named_type_ac_1_a_boolean_struct_binds_its_interface_parameter() {
    let files = [
        ("Domain/Types.cs", "namespace App { public interface IFlag {} public struct Boolean : IFlag {} public class Svc { public void Set(IFlag flag) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Boolean flag) { s.Set(flag); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn primitive_named_type_ac_1_cast_and_member_result_arguments_bind() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Base {} public class String : Base {} public class Holder { public String Value { get; set; } } public class Svc { public void Take(Base value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Holder h, object o) { s.Take((String)o); s.Take(h.Value); } } }"),
    ];
    let mut found = targets(&files);
    found.sort();
    assert_eq!(found, vec!["App.Holder", "App.Svc", "App.Svc"]);
}

#[test]
fn primitive_named_type_ac_1_an_imported_string_binds_its_interface_parameter() {
    let files = [
        ("Lib/Text.cs", "namespace Lib { public interface IText {} public class String : IText {} }"),
        ("Domain/Types.cs", "using Lib; namespace App { public class Svc { public void Take(IText value) {} } }"),
        ("Use/Run.cs", "using Lib; namespace App { public class Runner { public void Run(Svc s, String text) { s.Take(text); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn primitive_named_type_ac_1_a_declared_conversion_binds_the_base_parameter() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Base {} public class String { public static implicit operator Base(String value) => new Base(); } public class Svc { public void Take(Base value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s) { s.Take(new String()); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn primitive_named_type_ac_1_the_instance_overload_wins_over_the_extension() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Base {} public class String : Base {} public class Svc { public void Take(Base value) {} } }"),
        ("Ext/Take.cs", "namespace App { public static class Ext { public static void Take(this Svc s, String value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s) { s.Take(new String()); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn primitive_named_type_ac_2_a_parameter_type_conversion_admits_the_argument() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Foo {} public struct Int32 { public static implicit operator Int32(Foo value) => default; } public class Svc { public void Count(Int32 value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s) { s.Count(new Foo()); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn primitive_named_type_ac_2_type_arguments_compare_by_in_graph_identity() {
    let files = [
        ("Domain/Types.cs", "using Text = App.String; namespace App { public class String {} public class Bag<T> {} public class Envelope<T> {} public class Svc { public void Save(Envelope<Text> e) {} public void SaveBag(Envelope<Bag<Text>> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<String> e, Envelope<Bag<String>> bag) { s.Save(e); s.SaveBag(bag); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 2]);
}

#[test]
fn primitive_named_type_ac_2_an_argument_alias_target_keeps_the_in_graph_name() {
    let files = [
        ("Domain/Types.cs", "using System.Collections.Generic; using Text = App.String; namespace App { public class String {} public class Envelope<T> {} public class Svc { public void Save(Envelope<List<Text>> e) {} } }"),
        ("Use/Run.cs", "using Names = System.Collections.Generic.List<App.String>; namespace App { public class Runner { public void Run(Svc s, Envelope<Names> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn primitive_named_type_ac_3_keyword_spellings_beside_an_in_graph_string_admit() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class String {} public class Svc { public void Name(System.String value) {} public void Text(string value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, System.String v) { s.Name(\"x\"); s.Text(v); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 2]);
}

#[test]
fn primitive_named_type_ac_3_a_system_string_local_beside_an_unimported_string_admits() {
    let files = [
        ("Lib/Text.cs", "namespace Lib { public class String {} }"),
        ("Domain/Types.cs", "namespace App { public class Svc { public void Name(string value) {} } }"),
        ("Use/Run.cs", "using System; namespace App { public class Runner { public void Run(Svc s, String v) { s.Name(v); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn primitive_named_type_ac_4_unrelated_primitive_named_types_bind_the_extension() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Base {} public interface IFlag {} public class Order {} public class String {} public struct Boolean {} public class Envelope<T> {} public class Svc { public void Take(Base value) {} public void Set(IFlag flag) {} public void Save(Envelope<Order> e) {} } }"),
        ("Ext/Svc.cs", "namespace App { public static class Ext { public static void Take(this Svc s, String value) {} public static void Set(this Svc s, Boolean flag) {} public static void Save(this Svc s, Envelope<String> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Boolean flag, Envelope<String> e) { s.Take(new String()); s.Set(flag); s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Ext"; 3]);
}

#[test]
fn primitive_named_type_ac_4_clr_names_without_an_in_graph_type_still_decline() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Svc { public void Name(String value) {} public void Code(Char value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s) { s.Name(5); s.Code(\"a\"); s.Name(\"ok\"); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn primitive_named_type_ac_2_a_system_qualified_alias_target_stays_the_keyword() {
    let files = [
        ("Domain/Types.cs", "using Name = App.String; namespace App { public class String {} public class Pair<TFirst, TSecond> {} public class Svc { public void Save(Pair<Name, string> p) {} public void SaveGlobal(Pair<Name, string> p) {} } }"),
        ("Use/Run.cs", "using Text = System.String; using Rooted = global::System.String; namespace App { public class Runner { public void Run(Svc s, Pair<String, Text> p, Pair<String, Rooted> g) { s.Save(p); s.SaveGlobal(g); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 2]);
}

#[test]
fn primitive_named_type_ac_1_an_array_of_a_derived_string_binds_the_base_array() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Base {} public class String : Base {} public class Svc { public void Take(Base[] values) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, String[] values) { s.Take(values); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

// --- alias targets outside the graph ---------------------------------------

#[test]
fn qualified_alias_target_ac_1_an_external_target_declines_a_bcl_type_of_its_last_name() {
    let files = [
        ("Domain/Types.cs", "using System.IO; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<Stream> e) {} } }"),
        ("Use/Run.cs", "using X = Other.Stream; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e) { s.Save(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn qualified_alias_target_ac_1_a_package_target_declines_another_package_type() {
    let files = [
        ("Domain/Types.cs", "using System.Text.Json; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<JsonSerializer> e) {} } }"),
        ("Use/Run.cs", "using Json = Newtonsoft.Json.JsonSerializer; namespace App { public class Runner { public void Run(Svc s, Envelope<Json> e) { s.Save(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn qualified_alias_target_ac_1_aliases_of_different_targets_decline() {
    let files = [
        ("Domain/Types.cs", "using P = Vendor.Stream; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<P> e) {} } }"),
        ("Use/Run.cs", "using X = Other.Stream; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e) { s.Save(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn qualified_alias_target_ac_1_a_parameter_side_target_declines_the_argument() {
    let files = [
        ("Domain/Types.cs", "using P = Other.Stream; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<P> e) {} } }"),
        ("Use/Run.cs", "using System.IO; namespace App { public class Runner { public void Run(Svc s, Envelope<Stream> e) { s.Save(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn qualified_alias_target_ac_1_a_nested_position_declines() {
    let files = [
        ("Domain/Types.cs", "using System.IO; namespace App { public class Bag<T> {} public class Envelope<T> {} public class Svc { public void Save(Envelope<Bag<Stream>> e) {} } }"),
        ("Use/Run.cs", "using X = Other.Stream; namespace App { public class Runner { public void Run(Svc s, Envelope<Bag<X>> e) { s.Save(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn qualified_alias_target_ac_1_an_external_name_inside_a_system_generic_declines() {
    let files = [
        ("Domain/Types.cs", "using System.Collections.Generic; using System.IO; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<List<Stream>> e) {} } }"),
        ("Use/Run.cs", "using Streams = System.Collections.Generic.List<Other.Stream>; namespace App { public class Runner { public void Run(Svc s, Envelope<Streams> e) { s.Save(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn qualified_alias_target_ac_1_primitive_and_nullable_last_names_outside_system_decline() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Envelope<T> {} public class Svc { public void SaveLong(Envelope<long> e) {} public void SaveInt(Envelope<int> e) {} } }"),
        ("Use/Run.cs", "using N = Other.Int64; using M = Other.Nullable<int>; namespace App { public class Runner { public void Run(Svc s, Envelope<N> n, Envelope<M> m) { s.SaveLong(n); s.SaveInt(m); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn qualified_alias_target_ac_1_the_equal_target_extension_wins_over_the_instance() {
    let files = [
        ("Domain/Types.cs", "using System.IO; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<Stream> e) {} } }"),
        ("Ext/Save.cs", "using P = Other.Stream; namespace App { public static class SvcExtensions { public static void Save(this Svc s, Envelope<P> e) {} } }"),
        ("Use/Run.cs", "using X = Other.Stream; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
}

#[test]
fn qualified_alias_target_ac_2_an_external_target_declines_the_in_graph_type_of_its_last_name() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void SaveOrder(Envelope<Order> e) {} } }"),
        ("Use/Run.cs", "using Shadow = Other.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<Shadow> e) { s.SaveOrder(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn qualified_alias_target_ac_2_an_external_name_inside_a_system_generic_declines_the_in_graph_type()
{
    let files = [
        ("Domain/Types.cs", "using System.Collections.Generic; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void Save(Envelope<List<Order>> e) {} } }"),
        ("Use/Run.cs", "using Orders = System.Collections.Generic.List<Other.Order>; namespace App { public class Runner { public void Run(Svc s, Envelope<Orders> e) { s.Save(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn qualified_alias_target_ac_3_two_spellings_of_one_external_target_admit() {
    let files = [
        ("Domain/Types.cs", "using P = global::Other.Stream; namespace App { public class Bag<T> {} public class Envelope<T> {} public class Svc { public void Save(Envelope<P> e) {} public void SaveBag(Envelope<Bag<P>> e) {} } }"),
        ("Use/Run.cs", "using X = Other.Stream; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e, Envelope<Bag<X>> bag) { s.Save(e); s.SaveBag(bag); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 2]);
}

#[test]
fn qualified_alias_target_ac_3_a_namespace_level_single_name_target_admits() {
    let files = [
        ("Domain/Types.cs", "using System.IO; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<Stream> e) {} } }"),
        ("Use/Run.cs", "using System.IO; namespace App { using S = Stream; public class Runner { public void Run(Svc s, Envelope<S> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn qualified_alias_target_ac_3_system_and_primitive_targets_admit() {
    let files = [
        ("Domain/Types.cs", "using System; using System.IO; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<Stream> e) {} public void SaveId(Envelope<Guid> e) {} } }"),
        ("Use/Run.cs", "using S = System.IO.Stream; using G = global::System.Guid; namespace App { public class Runner { public void Run(Svc s, Envelope<S> e, Envelope<G> id) { s.Save(e); s.SaveId(id); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 2]);
}

#[test]
fn qualified_alias_target_ac_3_a_qualified_in_graph_name_resolves_by_its_written_text() {
    let files = [
        ("Domain/Types.cs", "using System.Collections.Generic; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void SaveList(Envelope<List<Order>> e) {} } }"),
        ("Billing/Order.cs", "namespace Billing { public class Order {} }"),
        ("Use/Run.cs", "using Orders = System.Collections.Generic.List<App.Order>; namespace Use { public class Runner { public void Run(App.Svc s, App.Envelope<Orders> e) { s.SaveList(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn qualified_alias_target_ac_4_a_tuple_target_makes_no_spelling_claim() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Envelope<T> {} public class Svc { public void SaveInt(Envelope<int> e) {} public void SaveText(Envelope<string> e) {} } }"),
        ("Use/Run.cs", "using Pair = (int, string); namespace App { public class Runner { public void Run(Svc s, Envelope<Pair> e) { s.SaveInt(e); s.SaveText(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn qualified_alias_target_ac_1_a_namespace_that_only_starts_with_system_keeps_its_text() {
    let files = [
        ("Domain/Types.cs", "using System.IO; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<Stream> e) {} } }"),
        ("Use/Run.cs", "using X = SystemExtras.Stream; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e) { s.Save(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

// --- non-ASCII names in generic type arguments ----------------------------

#[test]
fn non_ascii_type_argument_ac_1_non_ascii_names_admit() {
    let files = [
        ("Domain/Types.cs", "using É = App.Order; using Ö = App.Ördnung; using O = App.Order; using 注文 = App.Order; using З = App.Заказ; namespace App { public class Order {} public class Ördnung {} public class Заказ {} public class Bag<T> {} public class Envelope<T> {} public class Hülle<T> {} public class Pair<TFirst, TSecond> {} public class Svc { public void SaveIntake(Envelope<É> e) {} public void SaveArgAlias(Envelope<Order> e) {} public void SaveOrd(Envelope<Ö> e) {} public void SaveHead(Hülle<O> e) {} public void SaveCjk(Envelope<注文> e) {} public void SaveNested(Envelope<Bag<З>> e) {} public void SaveArray(Envelope<З[]> e) {} public void SavePair(Pair<int, З> p) {} } }"),
        ("Use/Run.cs", "using É = App.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<Order> intake, Envelope<É> aliasArg, Envelope<Ördnung> ord, Hülle<Order> head, Envelope<Order> cjk, Envelope<Bag<Заказ>> nested, Envelope<Заказ[]> array, Pair<int, Заказ> pair) { s.SaveIntake(intake); s.SaveArgAlias(aliasArg); s.SaveOrd(ord); s.SaveHead(head); s.SaveCjk(cjk); s.SaveNested(nested); s.SaveArray(array); s.SavePair(pair); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 8]);
}

#[test]
fn non_ascii_type_argument_ac_2_external_targets_compare_by_written_text() {
    let files = [
        ("Domain/Types.cs", "extern alias Ä; using P = Vendör.Order; using Q = Ä::Vendor.Order; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void SaveText(Envelope<P> e) {} public void SaveQualified(Envelope<Q> e) {} public void SaveShadow(Envelope<P> e) {} } }"),
        ("Use/Run.cs", "extern alias Ä; using Y = Vendör.Order; using Z = Ä::Vendor.Order; namespace App { public class Runner { public void Run(Svc s, Envelope<Y> text, Envelope<Z> qualified, Envelope<Order> shadow) { s.SaveText(text); s.SaveQualified(qualified); s.SaveShadow(shadow); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 2]);
}

#[test]
fn non_ascii_type_argument_ac_3_a_qualifier_after_a_multibyte_character_does_not_panic() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Envelope<T> {} }"),
        ("Domain/Qualified.cs", "extern alias Ä; using X = Ä::Vendor.Order; namespace App { public class SvcQualified { public void Save(Envelope<X> e) {} } }"),
        ("Domain/Marked.cs", "extern alias Cafe\u{301}; using X = Cafe\u{301}::Vendor.Order; namespace App { public class SvcMarked { public void Save(Envelope<X> e) {} } }"),
        ("Domain/Malformed.cs", "using X = A€::Vendor.Order; namespace App { public class SvcMalformed { public void Save(Envelope<X> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(SvcQualified q, SvcMarked m, SvcMalformed b, Envelope<Order> e) { q.Save(e); m.Save(e); b.Save(e); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn non_ascii_type_argument_ac_4_distinct_and_unreadable_names_still_decline() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class Customer {} public class Order\u{301} {} public class Äpfel {} public class Öl {} public class Envelope<T> {} }"),
        ("Domain/Alias.cs", "using É = App.Order; namespace App { public class SvcAlias { public void Save(Envelope<É> e) {} } }"),
        ("Domain/Kind.cs", "namespace App { public class SvcKind { public void Save(Envelope<Äpfel> e) {} } }"),
        ("Domain/Marked.cs", "namespace App { public class SvcMarked { public void Save(Envelope<Order\u{301}> e) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this SvcKind s, Envelope<Öl> e) {} } }"),
        ("Use/Run.cs", "using Ö = App.Öl; namespace App { public class Runner { public void Run(SvcAlias a, SvcKind k, SvcMarked m, Envelope<Customer> customer, Envelope<Ö> oil, Envelope<Order> order) { a.Save(customer); k.Save(oil); m.Save(order); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
}

#[test]
fn qualified_alias_target_ac_3_spacing_inside_a_written_target_admits_the_same_text() {
    let files = [
        ("Domain/Types.cs", "using P = System.Collections.Generic.List<Other.Stream>; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<P> e) {} } }"),
        ("Use/Run.cs", "using X = System.Collections.Generic.List< Other . Stream >; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

// --- a CLR primitive name inside a longer non-ASCII name -------------------

#[test]
fn non_ascii_primitive_name_ac_1_an_alias_of_a_non_ascii_primitive_named_type_admits() {
    let files = [
        ("Domain/Types.cs", "using A = App.ÄString; namespace App { public class ÄString {} public class Envelope<T> {} public class Svc { public void Save(Envelope<A> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<ÄString> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn non_ascii_primitive_name_ac_1_an_alias_name_holding_a_primitive_name_admits() {
    let files = [
        ("Domain/Types.cs", "using ÄString = App.Order; namespace App { public class Order {} public class Envelope<T> {} public class Svc { public void Save(Envelope<ÄString> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<Order> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn non_ascii_primitive_name_ac_1_a_non_ascii_primitive_struct_admits() {
    let files = [
        ("Domain/Types.cs", "using N = App.ÄInt32; namespace App { public struct ÄInt32 {} public class Envelope<T> {} public class Svc { public void Save(Envelope<N> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<ÄInt32> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn non_ascii_primitive_name_ac_1_nested_type_arguments_admit() {
    let files = [
        ("Domain/Types.cs", "using A = App.ÄString; namespace App { public class ÄString {} public class Bag<T> {} public class Pair<TFirst, TSecond> {} public class Svc { public void Save(Pair<int, Bag<A>> p) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Pair<int, Bag<ÄString>> p) { s.Save(p); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn non_ascii_primitive_name_ac_1_a_primitive_name_suffix_admits() {
    let files = [
        ("Domain/Types.cs", "using S = App.StringÄ; namespace App { public class StringÄ {} public class Envelope<T> {} public class Svc { public void Save(Envelope<S> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<StringÄ> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn non_ascii_primitive_name_ac_1_an_in_graph_string_beside_the_non_ascii_name_admits() {
    let files = [
        ("Domain/Types.cs", "using A = App.ÄString; namespace App { public class String {} public class ÄString {} public class Envelope<T> {} public class Svc { public void Save(Envelope<A> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<ÄString> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn non_ascii_primitive_name_ac_2_in_graph_names_that_differ_in_primitive_case_decline() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class ÄString {} public class Ästring {} public class Envelope<T> {} public class Svc { public void Save(Envelope<ÄString> e) {} } }"),
        ("Use/Run.cs", "using A = App.Ästring; namespace App { public class Runner { public void Run(Svc s, Envelope<A> e) { s.Save(e); } } }"),
    ];
    assert!(!targets(&files).iter().any(|target| target == "App.Svc"));
}

#[test]
fn non_ascii_primitive_name_ac_2_a_bare_argument_name_that_differs_declines() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class ÄString {} public class Ästring {} public class Envelope<T> {} public class Svc { public void Save(Envelope<ÄString> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<Ästring> e) { s.Save(e); } } }"),
    ];
    assert!(!targets(&files).iter().any(|target| target == "App.Svc"));
}

#[test]
fn non_ascii_primitive_name_ac_2_the_instance_declines_and_the_extension_binds() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class ÄString {} public class Ästring {} public class Envelope<T> {} public class Svc { public void Save(Envelope<ÄString> e) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this Svc s, Envelope<Ästring> e) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, Envelope<Ästring> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
}

#[test]
fn non_ascii_primitive_name_ac_2_external_names_that_differ_in_primitive_case_decline() {
    let files = [
        ("Domain/Types.cs", "using P = Vendor.ÄString; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<P> e) {} } }"),
        ("Use/Run.cs", "using X = Vendor.Ästring; namespace App { public class Runner { public void Run(Svc s, Envelope<X> e) { s.Save(e); } } }"),
    ];
    assert!(!targets(&files).iter().any(|target| target == "App.Svc"));
}

#[test]
fn non_ascii_primitive_name_ac_2_an_external_name_on_both_sides_admits() {
    let files = [
        ("Domain/Types.cs", "using P = Vendor.ÄString; namespace App { public class Envelope<T> {} public class Svc { public void Save(Envelope<P> e) {} } }"),
        ("Use/Run.cs", "using P = Vendor.ÄString; namespace App { public class Runner { public void Run(Svc s, Envelope<P> e) { s.Save(e); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"]);
}

#[test]
fn non_ascii_primitive_name_ac_3_top_level_names_that_are_not_the_parameter_decline() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Order {} public class ÄString {} public class StringÄ {} public class Svc { public void Save(Order o) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, ÄString first, StringÄ second) { s.Save(first); s.Save(second); } } }"),
    ];
    assert!(!targets(&files).iter().any(|target| target == "App.Svc"));
}

#[test]
fn non_ascii_primitive_name_ac_3_the_string_argument_binds_the_extension() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class ÄString {} public class Svc { public void Save(ÄString value) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this Svc s, string value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, string value) { s.Save(value); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
}

#[test]
fn non_ascii_primitive_name_ac_3_a_non_ascii_struct_argument_binds_the_extension() {
    let files = [
        ("Domain/Types.cs", "namespace App { public struct ÄInt32 {} public class Svc { public void Save(long value) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this Svc s, ÄInt32 value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, ÄInt32 value) { s.Save(value); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
}

#[test]
fn non_ascii_primitive_name_ac_3_an_in_graph_string_parameter_keeps_the_extension() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class String {} public class ÄString {} public class Svc { public void Save(String value) {} } }"),
        ("Ext/Save.cs", "namespace App { public static class SvcExtensions { public static void Save(this Svc s, ÄString value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, ÄString value) { s.Save(value); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.SvcExtensions"]);
}

#[test]
fn non_ascii_primitive_name_ac_3_an_incompatible_group_declines() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class ÄString {} public class Sender { public void Deliver(string body) {} public void Deliver(bool flag) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Sender sender, ÄString value) { sender.Deliver(value); } } }"),
    ];
    assert!(targets(&files).is_empty());
}

#[test]
fn non_ascii_primitive_name_ac_3_the_matching_calls_keep_the_instance_edge() {
    let files = [
        ("Domain/Types.cs", "namespace App { public class Base {} public class ÄString : Base { public static implicit operator string(ÄString value) => \"\"; } public class Svc { public void Save(ÄString value) {} public void SaveBase(Base value) {} public void SaveText(string value) {} } }"),
        ("Use/Run.cs", "namespace App { public class Runner { public void Run(Svc s, ÄString value) { s.Save(value); s.SaveBase(value); s.SaveText(value); } } }"),
    ];
    assert_eq!(targets(&files), vec!["App.Svc"; 3]);
}
