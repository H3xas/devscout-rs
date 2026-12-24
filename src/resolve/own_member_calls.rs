use crate::graph::{Edge, EdgesByKind, FragRef};

use super::argument_compatibility::{canonical_primitives, overload_count_admits};
use super::arity::{call_arity, CallArity};
use super::index::{DefIndex, MethodOverloadParams};
use super::lookup_chain::{enclosing_def, LookupChain, LookupChains};
use super::members::{base_member_for_ref, declares_here_for_ref};
use super::overload_abstention::abstains;
use super::provenance::{self, Step};

// Every method of `System.Object`. The lookup in the innermost type always
// finds these names, so a call of one never reaches an outer type.
const OBJECT_METHODS: [&str; 7] = [
    "Equals",
    "Finalize",
    "GetHashCode",
    "GetType",
    "MemberwiseClone",
    "ReferenceEquals",
    "ToString",
];

/// Whether the reference has one fixed lookup, a `base.` member or a name
/// written without a receiver, so that no other tier may answer it.
///
/// A chain tail behind `base.` is excluded: it carries the bit for the
/// method-return hop, which starts at the bases on its own.
pub(super) fn has_fixed_lookup(r: &FragRef) -> bool {
    is_unqualified(r) || (r.receiver_base && r.receiver_call_owner.is_none())
}

/// Whether the name was written without a receiver, so that its lookup starts
/// from `outerTypes` and never reads what the reference's own name resolves to.
pub(super) fn is_unqualified(r: &FragRef) -> bool {
    r.unqualified_call || r.unqualified_read
}

/// Pushes the one precise edge of a reference `has_fixed_lookup` accepts, or
/// nothing when its target is not proven. `enclosing` is the type a `base.`
/// member starts from.
pub(super) fn emit(
    chains: &mut LookupChains,
    enclosing: Option<usize>,
    r: &FragRef,
    file: &str,
    edges: &mut Vec<Edge>,
    edges_by_kind: &mut EdgesByKind,
) {
    let (index, contexts) = (chains.index, chains.contexts);
    let (target, step) = if is_unqualified(r) {
        let step = if r.unqualified_read {
            Step::OwnMemberRead
        } else {
            Step::OwnMemberCall
        };
        (own_member_target(chains, r, file), step)
    } else if let Some(start) = enclosing {
        let target = base_member_for_ref(index, contexts, start, r, file);
        (target, Step::BaseMember)
    } else {
        (None, Step::BaseMember)
    };
    let Some(target) = target.filter(|&t| !abstains(index, contexts, t, r, file)) else {
        return;
    };
    edges.push(Edge::uses_member(
        file.to_string(),
        r.line,
        index.defs[target].id.clone(),
        index.defs[target].file.clone(),
        r.member.clone(),
        None,
    ));
    provenance::note(edges, step);
    edges_by_kind.uses_member += 1;
}

/// What the lookup in one enclosing type and its bases found.
enum Found {
    Target(usize),
    /// The name is there, but its owner is not proven.
    Unproven,
    Nothing,
}

// C# simple-name lookup: each enclosing type from the inside out, and in each
// the type itself before its bases. The first type whose lookup finds the
// name decides. Every case this index cannot decide answers `None`, because a
// wrong owner is worse than a missing row.
fn own_member_target(chains: &mut LookupChains, r: &FragRef, file: &str) -> Option<usize> {
    let (index, contexts) = (chains.index, chains.contexts);
    let member = r.member.as_deref()?;
    let ns = r.namespace.as_deref().unwrap_or("");
    if r.outer_types.iter().any(|name| chains.respells_type(name)) {
        return None;
    }
    let innermost = r.outer_types.len();
    for depth in (1..=innermost).rev() {
        let arity = (depth == innermost).then(|| r.receiver_args.as_ref().map_or(0, Vec::len));
        let start = enclosing_def(index, ns, &r.outer_types[..depth], arity)?;
        let chain = chains.of(start);
        if !chain.proven || chain.respells(member) {
            return None;
        }
        let found = match call_arity(r) {
            Some(call) => method_in(index, &chain, member, call),
            None if chains.respells_type(member) => Found::Unproven,
            None => value_in(index, &chain, member, r.read_as_qualifier),
        };
        match found {
            Found::Target(target) => {
                return declares_here_for_ref(index, contexts, target, r, true, file)
                    .then_some(target);
            }
            Found::Unproven => return None,
            Found::Nothing => {}
        }
        if OBJECT_METHODS.contains(&member) || chain.may_hold_more() {
            return None;
        }
    }
    None
}

