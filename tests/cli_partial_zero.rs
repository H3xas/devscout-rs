//! An empty answer names the uses that the index does not record, so that no
//! reader takes it for proof of an unused symbol. Each named use has a fixture
//! that really gives no row, and the documents state the exit codes that the
//! binary returns.

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use std::collections::BTreeSet;
use std::process::Output;

use fixture::{stdout_of, Fixture};
use serde_json::Value;

const VERBS: [&str; 4] = ["refs", "read", "tests", "impact"];
const NOTE: &str = "index coverage: not indexed: ";
const END: &str = "; an empty answer does not mean that the symbol is unused";

const TYPE: &str = "an attribute, an `is` or `as` test, an array creation, a `using static` import";
const MEMBER: &str = "a write without a receiver, an event or a delegate call without a receiver, a method passed as a value without a receiver, a bare constant in an attribute or in a pattern other than a relational one, a bare name as the source or a key of a `join`, a member named in a property pattern, a bare name in `nameof`, a use without a receiver in or after a member that the parser could not read in full, a use without a receiver whose owner is not certain, a use through `using static`, a call on a new object, a call on a cast, a call on a `dynamic` value";
const RUST_ITEM: &str =
    "a path from another workspace package, a use in code that a macro generates";
const RUST_FUNCTION: &str = "a method call on a value other than `self`, a `self` call in a trait, a `self` call on a type parameter or in a wrapper, a `self` call through `Deref`, a path from another workspace package, a use in code that a macro generates";
const TYPESCRIPT: &str =
    "a member call, a read that is not a plain name in a JSX attribute or an object value, a function passed as an argument, a type annotation";

const CSHARP_FILES: &[(&str, &str)] = &[
    (
        "src/Lib.cs",
        "namespace App;\npublic class MarkAttribute : System.Attribute { }\npublic class Shape { }\npublic class Cell { }\npublic static class Tools { public static void Help() { } }\npublic class Thing\n{\n    public int Size;\n    public int Written;\n    public int Matched;\n    public int Named;\n    public int[] Joined;\n    public System.Action Hook;\n    public event System.Action Fired;\n    public const int Top = 3;\n    public const int Mark = 4;\n    public const int Bound = 5;\n    public void OnNew() { }\n    public void OnCast() { }\n    public void OnDynamic() { }\n    public void Used() { }\n    void Own() { }\n    void Passed() { }\n    public void Run(int n, object o, int[] all) { Own(); var size = Size; Written = 1; var name = nameof(Named); Hook(); Fired(); System.Action a = Passed; if (n is Top) { } if (n is > Bound) { } if (o is Thing { Matched: 1 }) { } var q = from x in all join y in Joined on x equals y select x; }\n    [System.Obsolete(Mark)] public void Old() { }\n}\npublic class Odd : Outside.Base\n{\n    void Tap(int n) { }\n    public void Go() { Tap(1); }\n}\npublic enum Color { Red, Blue }\n",
    ),
    (
        "src/Torn.cs",
        "namespace App;\npublic class Torn\n{\n    public int Lost;\n    int _kept;\n    public void Go(Torn t) { t?._kept = 1; var n = Lost; }\n}\npublic class Hull\n{\n    public int Later;\n    public class Rib\n    {\n        Rib _next;\n        int _kept;\n        void Go() { _next?._kept = 1; }\n        int Size() => Later;\n    }\n}\n",
    ),
    (
        "src/User.cs",
        "using static App.Tools;\nnamespace App;\n[Mark]\npublic class User\n{\n    public void Go(object o, dynamic d, Thing t)\n    {\n        Help();\n        new Thing().OnNew();\n        ((Thing)o).OnCast();\n        d.OnDynamic();\n        t.Used();\n        if (o is Shape) { }\n        var cells = new Cell[3];\n    }\n}\n",
    ),
];

