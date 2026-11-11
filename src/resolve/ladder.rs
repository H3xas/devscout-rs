use super::index::{name_probe, DefIndex};
use super::levels::{
    alias_for_head, enclosing_type, namespace_prefixes, walk_levels, AliasEligibility, LevelAnswer,
};
use super::members::inheritance_walk_matches;
use super::receiver::{
    extractor_vouches_instance, is_this_shaped_receiver, nested_candidate_visible_from_site,
};
use super::scope::{FileContext, FileUsings};
use crate::graph::{Candidate, FragRef};
use std::collections::HashMap;

pub(crate) const AMBIGUOUS_CAP: usize = 5;

// ---------------------------------------------------------------------------
// Admission: the project model's veto over the two HEURISTIC tiers.
// ---------------------------------------------------------------------------

/// The structural gate the two heuristic tiers consult before naming a def.
///
/// A heuristic tier guesses from a member NAME; the project model is the one
/// fact available here that can disprove such a guess without reading a single
/// line of the candidate's body -- the site's assembly could not reference the
/// candidate's assembly, so the call the guess describes could not compile,
/// whatever the name says.
///
/// Two refusals, both structural:
///   - REACHABILITY: the candidate's project is not on the transitive
///     `ProjectReference` closure of the site's project.
///   - TEST DIRECTION: the candidate's project is a test project and the
///     site's is not. Production code never calls into a test assembly, and
///     this half catches the fixture/helper classes that carry no test
///     attribute of their own and so are invisible to def-level test
///     detection.
///
/// Everything else FAILS OPEN, deliberately and in three places: no model at
/// all (a repo with no `.csproj`), a site file no project owns, and a
/// candidate file no project owns. Ownership here is path-based and knows
/// nothing about linked or globbed `Compile Include` items, so an ownership
/// answer this resolver could not compute must never delete an edge it would
/// otherwise have emitted.
///
/// Only the heuristic tiers consult it. The precise tiers resolve a type
/// first and emit on a FACT, and the ctor-DI resolver picks an implementor
/// from an interface the site demonstrably names -- neither is a guess the
/// model is entitled to overrule. The ladder's namespace-level walk asks a
/// narrower question of the model, reachability alone, through the site
/// file's `FileUsings::reaches`, because the language itself never finds a
/// namespace member in an assembly the site does not reference.
pub(super) struct Admission<'m> {
    pub(super) model: Option<&'m crate::project::ProjectModel>,
    /// `unit_of_def[i]` is the unit owning `index.defs[i]`'s declaring file,
    /// computed once per resolve rather than per candidate. Always `None`
    /// when there is no model.
    pub(super) unit_of_def: Vec<Option<usize>>,
}

impl Admission<'_> {
    pub(super) fn admits(&self, site_unit: Option<usize>, cand: usize) -> bool {
        let Some(model) = self.model else {
            return true;
        };
        let (Some(site), Some(cand)) = (site_unit, self.unit_of_def.get(cand).copied().flatten())
        else {
            return true;
        };
        model.reachable(site, cand) && !(model.units[cand].test && !model.units[site].test)
    }
}

// ---------------------------------------------------------------------------
// The ladder itself.
// ---------------------------------------------------------------------------

/// The `via` field on a resolved return -- names the ladder step that answered.
/// Only the uses-member emission tiers consume it (an exact-qualified
/// resolution is type-certain in a way a bare-name fallthrough is not); nothing
/// in graph.json carries it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Via {
    Alias,
    Nested,
    Qualified,
    Usings,
    Namespace,
    /// Step 1b's dotted-suffix match -- a qualified name whose text is a
    /// dot-joined suffix of an in-graph def's own path. Kept apart from
    /// `Global` (step 4) because the two steps carry different certainty:
    /// a dotted suffix match is anchored to written text a compiler would
    /// also have to honor, while step 4 answers a BARE name from nothing
    /// but graph-wide uniqueness, a rule C# itself does not have.
    Suffix,
    Global,
}