fn method_in(index: &DefIndex, chain: &LookupChain, member: &str, call: CallArity) -> Found {
    let types = &chain.types;
    let holds_other = |idx| {
        holds_value(index, idx, member)
            || contains(&index.member_lists[idx].events, member)
            || contains(&index.member_lists[idx].lookup.parameters, member)
    };
    if types.iter().any(|&idx| holds_other(idx)) {
        return Found::Unproven;
    }
    let named: Vec<usize> = (0..types.len())
        .filter(|&at| declares_method(index, types[at], member))
        .collect();
    if named.is_empty() {
        return Found::Nothing;
    }
    let readable = named.iter().all(|&at| {
        overloads_are_known(index, types[at], member, call)
            && (at == 0 || !contains(&index.member_lists[types[at]].lookup.not_inherited, member))
    });
    let nearest = named
        .iter()
        .position(|&at| !fitting(index, types[at], member, call).is_empty());
    let Some(first) = nearest.filter(|&n| readable && chain.is_first_at(named[n])) else {
        return Found::Unproven;
    };
    let declaring: Vec<usize> = named[first..].iter().map(|&at| types[at]).collect();
    if object_method_contests(index, declaring[0], member, call)
        || is_contested(index, chain, &declaring, member, call)
    {
        Found::Unproven
    } else {
        Found::Target(declaring[0])
    }
}

// A method, an event, a parameter or a nested type of the name anywhere in the
// chain withholds: the name may then be one of those.
fn value_in(index: &DefIndex, chain: &LookupChain, member: &str, qualifier: bool) -> Found {
    let types = &chain.types;
    let holds_other = |idx| {
        declares_method(index, idx, member)
            || contains(&index.member_lists[idx].events, member)
            || contains(&index.member_lists[idx].lookup.parameters, member)
            || declares_nested_type(index, idx, member)
    };
    if types.iter().any(|&idx| holds_other(idx)) {
        return Found::Unproven;
    }
    let mut holders = (0..types.len()).filter(|&at| holds_value(index, types[at], member));
    let Some(at) = holders.next() else {
        return Found::Nothing;
    };
    let target = types[at];
    // An interface can inherit one name from two bases, neither of them nearer.
    let split = index.defs[target].kind == "interface" && at > 0 && holders.next().is_some();
    let inherited = at == 0 || !contains(&index.member_lists[target].lookup.not_inherited, member);
    if split
        || !inherited
        || !chain.is_first_at(at)
        || (qualifier && may_name_its_type(index, target, member))
    {
        return Found::Unproven;
    }
    Found::Target(target)
}

fn contains(names: &[String], name: &str) -> bool {
    names.iter().any(|n| n == name)
}

fn declares_nested_type(index: &DefIndex, idx: usize, name: &str) -> bool {
    let id = format!("{}+{name}", index.defs[idx].id);
    index
        .simple_name_to_defs
        .get(name)
        .is_some_and(|defs| defs.iter().any(|&d| index.defs[d].id == id))
}

// `Status Status { get; }`: in `Status.Active` C# takes the type when only the
// type has the member. Without a fact for the declared type, a type of the
// name in the index is enough to withhold.
fn may_name_its_type(index: &DefIndex, idx: usize, member: &str) -> bool {
    let lists = &index.member_lists[idx];
    match lists
        .property_types
        .get(member)
        .or_else(|| lists.field_types.get(member))
    {
        Some(fact) => fact.type_name == member,
        None => index.simple_name_to_defs.contains_key(member),
    }
}

fn holds_value(index: &DefIndex, idx: usize, member: &str) -> bool {
    let lists = &index.member_lists[idx];
    contains(&lists.properties, member) || contains(&lists.fields, member)
}

// An explicit interface implementation is never found by its simple name.
fn declares_method(index: &DefIndex, idx: usize, member: &str) -> bool {
    let lists = &index.member_lists[idx];
    let named =
        contains(&index.defs[idx].methods, member) || contains(&lists.non_public_methods, member);
    let explicit_only = lists
        .method_params
        .get(member)
        .is_some_and(|overloads| !overloads.is_empty() && overloads.iter().all(|o| o.explicit));
    named && !explicit_only
}