const RUST_FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\"]\n"),
    (
        "a/Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    ),
    (
        "a/src/lib.rs",
        "pub struct Shared;\npub struct Made;\npub struct Thing;\nimpl Thing {\n    pub fn on_value(&self) {}\n    pub fn on_self(&self) {}\n    pub fn go(&self) { self.on_self(); }\n    pub fn on_wrapped(&self) {}\n    pub fn wrapped(self: std::rc::Rc<Self>) { self.on_wrapped(); }\n}\npub trait Step {\n    fn on_trait(&self) {}\n    fn go_on(&self) { self.on_trait(); }\n}\npub trait Any { fn on_any(&self); fn go_any(&self); }\nimpl<T> Any for T { fn on_any(&self) {} fn go_any(&self) { self.on_any(); } }\npub struct Outer(Thing);\nimpl Thing { pub fn on_inner(&self) {} }\nimpl std::ops::Deref for Outer { type Target = Thing; fn deref(&self) -> &Thing { &self.0 } }\nimpl Outer { pub fn go_in(&self) { self.on_inner(); } }\npub fn across() {}\npub fn generated() {}\nmacro_rules! gen { () => { fn made() { generated(); let _m = Made; } } }\ngen!();\npub fn local(x: Thing) { x.on_value(); }\npub fn called() {}\npub fn caller() { called(); }\n",
    ),
    (
        "b/Cargo.toml",
        "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[dependencies]\na = { path = \"../a\" }\n",
    ),
    (
        "b/src/lib.rs",
        "pub fn go() { a::across(); let _s: Option<a::Shared> = None; }\n",
    ),
];

const TYPESCRIPT_FILES: &[(&str, &str)] = &[
    (
        "src/all.ts",
        "class Box { open() {} }\nconst LIMIT = 3;\nfunction passed() {}\ninterface Options { n: number }\nexport function run(box: any, o: Options) { box.open(); [1].forEach(passed); return LIMIT + 1; }\n",
    ),
    (
        "src/plain.js",
        "class JsBox { shut() {} }\nfunction jsPassed() {}\nexport function go(b) { b.shut(); [1].forEach(jsPassed); }\n",
    ),
];

fn run(fx: &Fixture, args: &[&str], code: i32) -> Output {
    let out = fx.run(args);
    assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
    out
}

fn note_of(fx: &Fixture, args: &[&str], code: i32) -> Option<String> {
    let text = stdout_of(&run(fx, args, code));
    let mut notes = text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.starts_with(NOTE));
    let (at, note) = notes.next()?;
    assert!(notes.next().is_none(), "one note: {text}");
    // The note is the last line, or `next:` follows it.
    let after = text.lines().nth(at + 1);
    assert!(after.is_none_or(|l| l.starts_with("next: ")), "{text}");
    let shapes = note.strip_prefix(NOTE).unwrap().strip_suffix(END);
    Some(shapes.unwrap_or_else(|| panic!("{note}")).to_string())
}

fn shapes_of(fx: &Fixture, verb: &str, seed: &str) -> Option<BTreeSet<String>> {
    shapes_in(fx, &[verb, seed])
}

fn shapes_in(fx: &Fixture, args: &[&str]) -> Option<BTreeSet<String>> {
    let out = fx.run(&[args, &["--json"]].concat());
    let answer: Value = serde_json::from_str(&stdout_of(&out)).unwrap();
    let shapes = answer.get("indexCoverage")?.get("unindexedCallShapes")?;
    let shapes = shapes.as_array().unwrap().iter();
    Some(shapes.map(|s| s.as_str().unwrap().to_string()).collect())
}

fn set(text: &str) -> BTreeSet<String> {
    text.split(", ").map(str::to_string).collect()
}

fn csharp() -> Fixture {
    Fixture::mapped("partial-csharp", CSHARP_FILES).0
}

fn rust() -> Fixture {
    Fixture::mapped("partial-rust", RUST_FILES).0
}

fn typescript() -> Fixture {
    Fixture::mapped("partial-ts", TYPESCRIPT_FILES).0
}

#[test]
fn partial_zero_ac_9_text_and_json() {
    crate::test_process::run_test(None, || {
        let fx = csharp();
        for (seed, code, shapes) in [("Shape", 0, TYPE), ("Thing.OnCast", 3, MEMBER)] {
            for args in [&["refs", seed][..], &["refs", seed, "--compact"]] {
                assert_eq!(note_of(&fx, args, code).as_deref(), Some(shapes));
            }
            assert_eq!(shapes_of(&fx, "refs", seed), Some(set(shapes)));
        }
        let text = stdout_of(&run(&fx, &["refs", "Shape", "--json"], 0));
        let freshness = text.find(",\"freshness\":").unwrap();
        assert!(
            freshness < text.find(",\"indexCoverage\":").unwrap(),
            "{text}"
        );

        // An answer with rows and an unknown name are no partial zero.
        for (seed, code) in [("Thing.Used", 0), ("Thing", 0), ("NoSuchName", 3)] {
            assert_eq!(note_of(&fx, &["refs", seed], code), None, "{seed}");
            assert_eq!(shapes_of(&fx, "refs", seed), None, "{seed}");
        }
    })
}