pub(super) enum Resolution {
    Resolved(usize, Via),
    /// Several same-named defs the ladder refused to choose between, plus the
    /// step that pooled them -- only steps 1b, 2 and 4 can produce this, so
    /// the `Via` is always `Suffix`, `Usings` or `Global`. It rides along so
    /// `narrow_by_reachability` can hand back a `Resolved` carrying the step
    /// that actually answered instead of inventing one: the uses-member
    /// emission tier reads that step (`via == Via::Qualified`) as one of its
    /// type-certainty signals, and a narrowed resolution must be judged by the
    /// same rule as any other.
    Ambiguous(Vec<usize>, Via),
    External,
    /// An alias answered the name, and its target names nothing the graph
    /// holds. The name is SETTLED: a `using` alias names a namespace or a
    /// type, so a target the graph cannot place is something outside it, not
    /// a name the ladder never found. The two are the same answer for every
    /// precise tier and opposite answers for the scored tier, which must not
    /// guess a same-named member at an alias-settled name (an empty pool, as
    /// a narrowed-away qualifier gets).
    SettledExternal,
}

/// The project model's answer to an ambiguity the ladder could not settle:
/// C# cannot name a type in an assembly this one does not reference, so such
/// a candidate was never really a candidate. Applied at the ladder's THREE
/// `Ambiguous` consumers rather than inside `resolve_ref`, because two of its
/// callers -- the base-closure probes and the ctor-DI resolver -- must keep
/// seeing the unnarrowed answer. The ladder's own namespace-level walk
/// already passes over a candidate outside the site's reference closure
/// (`FileUsings::reaches`) before it judges one-vs-many, but an ambiguity
/// from the dotted-suffix or unique-name steps still reaches this narrowing.
///
/// Every other resolution passes through untouched, and so does every
/// candidate when there is no model (`Admission::admits` then says yes to
/// everything), which is what keeps a csproj-less repo's graph byte-identical.
///
/// One survivor is a FACT, not a guess: the ambiguity was only ever the
/// ladder's refusal to choose, and the reference rule chose for it. Zero
/// survivors is an ordinary `External` -- the same answer the ladder gives for
/// a name it never found, which is exactly what a name whose every candidate
/// is out of reach IS. Two or more stay ambiguous on the FILTERED list, so the
/// reported candidates and `candidate_count` shrink together.
pub(super) fn narrow_by_reachability(
    res: Resolution,
    site_unit: Option<usize>,
    admission: &Admission,
) -> Resolution {
    let Resolution::Ambiguous(candidates, via) = res else {
        return res;
    };
    let reachable: Vec<usize> = candidates
        .into_iter()
        .filter(|&c| admission.admits(site_unit, c))
        .collect();
    match reachable.as_slice() {
        [] => Resolution::External,
        [idx] => Resolution::Resolved(*idx, via),
        _ => Resolution::Ambiguous(reachable, via),
    }
}

/// A narrowed resolution plus the one bit narrowing would otherwise destroy:
/// whether an `External` means "the ladder never found this name" or "the
/// ladder found candidates and the project model put every one of them out of
/// reach".
///
/// The two are the same answer for a precise tier -- neither can produce an
/// edge -- but they are opposite answers for the scored tier. A name the
/// ladder never found may still be a member-name-uniqueness guess. A name
/// whose every candidate was narrowed away has already been ANSWERED: the
/// candidates were real, and the language rule says none of them is nameable
/// here. Falling through to the graph-wide uniqueness pool there would answer
/// a settled question with a stranger, so `narrowed_away` gets an empty pool
/// and emits nothing.
pub(super) struct Narrowed {
    pub(super) res: Resolution,
    pub(super) narrowed_away: bool,
}

