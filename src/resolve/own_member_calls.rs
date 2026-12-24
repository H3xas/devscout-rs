use std::cell::OnceCell;
use std::collections::HashMap;

use crate::graph::{Edge, EdgesByKind, FragRef};

use super::argument_compatibility::{canonical_primitives, overload_count_admits};
use super::arity::{base_arity, call_arity, resolve_ref_by_arity, CallArity};
use super::index::{name_probe, DefIndex, MethodOverloadParams};
use super::ladder::Resolution;
use super::members::{
    base_member_for_ref, declares_here_for_ref, declares_member_any_visibility,
    first_base_declaring,
};
use super::overload_abstention::abstains;
use super::provenance::{self, Step};
use super::scope::FileContext;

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

/// The lookup chains of the types that names without a receiver start from,
/// each built once for the graph.
pub(super) struct LookupChains<'g> {
    index: &'g DefIndex,
    contexts: &'g HashMap<String, FileContext>,
    chains: HashMap<usize, LookupChain>,
}

struct LookupChain {
    /// The type, then every base its member lookup reads, nearest first.
    types: Vec<usize>,
    has_unread_base: OnceCell<bool>,
}

impl<'g> LookupChains<'g> {
    pub(super) fn new(index: &'g DefIndex, contexts: &'g HashMap<String, FileContext>) -> Self {
        LookupChains {
            index,
            contexts,
            chains: HashMap::new(),
        }
    }

    fn of(&mut self, start: usize) -> &LookupChain {
        self.chains.entry(start).or_insert_with(|| LookupChain {
            types: lookup_chain(self.index, self.contexts, start),
            has_unread_base: OnceCell::new(),
        })
    }
}

impl LookupChain {
    fn has_unread_base(&self, index: &DefIndex, contexts: &HashMap<String, FileContext>) -> bool {
        *self.has_unread_base.get_or_init(|| {
            self.types
                .iter()
                .any(|&idx| has_unread_base(index, contexts, idx))
        })
    }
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
    let innermost = r.outer_types.len();
    for depth in (1..=innermost).rev() {
        let arity = (depth == innermost).then(|| r.receiver_args.as_ref().map_or(0, Vec::len));
        let start = enclosing_def(index, ns, &r.outer_types[..depth], arity)?;
        let chain = chains.of(start);
        let found = match call_arity(r) {
            Some(call) => method_in(index, &chain.types, member, call),
            None => value_in(index, &chain.types, member, r.read_as_qualifier),
        };
        match found {
            Found::Target(target) => {
                return declares_here_for_ref(index, contexts, target, r, true, file)
                    .then_some(target);
            }
            Found::Unproven => return None,
            Found::Nothing => {}
        }
        if OBJECT_METHODS.contains(&member) || chain.has_unread_base(index, contexts) {
            return None;
        }
    }
    None
}

fn method_in(index: &DefIndex, chain: &[usize], member: &str, call: CallArity) -> Found {
    if chain.iter().any(|&idx| holds_value(index, idx, member)) {
        return Found::Unproven;
    }
    let nearest = chain.iter().position(|&idx| {
        declares_method(index, idx, member)
            && declares_member_any_visibility(index, idx, Some(member), Some(call))
    });
    let Some(at) = nearest else {
        let named = chain.iter().any(|&idx| declares_method(index, idx, member));
        return if named {
            Found::Unproven
        } else {
            Found::Nothing
        };
    };
    let target = chain[at];
    let contested = object_method_contests(index, target, member, call)
        || chain[at + 1..]
            .iter()
            .any(|&farther| contests(index, target, farther, member, call));
    if contested {
        Found::Unproven
    } else {
        Found::Target(target)
    }
}