#[test]
fn partial_zero_ac_9_verbs_and_languages() {
    crate::test_process::run_test(None, || {
        let both = format!("{TYPE}, {MEMBER}");
        let csharp = csharp();
        let rust = rust();
        let typescript = typescript();
        // `tests` and `impact` answer a member as its declaring type, so there
        // both lists apply, as for a file.
        for (fx, seed, own, wide) in [
            (&csharp, "Shape", TYPE, TYPE),
            (&csharp, "Tools.Help", MEMBER, both.as_str()),
            (&rust, "Made", RUST_ITEM, RUST_ITEM),
            (&rust, "across", RUST_FUNCTION, RUST_FUNCTION),
            (&typescript, "Box", TYPESCRIPT, TYPESCRIPT),
            (&typescript, "jsPassed", TYPESCRIPT, TYPESCRIPT),
        ] {
            for verb in VERBS {
                let expected = if matches!(verb, "refs" | "read") {
                    own
                } else {
                    wide
                };
                let code = fx.run(&[verb, seed]).status.code().unwrap();
                let note = note_of(fx, &[verb, seed], code);
                assert_eq!(note.as_deref(), Some(expected), "{verb} {seed}");
                assert_eq!(
                    shapes_of(fx, verb, seed),
                    Some(set(expected)),
                    "{verb} {seed}"
                );
            }
        }
        let file = note_of(&csharp, &["impact", "src/User.cs"], 3);
        assert_eq!(file.as_deref(), Some(both.as_str()));
    })
}

#[test]
fn partial_zero_ac_9_each_section_states_its_own_shapes() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::mapped(
            "partial-sections",
            &[
                ("src/One.cs", "namespace A;\npublic class Twin { }\n"),
                (
                    "src/Two.cs",
                    "namespace B;\npublic class Twin { }\npublic class User { Twin held; }\n",
                ),
            ],
        )
        .0;
        let args = ["refs", "Twin", "--pick", "all"];
        let text = stdout_of(&run(&fx, &args, 0));
        let sections: Vec<&str> = text.split("candidate 2 of 2: ").collect();
        assert!(
            sections[0].contains(&format!("{NOTE}{TYPE}{END}")),
            "{text}"
        );
        assert!(!sections[1].contains(NOTE), "a section with rows: {text}");

        let json = stdout_of(&run(&fx, &[&args[..], &["--json"]].concat(), 0));
        let answer: Value = serde_json::from_str(&json).unwrap();
        assert!(answer.get("indexCoverage").is_none(), "{json}");
        let own = |at: usize| answer["sections"][at]["answer"].get("indexCoverage");
        assert!(own(0).is_some() && own(1).is_none(), "{json}");
    })
}

// A row of any section is a row, also when nothing calls the symbol.
#[test]
fn partial_zero_ac_9_an_answer_with_a_row_in_any_section_is_not_empty() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::mapped(
            "partial-sides",
            &[
                ("src/Lib.cs", "namespace App;\npublic class Shape { }\npublic interface IRun { void Go(); }\npublic class Base { public virtual void Turn() { } }\npublic record Started;\n"),
                ("src/User.cs", "namespace App;\npublic class User : IRun\n{\n    Shape held;\n    public void Go() { }\n}\npublic class Lone { Shape held; }\npublic class Child : Base { public override void Turn() { } }\npublic class Handler : IConsumer<Started> { }\npublic class Setup\n{\n    void Add(IServiceCollection s) { s.AddScoped<IRun, User>(); s.AddScoped<Base, Child>(); }\n}\n"),
                ("tests/SenderTests.cs", "namespace App;\npublic class SenderTests\n{\n    [Fact] public void Go(IBus bus) { bus.Publish(new Started()); }\n}\n"),
            ],
        )
        .0;
        for (args, row) in [
            (&["refs", "Lone", "--out"][..], "uses-type  -> src/Lib.cs"),
            (&["refs", "IRun.Go"], "  implements (1)"),
            (&["read", "IRun.Go"], "  implements (1)"),
            (&["refs", "Base.Turn"], "  overrides (1)"),
            (&["refs", "Handler"], "bus-hop (1)"),
            (&["read", "Handler"], "bus-hop (1)"),
            (&["tests", "Handler"], "bus-hop (1)"),
            (&["impact", "Handler"], "tests/SenderTests.cs"),
        ] {
            let text = stdout_of(&fx.run(args));
            assert!(text.contains(row), "{args:?}: {text}");
            assert!(!text.contains(NOTE), "{args:?}: {text}");
            assert_eq!(shapes_in(&fx, args), None, "{args:?}");
        }
        // The same symbol without its rows is an empty answer.
        assert!(stdout_of(&fx.run(&["refs", "Lone"])).contains(NOTE));
        assert!(shapes_in(&fx, &["refs", "Lone"]).is_some());
    })
}

