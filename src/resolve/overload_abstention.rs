use std::collections::HashMap;

use crate::graph::FragRef;

use super::argument_compatibility::canonical_primitives;
use super::argument_types::materialize;
use super::index::{DefIndex, MethodOverloadParams};
use super::scope::FileContext;

// The argument conversions this classifier can decide on its own. Every other
// descriptor -- a generic shape, a `?` placeholder, `object`, `dynamic`, a
// type the graph does not hold -- leaves the question to the permissive
// admission in `argument_compatibility`, so an incomplete fact can never
// establish the veto.
const DECIDABLE: [&str; 5] = ["bool", "byte[]", "double", "int", "string"];

// How well one parameter fits its argument, best first. Identity beats an
// implicit numeric widening, and only those two ranks exist: a conversion
// outside them is either proven impossible or not decidable here.
const EXACT: u8 = 2;
const WIDENED: u8 = 1;

// Whether a call the compiler would refuse must lose its precise member edge.
//
// The syntax-only graph resolves a call to the type that declares the member
// group, without proving that the group holds one overload the compiler would
// pick. That proof exists for a closed shape: a known in-graph owner declaring
// public, non-generic, fixed-arity, by-value methods whose every parameter and
// argument is one of `DECIDABLE`. Within that shape, C# reports an ambiguous
// call when no single applicable overload is better than every other one, and
// an inapplicable call when none applies at all. Both are answered `true` here;
// a group with one dominating overload keeps its edge. Anything unproven --
// an unknown argument, a wildcard parameter, a range or `params` arity, a
// non-public overload of the same name, two overloads with identical
// descriptors (which is how the facts spell a `ref`/`out`/`in` difference) --
// answers `false`.
pub(super) fn abstains(
    index: &DefIndex,
    contexts: &HashMap<String, FileContext>,
    owner: usize,
    r: &FragRef,
    source_file: &str,
) -> bool {
    let Some(member) = r.member.as_deref() else {
        return false;
    };
    let Some(arg_count) = r.arg_count else {
        return false;
    };
    if r.method_type_arg_count.is_some() {
        return false;
    }
    let Some(args) = r.arg_types.as_deref() else {
        return false;
    };
    if args.len() != arg_count {
        return false;
    }
    // One unreadable argument, including a `ref`/`out`/`in` one, makes the
    // applicable set unknown rather than empty.
    let mut arguments = Vec::with_capacity(arg_count);
    for arg in args {
        let Some(arg) = arg.as_ref() else {
            return false;
        };
        let Some(descriptor) = materialize(arg, source_file, r, index, contexts) else {
            return false;
        };
        arguments.push(descriptor);
    }
    let lists = &index.member_lists[owner];
    if lists
        .unknown_explicit_names
        .iter()
        .any(|name| name == member)
    {
        return false;
    }
    if lists.non_public_methods.iter().any(|name| name == member) {
        return false;
    }
    let Some(overloads) = lists.method_params.get(member) else {
        return false;
    };
    // Member lookup on the receiver's type never finds an explicit interface
    // implementation, so it leaves the set this classifier ranks. A name with
    // no lookup overload left answers `false`: the existing lookup lists keep
    // deciding what a call to it names.
    let ranked: Vec<&MethodOverloadParams> = overloads
        .iter()
        .filter(|overload| !overload.explicit)
        .collect();
    if ranked.is_empty() {
        return false;
    }
    let mut applicable: Vec<Vec<u8>> = Vec::new();
    let mut declared: Vec<&[String]> = Vec::new();
    for overload in ranked {
        if declared.iter().any(|params| *params == overload.params) {
            return false;
        }
        declared.push(&overload.params);
        match fit(overload, &arguments) {
            Fit::Applicable(ranks) => applicable.push(ranks),
            Fit::Declines => {}
            Fit::Unknown => return false,
        }
    }
    if applicable.is_empty() {
        return true;
    }
    let best = applicable
        .iter()
        .enumerate()
        .filter(|(at, candidate)| {
            applicable
                .iter()
                .enumerate()
                .all(|(other, rival)| other == *at || dominates(candidate, rival))
        })
        .count();
    best != 1
}

enum Fit {
    Applicable(Vec<u8>),
    Declines,
    Unknown,
}

// One overload measured against the whole argument list: its rank per position
// when it applies, a refusal when a decided conversion is impossible, and
// `Unknown` whenever the facts cannot speak for the member at all.
fn fit(overload: &MethodOverloadParams, arguments: &[String]) -> Fit {
    if overload
        .type_params
        .as_ref()
        .is_some_and(|own| own.count > 0)
    {
        return Fit::Unknown;
    }
    let Some((min, max)) = overload.arity else {
        return Fit::Unknown;
    };
    // A `params` array and optional parameters make the count a range, where
    // which arguments land in which position is not a fixed fact.
    if max == -1 || min != max as usize {
        return Fit::Unknown;
    }
    if overload.params.len() != min {
        return Fit::Unknown;
    }
    if min != arguments.len() {
        return Fit::Declines;
    }
    let mut ranks = Vec::with_capacity(arguments.len());
    for (argument, parameter) in arguments.iter().zip(&overload.params) {
        match conversion(argument, parameter) {
            Conversion::Exact => ranks.push(EXACT),
            Conversion::Widened => ranks.push(WIDENED),
            Conversion::Declines => return Fit::Declines,
            Conversion::Unknown => return Fit::Unknown,
        }
    }
    Fit::Applicable(ranks)
}

// A member is better than another when it is at least as good at every
// argument and strictly better at one -- the compiler's own better-member
// relation, restricted to the two ranks above. Crossed preferences (identity
// here, widening there) leave neither better, which is the ambiguity this
// classifier exists to detect.
fn dominates(candidate: &[u8], rival: &[u8]) -> bool {
    candidate
        .iter()
        .zip(rival)
        .all(|(mine, theirs)| mine >= theirs)
        && candidate
            .iter()
            .zip(rival)
            .any(|(mine, theirs)| mine > theirs)
}

enum Conversion {
    Exact,
    Widened,
    Declines,
    Unknown,
}

fn conversion(argument: &str, parameter: &str) -> Conversion {
    let argument = canonical_primitives(argument);
    let parameter = canonical_primitives(parameter);
    let argument = argument.trim();
    let parameter = parameter.trim();
    if !DECIDABLE.contains(&argument) || !DECIDABLE.contains(&parameter) {
        return Conversion::Unknown;
    }
    if argument == parameter {
        return Conversion::Exact;
    }
    if argument == "int" && parameter == "double" {
        return Conversion::Widened;
    }
    Conversion::Declines
}
