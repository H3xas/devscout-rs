//! How deep a C# syntax tree may be, and the stack that carries that depth.
//!
//! The C# passes walk the tree by recursion, so the nesting of a file decides
//! how much stack they need, and a stack that runs out ends the process instead
//! of returning an error. The two values here belong together: a tree is
//! measured without recursion before the first pass, and each pass runs on a
//! stack that holds [`LEVEL_LIMIT`] levels with half of it left. The condition
//! of a directive has no tree, so its evaluator counts the same levels itself.

use std::fmt;
use std::io;
use std::panic::resume_unwind;
use std::thread;

use tree_sitter::Node;

/// The deepest C# syntax tree that is read, in levels below the root.
pub(crate) const LEVEL_LIMIT: usize = 4_000;

// An unoptimized build uses several times the stack for one level.
const STACK_BYTES: usize = if cfg!(debug_assertions) {
    256 << 20
} else {
    64 << 20
};

/// A C# file with a syntax tree or an evaluated condition that is deeper than
/// [`LEVEL_LIMIT`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TooDeep;

impl fmt::Display for TooDeep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "nested too deeply (the limit is {LEVEL_LIMIT} levels)")
    }
}

/// Measures a parsed tree, without recursion.
pub(crate) fn check(root: Node) -> Result<(), TooDeep> {
    // A tree cannot be deeper than its number of nodes.
    if root.descendant_count() <= LEVEL_LIMIT {
        return Ok(());
    }
    let mut cursor = root.walk();
    let mut depth = 0usize;
    loop {
        if cursor.goto_first_child() {
            depth += 1;
            if depth > LEVEL_LIMIT {
                return Err(TooDeep);
            }
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return Ok(());
            }
            depth -= 1;
        }
    }
}

/// Measures C# source as it stands, every conditional arm included.
pub(crate) fn check_source(source: &str) -> Result<(), TooDeep> {
    crate::parse::parse_csharp(&crate::parse::utf16_units(source))
        .map_or(Ok(()), |tree| check(tree.root_node()))
}

/// Runs `work` on a thread whose stack holds a tree at the limit.
pub(crate) fn on_large_stack<T: Send>(work: impl FnOnce() -> T + Send) -> io::Result<T> {
    thread::scope(|scope| {
        let worker = thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, work)?;
        Ok(worker.join().unwrap_or_else(|panic| resume_unwind(panic)))
    })
}