#[test]
fn partial_zero_ac_9_every_empty_section_counts() {
    crate::test_process::run_test(None, || {
        let script = "export class Twin { }\n";
        let class = "namespace z;\npublic class Twin { }\n";
        for (one, two) in [("src/a.ts", "src/z.cs"), ("src/z.ts", "src/a.cs")] {
            let files = [(one, script), (two, class), ("src/Old.vb", "' Twin\n")];
            let fx = Fixture::mapped("partial-mixed", &files).0;
            let args = ["refs", "Twin", "--pick", "all"];
            let text = stdout_of(&fx.run(&args));
            assert_eq!(text.matches(NOTE).count(), 2, "{text}");
            let unread = "\nindex coverage: not read: 1 .vb";
            assert_eq!(text.matches(unread).count(), 1, "{text}");
            // The TypeScript section alone says nothing about C# callers.
            let nth = |n| stdout_of(&fx.run(&["refs", "Twin", "--pick", n]));
            let alone = [nth("1"), nth("2")].map(|text| text.contains("not read: 1 .vb"));
            assert_eq!(alone.iter().filter(|said| **said).count(), 1, "{text}");
        }
    })
}

#[test]
fn partial_zero_ac_9_each_shape_gives_no_edge() {
    crate::test_process::run_test(None, || {
        for (fx, listed, proofs) in [
            (
                csharp(),
                [TYPE, MEMBER].join(", "),
                &[
                    ("an attribute", "MarkAttribute"),
                    ("an `is` or `as` test", "Shape"),
                    ("an array creation", "Cell"),
                    ("a `using static` import", "Tools"),
                    ("a write without a receiver", "Thing.Written"),
                    ("an event or a delegate call without a receiver", "Thing.Hook"),
                    ("an event or a delegate call without a receiver", "Thing.Fired"),
                    ("a method passed as a value without a receiver", "Thing.Passed"),
                    ("a bare constant in an attribute or in a pattern other than a relational one", "Thing.Top"),
                    ("a bare constant in an attribute or in a pattern other than a relational one", "Thing.Mark"),
                    ("a bare name as the source or a key of a `join`", "Thing.Joined"),
                    ("a member named in a property pattern", "Thing.Matched"),
                    ("a bare name in `nameof`", "Thing.Named"),
                    (
                        "a use without a receiver in or after a member that the parser could not read in full",
                        "Torn.Lost",
                    ),
                    (
                        "a use without a receiver in or after a member that the parser could not read in full",
                        "Hull.Later",
                    ),
                    ("a use without a receiver whose owner is not certain", "Odd.Tap"),
                    ("a use through `using static`", "Tools.Help"),
                    ("a call on a new object", "Thing.OnNew"),
                    ("a call on a cast", "Thing.OnCast"),
                    ("a call on a `dynamic` value", "Thing.OnDynamic"),
                ][..],
            ),
            (
                rust(),
                RUST_FUNCTION.to_string(),
                &[
                    ("a method call on a value other than `self`", "on_value"),
                    ("a `self` call in a trait", "on_trait"),
                    ("a `self` call on a type parameter or in a wrapper", "a/src/lib.rs#T::on_any"),
                    ("a `self` call on a type parameter or in a wrapper", "on_wrapped"),
                    ("a `self` call through `Deref`", "on_inner"),
                    ("a path from another workspace package", "across"),
                    ("a path from another workspace package", "Shared"),
                    ("a use in code that a macro generates", "generated"),
                    ("a use in code that a macro generates", "Made"),
                ],
            ),
            (
                typescript(),
                TYPESCRIPT.to_string(),
                &[
                    ("a member call", "Box"),
                    ("a member call", "JsBox"),
                    (
                        "a read that is not a plain name in a JSX attribute or an object value",
                        "LIMIT",
                    ),
                    ("a function passed as an argument", "passed"),
                    ("a function passed as an argument", "jsPassed"),
                    ("a type annotation", "Options"),
                ],
            ),
        ] {
            let proven: BTreeSet<String> = proofs.iter().map(|(s, _)| s.to_string()).collect();
            assert_eq!(proven, set(&listed), "each listed shape has a fixture");
            for (shape, seed) in proofs {
                let text = stdout_of(&fx.run(&["refs", seed]));
                assert!(text.contains("0 inbound"), "{shape}, {seed}: {text}");
                let shapes = shapes_of(&fx, "refs", seed).unwrap_or_default();
                assert!(shapes.contains(*shape), "{shape}, {seed}: {text}");
            }
        }
        // The neighbours that do give an edge, so the fixtures are read at all.
        for (fx, seed) in [
            (csharp(), "Thing.Used"),
            (csharp(), "Thing.Own"),
            (csharp(), "Thing.Size"),
            (csharp(), "Thing.Bound"),
            (rust(), "called"),
            (rust(), "on_self"),
        ] {
            let text = stdout_of(&run(&fx, &["refs", seed], 0));
            assert!(text.contains("1 inbound"), "{text}");
        }
    })
}

