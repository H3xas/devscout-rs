//! Seeds that name a nested C# type or its member with dots: the answer is the
//! one the full id gives, several matches are listed, and a seed that names
//! something else keeps that answer.

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use fixture::{stdout_of, Fixture};

const VERBS: [&str; 4] = ["refs", "read", "impact", "tests"];

fn answer(fx: &Fixture, verb: &str, seed: &str) -> (Option<i32>, String) {
    let out = fx.run(&[verb, seed]);
    (out.status.code(), stdout_of(&out))
}

const NESTED: &str = "namespace App;\npublic class Constants\n{\n    public class Codes\n    {\n        public void Run() { }\n    }\n}\n";
const CALLER: &str =
    "namespace App;\npublic class Caller\n{\n    public void Go(Constants.Codes c) { c.Run(); }\n}\n";

#[test]
fn nested_seed_ac_6_spellings() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped(
            "nested-spellings",
            &[("src/Constants.cs", NESTED), ("src/Caller.cs", CALLER)],
        );
        for (id, spellings) in [
            (
                "App.Constants+Codes.Run",
                &[
                    "Codes.Run",
                    "Constants.Codes.Run",
                    "App.Constants.Codes.Run",
                ][..],
            ),
            (
                "App.Constants+Codes",
                &["Constants.Codes", "App.Constants.Codes"][..],
            ),
        ] {
            for verb in VERBS {
                let (code, text) = answer(&fx, verb, id);
                assert_eq!(code, Some(0), "{verb} {id}: {text}");
                let answered = |seed: &str| {
                    let (code, text) = answer(&fx, verb, seed);
                    // Only the echo of the seed can differ.
                    (
                        code,
                        text.replacen(&format!("impact: {seed} "), "impact: ", 1),
                    )
                };
                for spelling in spellings {
                    assert_eq!(
                        answered(spelling),
                        answered(id),
                        "`{verb} {spelling}` answers as `{verb} {id}`"
                    );
                }
            }
        }
    })
}

#[test]
fn nested_seed_ac_6_impact_reads_a_namespace_tail() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped(
            "nested-tail",
            &[
                (
                    "src/User.cs",
                    "namespace Shop.App;\npublic class User { }\n",
                ),
                (
                    "src/Desk.cs",
                    "namespace Shop.App;\npublic class Desk { public User Owner; }\n",
                ),
            ],
        );
        let (code, text) = answer(&fx, "impact", "App.User");
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains("src/Desk.cs"), "{text}");
    })
}

#[test]
fn nested_seed_ac_6_ambiguous() {
    crate::test_process::run_test(None, || {
        // The short type name fits both twins, so the caller spells it in full.
        let caller = CALLER.replace("Constants.Codes c", "App.Constants.Codes c");
        let twin = NESTED.replace("namespace App;", "namespace Lib;");
        let (fx, _) = Fixture::mapped(
            "nested-ambiguous",
            &[
                ("src/Constants.cs", NESTED),
                ("src/Lib.cs", &twin),
                ("src/Caller.cs", &caller),
            ],
        );
        for verb in VERBS {
            let (code, text) = answer(&fx, verb, "Constants.Codes");
            assert_eq!(code, Some(1), "{verb}: {text}");
            for id in ["App.Constants+Codes", "Lib.Constants+Codes"] {
                assert!(text.contains(id), "{verb}: {text}");
            }
        }
        for verb in ["refs", "read"] {
            let (code, text) = answer(&fx, verb, "Constants.Codes.Run");
            assert_eq!(code, Some(0), "one owner has a caller: {text}");
            assert!(text.starts_with("App.Constants+Codes.Run"), "{text}");
        }
        for verb in ["impact", "tests"] {
            let (code, text) = answer(&fx, verb, "Constants.Codes.Run");
            assert_eq!(code, Some(1), "{verb}: {text}");
            assert!(text.contains("2 candidates"), "{verb}: {text}");
        }

        fx.remove("src/Caller.cs");
        let map = fx.run(&["map", "."]);
        assert!(map.status.success(), "{map:?}");
        let (code, text) = answer(&fx, "refs", "Constants.Codes.Run");
        assert_eq!(code, Some(1), "no owner has a caller: {text}");
        assert!(text.contains("2 candidates"), "{text}");
    })
}

#[test]
fn nested_seed_ac_6_present_answers() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped(
            "nested-present",
            &[
                (
                    "src/Order.cs",
                    "namespace Shop;\npublic class Order { public int Status { get; set; } }\n",
                ),
                (
                    "src/Depot.cs",
                    "namespace Depot;\npublic class Order { public class Status { } }\n",
                ),
                (
                    "src/Outer.cs",
                    "namespace App;\npublic class Outer { public class Codes { public void run() { } } }\n",
                ),
                (
                    "src/codes.ts",
                    "export function Codes() {\n  function run() { return 1; }\n  return run();\n}\n",
                ),
            ],
        );
        for verb in ["refs", "read"] {
            let (_, text) = answer(&fx, verb, "Order.Status");
            assert!(text.starts_with("Shop.Order.Status  (member)"), "{text}");
            let (_, text) = answer(&fx, verb, "Codes.run");
            assert!(text.starts_with("src/codes.ts#Codes.run"), "{text}");
        }
        let (_, text) = answer(&fx, "read", "Depot.Order.Status");
        assert!(text.starts_with("Depot.Order+Status  (class)"), "{text}");
        let (code, text) = answer(&fx, "refs", "Outer.Codes.run");
        assert_eq!(code, Some(3), "{text}");
        assert!(text.starts_with("App.Outer+Codes.run  (member)"), "{text}");
    })
}