fn overloads<'a>(
    index: &'a DefIndex,
    idx: usize,
    member: &str,
) -> impl Iterator<Item = &'a MethodOverloadParams> {
    let overloads = index.member_lists[idx].method_params.get(member);
    overloads.into_iter().flatten().filter(|o| !o.explicit)
}

fn fitting<'a>(
    index: &'a DefIndex,
    idx: usize,
    member: &str,
    call: CallArity,
) -> Vec<&'a MethodOverloadParams> {
    overloads(index, idx, member)
        .filter(|o| overload_count_admits(o, call.values, call.type_args))
        .collect()
}

// Whether the index knows what each overload of the name accepts. The count
// check admits an overload whose range is missing.
fn overloads_are_known(index: &DefIndex, idx: usize, member: &str, call: CallArity) -> bool {
    let lists = &index.member_lists[idx];
    !contains(&lists.unknown_explicit_names, member)
        && !contains(&lists.unpaired_overload_names, member)
        && overloads(index, idx, member).next().is_some()
        && overloads(index, idx, member)
            .all(|o| o.arity.is_some() && (call.type_args.is_none() || o.type_params.is_some()))
}

// Whether a type farther up the chain has an overload that also takes this
// argument count and is not proven to be a method the nearest type overrides
// or hides. C# then chooses by argument type, which this index often cannot
// see. `declaring` holds the types that declare the name, nearest first.
fn is_contested(
    index: &DefIndex,
    chain: &LookupChain,
    declaring: &[usize],
    member: &str,
    call: CallArity,
) -> bool {
    let near = fitting(index, declaring[0], member, call);
    let far: Vec<&MethodOverloadParams> = declaring[1..]
        .iter()
        .flat_map(|&idx| fitting(index, idx, member, call))
        .collect();
    if chain.may_hold_more() && !certainly_applies(&near, call) {
        return true;
    }
    if far.is_empty() {
        return false;
    }
    let by_ref = |&idx: &usize| contains(&index.member_lists[idx].lookup.by_ref_methods, member);
    let hidden = |f: &&MethodOverloadParams| near.iter().any(|n| is_same_signature(n, f));
    declaring.iter().any(by_ref)
        || !(far.iter().all(hidden) || is_one_slot(index, chain, declaring, member))
}

// Whether one of the overloads has no parameters and the call has no
// arguments, so that no method outside the index is better.
fn certainly_applies(near: &[&MethodOverloadParams], call: CallArity) -> bool {
    let plain = |o: &&MethodOverloadParams| {
        o.params.is_empty() && o.type_params.as_ref().is_some_and(|own| own.count == 0)
    };
    call.values == 0 && call.type_args.is_none() && near.iter().any(plain)
}

// The parameter types whose name says which type it is. Any other name can
// mean two types in two files, and the descriptor leaves out a `?`, which
// makes `int?` another type and `string?` the same one.
const SAME_IN_EVERY_FILE: [&str; 2] = ["object", "string"];

fn is_same_signature(near: &MethodOverloadParams, far: &MethodOverloadParams) -> bool {
    let type_params = |o: &MethodOverloadParams| o.type_params.as_ref().map(|own| own.count);
    near.params == far.params
        && near
            .params
            .iter()
            .all(|p| SAME_IN_EVERY_FILE.contains(&p.as_str()))
        && type_params(near).is_some()
        && type_params(near) == type_params(far)
}

// Whether every type that declares the name has one method of it, each but the
// farthest an override. They are then one virtual method.
fn is_one_slot(index: &DefIndex, chain: &LookupChain, declaring: &[usize], member: &str) -> bool {
    let overrides = |&idx: &usize| contains(&index.member_lists[idx].override_methods, member);
    let (_, nearer) = declaring.split_last().unwrap_or((&0, &[]));
    !chain.may_hold_more()
        && nearer.iter().all(overrides)
        && declaring
            .iter()
            .all(|&idx| overloads(index, idx, member).count() == 1)
}

// `contests` for the two overloaded names of `System.Object`, which no
// fragment declares.
fn object_method_contests(index: &DefIndex, nearest: usize, member: &str, call: CallArity) -> bool {
    let takes_objects = match member {
        "Equals" => matches!(call.values, 1 | 2),
        "ReferenceEquals" => call.values == 2,
        _ => false,
    };
    takes_objects
        && !fitting(index, nearest, member, call).iter().any(|o| {
            o.params.len() == call.values
                && o.params
                    .iter()
                    .all(|p| canonical_primitives(p).trim_end_matches('?') == "object")
        })
}