/// `narrow_by_reachability`, keeping the pre-narrowing shape as the flag
/// `Narrowed` documents. Used at the two `uses-member` consumers, whose
/// resolutions reach the scored tier; the plain type-reference consumer has no
/// heuristic tier behind it and calls `narrow_by_reachability` directly.
pub(super) fn narrow_tracked(
    res: Resolution,
    site_unit: Option<usize>,
    admission: &Admission,
) -> Narrowed {
    let was_ambiguous = matches!(res, Resolution::Ambiguous(..));
    let res = narrow_by_reachability(res, site_unit, admission);
    Narrowed {
        narrowed_away: was_ambiguous && matches!(res, Resolution::External),
        res,
    }
}

// Whether the `uses-member` type-qualifier arm may bind `id` at all, for a
// resolution that answered via `via`. Two independent refusals, both C#
// rules the arm otherwise ignores:
//
//   - `Via::Global` is step 4's bare-name, graph-wide-uniqueness answer, and
//     C# has no such rule: a bare name is found through enclosing types,
//     namespaces, then `using`s, and nothing else. The one shape step 4's own
//     filter already vouches for is an inherited NESTED type reached bare
//     through a derived type, which a nested def id (`Outer+Inner`) always
//     carries a `+` for -- every other step-4 answer is a name the site could
//     not legally see and must fall through untaken, exactly as a name the
//     ladder never found does.
//   - a ref the extractor already recorded a receiver TYPE for
//     (`r.receiver_type`) is never a type path, however much its bare name
//     looks like one: C#'s "Color color" rule finds the enclosing member's
//     own declared type first and shadows the same-named type entirely.
//     `this.M` is the one exception this arm must keep taking
//     (`is_this_shaped_receiver`), because a `this`-shaped receiver resolves
//     to the same def either way.
pub(super) fn type_qualifier_arm_admits(via: Via, id: &str, r: &FragRef) -> bool {
    (via != Via::Global || id.contains('+'))
        && (r.receiver_type.is_none() || is_this_shaped_receiver(r))
}

// The dotted text of a qualified reference as a def path would spell it: an
// alias qualifier (`global::`, an extern alias) dropped, and every type
// argument list removed from every segment -- the extractor strips them off
// the tail only, so `Box<string>.Slot` arrives as written. Borrowed when
// there is nothing to strip, which is the common case.
fn written_type_path(qualified: &str) -> std::borrow::Cow<'_, str> {
    let body = match qualified.find("::") {
        Some(at) => &qualified[at + 2..],
        None => qualified,
    };
    if !body.contains('<') {
        return std::borrow::Cow::Borrowed(body);
    }
    let mut out = String::with_capacity(body.len());
    let mut depth = 0usize;
    for c in body.chars() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    std::borrow::Cow::Owned(out)
}