/// A worker pool whose threads each hold a tree at the limit.
pub(crate) fn pool() -> io::Result<rayon::ThreadPool> {
    rayon::ThreadPoolBuilder::new()
        .stack_size(STACK_BYTES)
        .build()
        .map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn method(body: &str) -> String {
        format!("class A {{ object M(object x) {{ {body} }} }}\n")
    }

    fn wrapped(open: &str, close: &str, count: usize) -> String {
        method(&format!(
            "return {}x{};",
            open.repeat(count),
            close.repeat(count)
        ))
    }

    type Shape = (&'static str, fn(usize) -> String);

    const SHAPES: &[Shape] = &[
        ("parentheses", |n| wrapped("(", ")", n)),
        ("plus", |n| wrapped("", " + x", n)),
        ("coalesce", |n| wrapped("x ?? ", "", n)),
        ("unary", |n| wrapped("!", "", n)),
        ("casts", |n| wrapped("(object)", "", n)),
        ("conditional", |n| wrapped("x == null ? x : ", "", n)),
        ("calls", |n| wrapped("", ".F()", n)),
        ("arguments", |n| wrapped("F(", ")", n)),
        ("new", |n| wrapped("new B(", ")", n)),
        ("initializers", |n| wrapped("new B { P = ", " }", n)),
        ("index", |n| wrapped("x[", "]", n)),
        ("lambdas", |n| wrapped("F(() => ", ")", n)),
        ("switch", |n| wrapped("x switch { _ => ", " }", n)),
        ("blocks", |n| {
            method(&format!("{}{}", "{".repeat(n), "}".repeat(n)))
        }),
        ("else if", |n| {
            method(&format!(
                "if (x == null) {{ }} {}",
                "else if (x == null) { } ".repeat(n)
            ))
        }),
        ("generics", |n| {
            format!("class A {{ {}int{} f; }}\n", "L<".repeat(n), ">".repeat(n))
        }),
        ("classes", |n| "class A { ".repeat(n) + &"}".repeat(n)),
        ("namespaces", |n| {
            "namespace N { ".repeat(n) + &"}".repeat(n)
        }),
    ];

    // The most repetitions of a shape that the limit accepts.
    fn at_the_limit(shape: fn(usize) -> String) -> usize {
        let (mut accepted, mut refused) = (1, LEVEL_LIMIT + 1);
        assert!(check_source(&shape(refused)).is_err());
        while refused - accepted > 1 {
            let middle = accepted + (refused - accepted) / 2;
            if check_source(&shape(middle)).is_ok() {
                accepted = middle;
            } else {
                refused = middle;
            }
        }
        accepted
    }

    #[test]
    fn deep_csharp_ac_5_half_the_stack_carries_the_limit() {
        thread::scope(|scope| {
            for worker in 0..4 {
                scope.spawn(move || {
                    for (name, shape) in SHAPES.iter().skip(worker).step_by(4) {
                        let source = shape(at_the_limit(*shape));
                        let extracted = thread::Builder::new()
                            .stack_size(STACK_BYTES / 2)
                            .spawn(move || crate::extract::try_extract(&source).is_ok())
                            .unwrap()
                            .join();
                        assert!(matches!(extracted, Ok(true)), "{name}");
                    }
                });
            }
        });
    }

    #[test]
    fn deep_csharp_ac_5_a_wide_tree_is_not_deep() {
        let wide = "class A { void M() { } }\n".repeat(LEVEL_LIMIT * 2);
        assert_eq!(check_source(&wide), Ok(()));
        assert_eq!(check_source(""), Ok(()));
    }

    fn evaluated(source: String, stack: usize) -> Result<bool, TooDeep> {
        thread::Builder::new()
            .stack_size(stack)
            .spawn(move || {
                let kept = crate::preproc::try_strip(&source, &["A"])?;
                Ok(kept.contains("class Kept"))
            })
            .unwrap()
            .join()
            .unwrap()
    }

    #[test]
    fn deep_csharp_ac_5_a_condition_is_measured_by_its_nesting() {
        let run = |open: &str, count: usize, rest: &str| {
            let condition = open.repeat(count) + rest;
            let source = format!("#if {condition}\nclass Kept {{ }}\n#endif\n");
            evaluated(source, STACK_BYTES / 2)
        };
        for (open, close) in [("(", ")"), ("!", ""), ("! (", " )"), ("(A && !", ")")] {
            let levels = open.bytes().filter(|b| b"(!".contains(b)).count();
            let count = LEVEL_LIMIT / levels;
            let rest = |count: usize| "A".to_string() + &close.repeat(count);
            assert_eq!(run(open, count, &rest(count)), Ok(true), "{open}");
            let over = run(open, count + 1, &rest(count + 1));
            assert_eq!(over, Err(TooDeep), "{open}");
        }
        for flat in ["(A) && ", "!(!A) && ", "!A || ", "A == "] {
            assert_eq!(run(flat, LEVEL_LIMIT * 2, "A"), Ok(true), "{flat}");
        }
        // The evaluator stops before the nesting, or does not start.
        for (condition, rest) in [("A ", "("), ("", "$")] {
            let deep = condition.to_string() + &"(".repeat(LEVEL_LIMIT + 1) + rest;
            assert_eq!(run("", 0, &deep), Ok(false), "{condition}{rest}");
        }
    }

    #[test]
    fn deep_csharp_ac_5_only_an_evaluated_condition_is_measured() {
        let deep = "(".repeat(LEVEL_LIMIT + 1);
        for (text, refused) in [
            (format!("\u{feff}#if {deep}"), true),
            (format!("class A {{ }}\r \t# elif {deep}\r"), false),
            (format!("#if B\r \t# elif {deep}\r#endif\r"), true),
            (format!("#if A\n#elif {deep}\n#endif\n"), false),
            (format!("#if B\n#if {deep}\n#endif\n#endif\n"), false),
            (format!("#if A // {deep}\n#endif\n"), false),
            (format!("#region {deep}\n#endregion\n"), false),
            (format!("// #if {deep}\n"), false),
            (format!("/*\n#if {deep}\n*/\n"), false),
            (format!("var a = @\"\n#if {deep}\n\";\n"), false),
            (format!("var a = \"\"\"\n#if {deep}\n\"\"\";\n"), false),
        ] {
            let found = evaluated(text.clone(), STACK_BYTES / 2);
            assert_eq!(found.is_err(), refused, "{:?}", &text[..20]);
        }
    }

    #[test]
    fn deep_csharp_ac_5_work_returns_from_the_large_stack() {
        let text = String::from("answer");
        assert_eq!(on_large_stack(|| text.len()).unwrap(), 6);
    }
}