// A method or a nested type of the name anywhere in the chain withholds: the
// name may then be a method group or a type.
fn value_in(index: &DefIndex, chain: &[usize], member: &str, qualifier: bool) -> Found {
    if chain
        .iter()
        .any(|&idx| declares_method(index, idx, member) || declares_nested_type(index, idx, member))
    {
        return Found::Unproven;
    }
    let mut holders = chain
        .iter()
        .copied()
        .filter(|&idx| holds_value(index, idx, member));
    let Some(target) = holders.next() else {
        return Found::Nothing;
    };
    // An interface can inherit one name from two bases, neither of them nearer.
    let split =
        index.defs[target].kind == "interface" && target != chain[0] && holders.next().is_some();
    if split || (qualifier && may_name_its_type(index, target, member)) {
        return Found::Unproven;
    }
    Found::Target(target)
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

// The one def of an enclosing type. The reference records the innermost
// type's own arity only, so an outer type whose id two arities share has no
// provable def.
fn enclosing_def(
    index: &DefIndex,
    ns: &str,
    chain: &[String],
    arity: Option<usize>,
) -> Option<usize> {
    let nested = chain.join("+");
    let id = if ns.is_empty() {
        nested
    } else {
        format!("{ns}.{nested}")
    };
    if let Some(arity) = arity {
        return index
            .qualified_name_and_arity_to_def
            .get(&(id, arity))
            .copied();
    }
    let mut same_id = index
        .simple_name_to_defs
        .get(chain.last()?)?
        .iter()
        .copied()
        .filter(|&idx| index.defs[idx].id == id);
    let only = same_id.next()?;
    same_id.next().is_none().then_some(only)
}

// `start`, then every base its member lookup reads, nearest first. A class
// does not take the members of its interfaces; an interface does.
fn lookup_chain(
    index: &DefIndex,
    contexts: &HashMap<String, FileContext>,
    start: usize,
) -> Vec<usize> {
    let mut chain = vec![start];
    let skip_interfaces = index.defs[start].kind != "interface";
    first_base_declaring(index, contexts, start, skip_interfaces, |_, idx| {
        if !chain.contains(&idx) {
            chain.push(idx);
        }
        false
    });
    chain
}

// Whether `idx` can have a base this index does not hold and whose members a
// lookup would read. A struct's bases are interfaces, and a class has one
// base class at most, so beside a base class in the graph every other name is
// an interface.
fn has_unread_base(index: &DefIndex, contexts: &HashMap<String, FileContext>, idx: usize) -> bool {
    let def = &index.defs[idx];
    if def.kind == "struct" {
        return false;
    }
    let Some(ctx) = contexts.get(&def.file) else {
        return true;
    };
    let mut unread = false;
    for base in &index.member_lists[idx].bases {
        match resolve_ref_by_arity(
            name_probe(base.clone(), &def.namespace, Vec::new()),
            Some(base_arity(index, idx, base)),
            &ctx.usings,
            &def.namespace,
            index,
            &ctx.aliases,
            contexts,
        ) {
            Resolution::Resolved(found, _) => {
                if def.kind != "interface" && index.defs[found].kind != "interface" {
                    return false;
                }
            }
            _ => unread = true,
        }
    }
    unread
}

fn holds_value(index: &DefIndex, idx: usize, member: &str) -> bool {
    let lists = &index.member_lists[idx];
    lists.properties.iter().any(|p| p == member) || lists.fields.iter().any(|f| f == member)
}

// An explicit interface implementation is never found by its simple name.
fn declares_method(index: &DefIndex, idx: usize, member: &str) -> bool {
    let lists = &index.member_lists[idx];
    let named = index.defs[idx].methods.iter().any(|m| m == member)
        || lists.non_public_methods.iter().any(|m| m == member);
    let explicit_only = lists
        .method_params
        .get(member)
        .is_some_and(|overloads| !overloads.is_empty() && overloads.iter().all(|o| o.explicit));
    named && !explicit_only
}

fn fitting<'a>(
    index: &'a DefIndex,
    idx: usize,
    member: &str,
    call: CallArity,
) -> Vec<&'a MethodOverloadParams> {
    index.member_lists[idx]
        .method_params
        .get(member)
        .into_iter()
        .flatten()
        .filter(|o| !o.explicit && overload_count_admits(o, call.values, call.type_args))
        .collect()
}

// Whether a type farther up the chain has an overload that also takes this
// argument count and is not a method the nearer type overrides or hides. C#
// then chooses by argument type, which this index often cannot see.
fn contests(
    index: &DefIndex,
    nearest: usize,
    farther: usize,
    member: &str,
    call: CallArity,
) -> bool {
    if !declares_method(index, farther, member)
        || !declares_member_any_visibility(index, farther, Some(member), Some(call))
    {
        return false;
    }
    let near = fitting(index, nearest, member, call);
    let far = fitting(index, farther, member, call);
    let overrides = index.member_lists[nearest]
        .override_methods
        .iter()
        .any(|m| m == member);
    far.is_empty()
        || far.iter().any(|f| {
            !near
                .iter()
                .any(|n| same_parameters(&n.params, &f.params, overrides))
        })
}

// A wildcard stands for a type parameter of its own declaration, so two equal
// descriptors that hold one need not be the same type: a derived
// `Filter<T>` differs from the `Filter<TItem>` of its base `Items<Row<T>>`.
// Only an override proves that the base method is the same method.
fn same_parameters(near: &[String], far: &[String], overrides: bool) -> bool {
    near.len() == far.len()
        && near.iter().zip(far).all(|(n, f)| {
            if f.contains('*') {
                overrides
            } else {
                canonical_primitives(n) == canonical_primitives(f)
            }
        })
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