// `written_type_path` for ONE segment: the path up to its final `.` with the
// final segment's own type-argument list removed, plus that list's top-level
// argument count (its own commas, read outside parentheses and square
// brackets). `None` for every other shape -- no list at all, a list on an
// earlier segment, an alias qualifier, an unbalanced bracket of any of the
// three kinds, an empty argument -- which is what keeps a written path this
// rule cannot read on the caller's verbatim lookup.
//
// Only the FINAL segment's list may come off, unlike `written_type_path`'s
// every-segment strip. Def ids join nesting with `+`, so a `.`-joined candidate
// can never name a nested type and a list on an earlier segment always belongs
// to one; stripping it there would let a namespace-level `App.Outer.Inner`
// answer for `Outer<int>.Inner`.
fn final_type_argument_list(qualified: &str) -> Option<(&str, usize)> {
    let bytes = qualified.as_bytes();
    if bytes.last() != Some(&b'>') {
        return None;
    }
    // The `<` opening the group the final `>` closes: recording only the
    // 0-to-1 transitions leaves the LAST such opening, and a depth that ever
    // goes negative or ends away from zero is unbalanced.
    let mut depth = 0usize;
    let mut open = None;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'<' => {
                if depth == 0 {
                    open = Some(i);
                }
                depth += 1;
            }
            b'>' => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    let open = open?;
    // A path segment holds no bracket, no comma and no alias qualifier, so any
    // of them before the opening `<` means the list belongs to an earlier
    // segment or to an alias-qualified path.
    let path = &qualified[..open];
    if path.is_empty()
        || path.ends_with('.')
        || path.bytes().any(|b| {
            matches!(
                b,
                b'<' | b'>' | b'(' | b')' | b'[' | b']' | b':' | b',' | b' '
            )
        })
    {
        return None;
    }
    let arguments = &qualified[open + 1..qualified.len() - 1];
    let mut angles = 0usize;
    let mut parens = 0usize;
    let mut squares = 0usize;
    let mut count = 1usize;
    let mut argument_written = false;
    for &b in arguments.as_bytes() {
        match b {
            b'<' => angles += 1,
            b'>' => angles = angles.checked_sub(1)?,
            b'(' => parens += 1,
            b')' => parens = parens.checked_sub(1)?,
            b'[' => squares += 1,
            b']' => squares = squares.checked_sub(1)?,
            b',' if angles == 0 && parens == 0 && squares == 0 => {
                if !argument_written {
                    return None;
                }
                count += 1;
                argument_written = false;
            }
            b' ' | b'\t' | b'\r' | b'\n' => {}
            _ => argument_written = true,
        }
    }
    if angles != 0 || parens != 0 || squares != 0 || !argument_written {
        return None;
    }
    Some((path, count))
}

// Whether a def id, read with `+` as `.`, ends with `written` at a segment
// boundary -- `App.Widgets.Outer+Inner` ends with `Outer.Inner` and with
// `App.Widgets.Outer.Inner`, never with `Widgets.Outer` or `ter.Inner`.
// Byte-wise so no candidate costs an allocation: a `+`/`.` separator is
// ASCII, and no continuation byte of a multi-byte character can equal one.
fn def_path_ends_with(id: &str, written: &str) -> bool {
    let (id, written) = (id.as_bytes(), written.as_bytes());
    if id.len() < written.len() {
        return false;
    }
    let (head, tail) = id.split_at(id.len() - written.len());
    let boundary = head.last().is_none_or(|&b| b == b'.' || b == b'+');
    boundary
        && tail
            .iter()
            .zip(written)
            .all(|(&a, &b)| a == b || (a == b'+' && b == b'.'))
}

pub(super) fn type_candidate(index: &DefIndex, name: &str, arity: Option<usize>) -> Option<usize> {
    match arity {
        Some(n) => index
            .qualified_name_and_arity_to_def
            .get(&(name.to_string(), n))
            .copied(),
        None => index.qualified_name_to_def.get(name).copied(),
    }
}

// Read a dot-joined type path the way step 1.5 and the compiler-facts layer's
// `translate_type_id` read one: nested def ids join with '+', so a path that
// misses by exact id may still name a nested type. The shortest dot-joined
// head that is a def id starts the walk, and each remaining segment is one
// exact `{id}+{segment}` lookup; a walk that does not consume every remaining
// segment drops in favour of the next, longer head. Only the final segment
// carries the arity the caller's exact lookup used -- a def id joins nesting
// with '+', so a list on an earlier segment can only belong to an outer type.
//
// This is the reading an alias target gets after its exact lookup misses: an
// alias may spell an in-graph nested type with dots (`Lib.Outer.Seal` for
// `Lib.Outer+Seal`), and that alias binds the nested def exactly.
fn nested_type_reading(index: &DefIndex, path: &str, arity: Option<usize>) -> Option<usize> {
    let segments: Vec<&str> = path.split('.').collect();
    for k in 1..segments.len() {
        let head = segments[..k].join(".");
        let Some(&start) = index.qualified_name_to_def.get(&head) else {
            continue;
        };
        let mut cur = start;
        let mut complete = true;
        for (i, segment) in segments.iter().enumerate().skip(k) {
            let segment_arity = if i + 1 == segments.len() { arity } else { None };
            match type_candidate(
                index,
                &format!("{}+{}", index.defs[cur].id, segment),
                segment_arity,
            ) {
                Some(next) => cur = next,
                None => {
                    complete = false;
                    break;
                }
            }
        }
        if complete {
            return Some(cur);
        }
    }
    None
}