/// The status of an empty resolved answer: `refs`, `read`, `tests`, `impact`.
const EMPTY_CODES: [(&str, [i32; 4]); 6] = [
    ("Shape", [0, 0, 0, 3]),
    ("Color.Red", [0, 0, 0, 3]),
    ("Tools.Help", [3, 3, 0, 3]),
    ("Made", [0, 0, 0, 3]),
    ("across", [0, 0, 0, 3]),
    ("Box", [3, 0, 0, 3]),
];

fn assert_empty_codes() {
    let (csharp, rust, typescript) = (csharp(), rust(), typescript());
    for (seed, codes) in EMPTY_CODES {
        let fx = match seed {
            "Made" | "across" => &rust,
            "Box" => &typescript,
            _ => &csharp,
        };
        for (verb, code) in VERBS.iter().zip(codes) {
            assert!(note_of(fx, &[verb, seed], code).is_some(), "{verb} {seed}");
        }
    }
}

#[test]
fn partial_zero_ac_9_exit_codes() {
    crate::test_process::run_test(None, assert_empty_codes)
}

#[test]
fn documented_codes_ac_10_guide_and_page() {
    crate::test_process::run_test(None, || {
        let guide = include_str!("../docs/agent-guide.md");
        let outcomes: Vec<(&str, i32)> = guide
            .lines()
            .filter_map(|line| line.strip_prefix("- `")?.split_once("` (exit "))
            .map(|(word, rest)| (word, rest[..1].parse().unwrap()))
            .collect();
        let fx = Fixture::mapped(
            "documented-codes",
            &[
                ("src/One.cs", "namespace A;\npublic class Twin { }\npublic class Lone { public void Idle() { } }\n"),
                ("src/Two.cs", "namespace B;\npublic class Twin { }\n"),
            ],
        )
        .0;
        for (seed, word, code) in [
            ("Lone", "hit", 0),
            ("Lone.Idle", "zero-hit", 3),
            ("Twin", "ambiguous", 1),
            ("NoSuchName", "fallback-advised", 3),
        ] {
            let out = run(&fx, &["refs", seed, "--json"], code);
            let answer: Value = serde_json::from_str(&stdout_of(&out)).unwrap();
            assert_eq!(answer["outcome"], word, "{seed}");
            assert!(outcomes.contains(&(word, code)), "{word}: {outcomes:?}");
        }
        assert_eq!(outcomes.len(), 4, "{outcomes:?}");

        let page = include_str!("../docs/reference/exit-codes.md");
        let row = |code: i32| {
            let start = format!("| {code} | ");
            page.lines().find(|l| l.starts_with(&start)).unwrap()
        };
        assert!(row(0).contains("every resolved `tests` answer"));
        assert!(row(0).contains("a C# type, an enum member or a Rust item"));
        assert!(row(1).contains("an ambiguous seed"));
        assert!(!row(1).contains("unresolved seed"));
        assert!(row(3).contains("when nothing matches the seed"));
        assert!(row(3).contains("a C# member that is not an enum member"));
        assert!(row(3).contains("reaches no other file, also for a C# type or a Rust item"));
        assert!(guide.contains("a C# enum member or a Rust item"));
        assert!(guide.contains("An empty `impact` always gives it"));
        assert_empty_codes();
    })
}