// Resolve one ref (a type reference OR a uses-member qualifier -- same shape,
// same ladder) against the current file's using/alias context. `ns` is
// `ref.namespace` with `None` folded to `""`: an EMPTY namespace is treated the
// same as absent for both the step-1 prefix walk and the step-3 same-namespace
// check, so folding `None` to `""` up front avoids re-deriving that check at
// every call site.
pub(super) fn resolve_ref(
    ref_: &FragRef,
    usings: &FileUsings,
    ns: &str,
    index: &DefIndex,
    file_contexts: &HashMap<String, FileContext>,
) -> Resolution {
    resolve_ref_with_alias_eligibility(
        ref_,
        usings,
        ns,
        index,
        file_contexts,
        AliasEligibility::from_written_arity(ref_.type_arg_count),
    )
}

// Relaxing candidate arity must not make an alias eligible for a name that
// the source wrote with type arguments.
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    reason = "one ordered ladder of resolution steps tried in a fixed order; splitting it would separate steps whose fallthrough order is the whole point"
)]
pub(super) fn resolve_ref_with_alias_eligibility(
    ref_: &FragRef,
    usings: &FileUsings,
    ns: &str,
    index: &DefIndex,
    file_contexts: &HashMap<String, FileContext>,
    aliases: AliasEligibility,
) -> Resolution {
    // Every enclosing-namespace prefix of the reference site, innermost first
    // and ending with the empty prefix (the name as literally written).
    // Shared by steps 1, 2 and 3, all three of which walk it.
    let prefixes = namespace_prefixes(ns);
    // Whether step 1a rewrote the head of this dotted name through an alias.
    let mut alias_settled = false;

    // Step 0b: the enclosing TYPE chain, bare names only. It comes before
    // every alias, because C# searches the enclosing types before any
    // namespace level.
    if ref_.qualified.is_none() {
        if let Some(idx) = enclosing_type(&ref_.name, ref_.type_arg_count, ref_, ns, index) {
            return Resolution::Resolved(idx, Via::Nested);
        }
    }

    // Step 1: exact qualified name, walking enclosing namespaces innermost
    // first, only for dotted references.
    //
    // A written final-segment type-argument list comes off before the walk.
    // A receiver DECLARED with one (`Widgets.Box<int> b`) reaches this step
    // with the list still attached -- the extractor keeps it, because
    // normalizing a written path is this ladder's job -- and no def id
    // carries a list, so the walk can only miss and the enclosing-namespace
    // decision is lost to the dotted-suffix step below. The stripped lookup is
    // keyed by the probe's own recorded arity when that is one or more, and by
    // the written list's top-level count otherwise: an arity-less probe (the
    // field and property fallbacks) would reach `qualified_name_to_def`, where
    // `Box` and `Box<T>` share one slot and the first-indexed def wins.
    if let Some(qualified) = &ref_.qualified {
        let arguments = final_type_argument_list(qualified);
        let stripped = arguments.map_or(qualified.as_str(), |(path, _)| path);
        let arity = match arguments {
            Some((_, count)) => Some(ref_.type_arg_count.filter(|&n| n >= 1).unwrap_or(count)),
            None => ref_.type_arg_count,
        };
        for prefix in &prefixes {
            let candidate = if prefix.is_empty() {
                stripped.to_string()
            } else {
                format!("{prefix}.{stripped}")
            };
            if let Some(idx) = type_candidate(index, &candidate, arity) {
                return Resolution::Resolved(idx, Via::Qualified);
            }
        }
        // Step 1a: the qualifier's head segment is a using alias. The alias
        // target is already fully qualified, so the rewritten name gets one
        // exact lookup and no prefix walk -- `using Ns = Some.Namespace;` makes
        // `Ns.MyEnum` read as `Some.Namespace.MyEnum`. A rewritten name that
        // finds nothing continues into step 1b under its expanded text. The
        // head is an alias only where the bare-name walk for it meets the
        // alias before a type of the same name.
        let written = written_type_path(qualified);
        let expanded: Option<String> = written.split_once('.').and_then(|(head, rest)| {
            alias_for_head(head, ref_, ns, &prefixes, usings, index)
                .map(|target| format!("{target}.{rest}"))
        });
        alias_settled = expanded.is_some();
        if let Some(expanded) = &expanded {
            if let Some(idx) = type_candidate(index, expanded, ref_.type_arg_count) {
                return Resolution::Resolved(idx, Via::Qualified);
            }
            // The alias target may spell an in-graph nested type with dots,
            // so the expanded text gets the nested reading before step 1b can
            // answer it with a same-suffixed stranger.
            if let Some(idx) = nested_type_reading(index, expanded, ref_.type_arg_count) {
                return Resolution::Resolved(idx, Via::Qualified);
            }
        }
        // Step 1b: dotted suffix match, the ONLY fallback a dotted reference
        // gets. A qualified name is always written relative to some enclosing
        // scope, so its text is a dot-joined suffix of the full path of
        // whatever it names -- `Outer.Inner` is `App.Widgets.Outer+Inner`
        // read with `+` as `.`. A def whose path does not end that way cannot
        // be what the reference means, however unique its bare last segment
        // is in the graph: `RabbitMQ.Client.ExchangeType`, `System.Text.Json.
        // JsonSerializer` and `expr.Member` name something outside the graph,
        // and finishing them External here is what keeps steps 2-4 -- all
        // three keyed on the bare `ref_.name` -- from binding them to an
        // unrelated same-named def. Arity is filtered exactly as step 4 does.
        //
        // The one path that legitimately does NOT end with the written text
        // is a nested type named through a DERIVED type: `Derived.Item` for
        // an `Item` declared inside `Base`. That is the dotted twin of the
        // bare rule step 4 applies (`nested_candidate_visible_from_site`),
        // with the qualifier standing in for the site's enclosing type: the
        // qualifier is resolved as a type of its own, and a nested candidate
        // is admitted when its enclosing def lies in that type's inheritance
        // closure. The extra walk runs only when the suffix found nothing and
        // a nested candidate exists at all, so an external name whose bare
        // tail is not a nested def in the graph pays one hash lookup.
        let written = expanded.as_deref().unwrap_or(&written);
        let pool: Vec<usize> = index
            .simple_name_to_defs
            .get(&ref_.name)
            .into_iter()
            .flatten()
            .copied()
            .filter(|idx| {
                ref_.type_arg_count
                    .is_none_or(|n| index.member_lists[*idx].type_params.len() == n)
            })
            .collect();
        let mut matches: Vec<usize> = pool
            .iter()
            .copied()
            .filter(|idx| def_path_ends_with(&index.defs[*idx].id, written))
            .collect();
        if matches.is_empty() && pool.iter().any(|idx| index.defs[*idx].id.contains('+')) {
            if let Some((qualifier, _)) = written.rsplit_once('.') {
                let (head, tail) = match qualifier.rsplit_once('.') {
                    Some((_, tail)) => (Some(qualifier.to_string()), tail),
                    None => (None, qualifier),
                };
                let probe = FragRef {
                    name: tail.to_string(),
                    qualified: head,
                    ..name_probe(String::new(), ns, ref_.outer_types.clone())
                };
                if let Resolution::Resolved(qidx, _) =
                    resolve_ref(&probe, usings, ns, index, file_contexts)
                {
                    matches = pool
                        .iter()
                        .copied()
                        .filter(|idx| {
                            index.defs[*idx]
                                .id
                                .rsplit_once('+')
                                .and_then(|(enclosing, _)| {
                                    index.qualified_name_to_def.get(enclosing)
                                })
                                .is_some_and(|&enclosing| {
                                    inheritance_walk_matches(index, file_contexts, qidx, |i| {
                                        i == enclosing
                                    })
                                })
                        })
                        .collect();
                }
            }
        }
        match matches.as_slice() {
            [idx] => return Resolution::Resolved(*idx, Via::Suffix),
            [_, _, ..] => return Resolution::Ambiguous(matches, Via::Suffix),
            // No suffix match: fall through to step 1.5, the one remaining
            // step a dotted reference may take. Steps 2-4 stay closed to it
            // -- the guard just past step 1.5 finishes any dotted reference
            // that got this far as External.
            _ => {}
        }
    }

    // Step 1.5: a dotted qualifier crossing a TYPE boundary -- a nested
    // static class or enum reached through a namespace- or using-qualified
    // head, e.g. `App.Other.Outer.Middle.Leaf.Value`. Nested ids join with
    // '+', so step 1's plain '.' walk can never answer past the outermost
    // type. Walks the qualifier's segments left to right, SHORTEST head
    // first: a longer head is itself a name the later steps (or step 1's own
    // k>1 walk here) could answer via a tail-name fallback before the true
    // nested type is ever considered. Once a head resolves to a type, its
    // tail is walked one exact `{id}+{segment}` lookup per level; a head
    // whose tail walk does not consume every remaining segment is dropped in
    // favour of the next, longer head. A walk that consumes the whole tail is
    // as certain as an exact qualified match, hence `Via::Qualified`.
    //
    // Two gates keep the walk off qualifiers it cannot apply to. A ref the
    // extractor already typed as an INSTANCE (a local, field, property or
    // call receiver) is never a type path, however much its name looks like
    // one -- `Settings.Retry.Max` through a `JobSettings Settings` field must
    // keep its receiver-typed edge, not bind a same-named type's nested
    // `Retry`. And a chain whose last qualifier segment names no def at all
    // (every BCL chain) can never complete, so it skips the recursion.
    if let Some(qualified) = ref_
        .qualified
        .as_ref()
        .filter(|_| !extractor_vouches_instance(ref_))
    {
        let segs: Vec<&str> = qualified.split('.').collect();
        let leaf_known = segs
            .last()
            .is_some_and(|leaf| index.simple_name_to_defs.contains_key(*leaf));
        for k in 1..segs.len() {
            if !leaf_known {
                break;
            }
            let head_idx = if k == 1 {
                let mut head = ref_.clone();
                head.name = segs[0].to_string();
                head.qualified = None;
                head.type_arg_count = None;
                match resolve_ref(&head, usings, ns, index, file_contexts) {
                    Resolution::Resolved(idx, _) => Some(idx),
                    _ => None,
                }
            } else {
                let head = segs[..k].join(".");
                prefixes.iter().find_map(|prefix| {
                    let candidate = if prefix.is_empty() {
                        head.clone()
                    } else {
                        format!("{prefix}.{head}")
                    };
                    type_candidate(index, &candidate, None)
                })
            };
            let Some(start) = head_idx else {
                continue;
            };
            let mut cur = start;
            let mut complete = true;
            let last = segs.len() - 1;
            for (i, seg) in segs.iter().enumerate().skip(k) {
                // Only the leaf carries the ref's own arity; intermediate
                // segments are looked up arity-less like any qualifier text.
                let arity = if i == last { ref_.type_arg_count } else { None };
                match type_candidate(index, &format!("{}+{}", index.defs[cur].id, seg), arity) {
                    Some(next) => cur = next,
                    None => {
                        complete = false;
                        break;
                    }
                }
            }
            if complete {
                return Resolution::Resolved(cur, Via::Qualified);
            }
        }
    }

    // A dotted reference is finished here. Steps 1, 1a, 1b and 1.5 are the
    // whole ladder it gets: steps 2-4 all key on the bare `ref_.name`, and
    // letting `RabbitMQ.Client.ExchangeType` reach them is exactly how an
    // out-of-graph name binds an unrelated same-named def. When step 1a
    // rewrote the head through an alias, the name is settled rather than
    // unanswered: the scored tier must not guess a same-named member for it.
    if ref_.qualified.is_some() {
        return if alias_settled {
            Resolution::SettledExternal
        } else {
            Resolution::External
        };
    }

    // Steps 2 and 3, one namespace level at a time (`walk_levels`). An alias
    // the walk meets answers by its target's exact id, or by the nested
    // reading of a target that spells an in-graph nested type with dots. A
    // target outside the graph finishes the ref settled rather than
    // unanswered.
    match walk_levels(
        &ref_.name,
        ref_.type_arg_count,
        aliases,
        &prefixes,
        usings,
        index,
    ) {
        Some(LevelAnswer::Found(res)) => return res,
        Some(LevelAnswer::Alias(target)) => {
            if let Some(idx) = type_candidate(index, target, ref_.type_arg_count) {
                return Resolution::Resolved(idx, Via::Alias);
            }
            if let Some(idx) = nested_type_reading(index, target, ref_.type_arg_count) {
                return Resolution::Resolved(idx, Via::Alias);
            }
            return Resolution::SettledExternal;
        }
        None => {}
    }

    // Step 4: globally unique simple name. Enum members are excluded from
    // this pool (see build_def_index) -- a member named e.g. "Active"
    // sharing a simple name with an unrelated class must not turn that
    // class's previously-unambiguous references ambiguous. Nested definitions
    // remain in the pool, but a bare reference can see one only when its
    // enclosing type inherits from the nested definition's enclosing type.
    // Only bare references reach this step: a dotted one finished at step 1b.
    let matches: Vec<usize> = index
        .simple_name_to_defs
        .get(&ref_.name)
        .into_iter()
        .flatten()
        .copied()
        .filter(|idx| {
            ref_.type_arg_count
                .map_or(true, |n| index.member_lists[*idx].type_params.len() == n)
        })
        .filter(|idx| nested_candidate_visible_from_site(ref_, ns, *idx, index, file_contexts))
        .collect();
    match matches.as_slice() {
        [idx] => Resolution::Resolved(*idx, Via::Global),
        [_, _, ..] => Resolution::Ambiguous(matches, Via::Global),
        _ => Resolution::External,
    }
}

// ---------------------------------------------------------------------------
// Ambiguous-candidate capping.
// ---------------------------------------------------------------------------

// Sorted by id, capped at `AMBIGUOUS_CAP`, using plain Unicode-codepoint
// `str::cmp` rather than locale-aware collation. For every id this extractor can
// produce (C# namespace/type names -- letters, digits, underscore, `.`, `+`)
// codepoint order and locale order coincide in the overwhelming common case
// (PascalCase-leading identifiers, the C# naming convention this ladder's own
// fixtures and every def id observed so far follow). A pathological mix of
// leading-case or comparing `+` against a letter at the exact divergence point
// could reorder (never change the SET of) candidates within the cap -- flagged,
// not solved (no ICU collation available without a new dependency).
pub(super) fn capped_candidates(
    index: &DefIndex,
    mut candidate_indices: Vec<usize>,
) -> Vec<Candidate> {
    candidate_indices.sort_by(|&a, &b| index.defs[a].id.cmp(&index.defs[b].id));
    candidate_indices
        .into_iter()
        .take(AMBIGUOUS_CAP)
        .map(|i| Candidate {
            id: index.defs[i].id.clone(),
            file: index.defs[i].file.clone(),
        })
        .collect()
}
